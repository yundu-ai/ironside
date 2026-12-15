use std::hint::black_box;
use std::time::Instant;

use ironside_core::agent::{ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelHandle};
use ironside_protocol::jsonrpc::{JSONRPC_VERSION, JsonRpcRequest};
use ironside_protocol::mcp::McpServerAdapter;
use ironside_protocol::schema::validate_action_input_params;
use serde_json::{Value, json};

struct EchoApp {
    count: u64,
}

impl KernelApp for EchoApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("bench.echo", "Echo", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "echo.ping",
                "Ping",
                "Increment counter",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": {
                        "message": { "type": "string", "minLength": 1, "maxLength": 64 },
                        "priority": { "type": "integer", "minimum": 1, "maximum": 5 }
                    },
                    "required": ["message"],
                    "additionalProperties": false
                }),
            )
            .with_output_schema(json!({
                "type": "object",
                "properties": { "count": { "type": "integer", "minimum": 1 } },
                "required": ["count"],
                "additionalProperties": false
            })),
        ]
    }

    fn execute(&mut self, _request: &ActionRequest) -> Result<Value, ActionError> {
        self.count += 1;
        Ok(json!({ "count": self.count }))
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("echo")?, SemanticRole::Document)
                .with_value(self.count.to_string()),
        )?;
        b.build()
    }
}

fn measure_median_us(warmup: usize, batches: usize, batch_size: usize, mut f: impl FnMut()) -> f64 {
    for _ in 0..warmup {
        for _ in 0..batch_size {
            f();
        }
    }
    let mut samples = Vec::with_capacity(batches);
    for _ in 0..batches {
        let start = Instant::now();
        for _ in 0..batch_size {
            f();
        }
        samples.push(start.elapsed().as_secs_f64() * 1_000_000.0 / batch_size as f64);
    }
    samples.sort_by(f64::total_cmp);
    samples[samples.len() / 2]
}

fn main() {
    let app = EchoApp { count: 0 };
    let desc = app.actions().into_iter().next().unwrap();
    let payload = json!({ "message": "hello", "priority": 3 });

    let val_us = measure_median_us(5, 40, 20, || {
        validate_action_input_params(black_box(&desc), black_box(&payload)).unwrap();
    });
    println!("validate_action_input_params             | median={val_us:>10.3} us");

    let kernel = AgentKernel::mount(app).unwrap();
    let handle = KernelHandle::spawn(kernel);
    let mut mcp = McpServerAdapter::new(handle, Actor::human("bench"));
    let mut req_id = 0u64;
    let mcp_us = measure_median_us(5, 30, 10, || {
        req_id += 1;
        let resp = mcp
            .handle_request(JsonRpcRequest {
                jsonrpc: JSONRPC_VERSION.to_string(),
                id: Some(json!(req_id)),
                method: "tools/call".to_string(),
                params: Some(json!({
                    "name": "echo.ping",
                    "arguments": { "message": "hello", "priority": 3 }
                })),
            })
            .unwrap();
        assert!(resp.error.is_none());
        black_box(resp);
    });
    println!("mcp_tools_call_roundtrip                 | median={mcp_us:>10.3} us");
}
