//! Headless WASI `wasi:cli` command component example (ADR-0018 §6).
//!
//! Builds for both native hosts and `wasm32-wasip2` using only default non-network features of
//! `ironside-protocol` (`schema`, `mcp`, `cli`) and `KernelHandle::local`:
//!
//! ```bash
//! cargo build -p ironside-protocol --example wasi-cli --target wasm32-wasip2 --locked
//! wasmtime target/wasm32-wasip2/debug/examples/wasi-cli.wasm --json observe
//! ```

use std::io;
use std::process::ExitCode;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    CapabilityPolicy, CapabilityRule,
};
use ironside_core::semantic::{
    ActionBinding, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticState, SemanticTree,
    SemanticTreeBuilder, SemanticTreeError,
};
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, KernelHandle};
use ironside_protocol::cli::{CliReplaySummary, execute_cli};
use ironside_protocol::mcp::{McpServerAdapter, serve_stdio};
use serde_json::{Value, json};

struct JobItem {
    id: u64,
    name: String,
    paused: bool,
}

struct WasiQueueApp {
    jobs: Vec<JobItem>,
    next_id: u64,
}

impl WasiQueueApp {
    fn sample() -> Self {
        Self {
            jobs: vec![
                JobItem {
                    id: 1,
                    name: "release-archive.tar.zst".into(),
                    paused: false,
                },
                JobItem {
                    id: 2,
                    name: "checksums.sha256".into(),
                    paused: true,
                },
            ],
            next_id: 3,
        }
    }
}

impl KernelApp for WasiQueueApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("ironside.wasi.queue", "WASI Queue Demo", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "job.add",
                "Add Job",
                "Enqueue a fictional transfer job",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": { "name": { "type": "string", "minLength": 1 } },
                    "required": ["name"],
                    "additionalProperties": false
                }),
            ),
            ActionDescriptor::new(
                "job.toggle_pause",
                "Toggle Pause",
                "Pause or resume a fictional transfer job by id",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": { "id": { "type": "integer", "minimum": 1 } },
                    "required": ["id"],
                    "additionalProperties": false
                }),
            ),
        ]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "job.add" => {
                let name = request
                    .params
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "missing `name`".into(),
                    })?;
                let id = self.next_id;
                self.next_id += 1;
                self.jobs.push(JobItem {
                    id,
                    name: name.to_string(),
                    paused: false,
                });
                Ok(json!({ "id": id, "name": name }))
            }
            "job.toggle_pause" => {
                let id = request
                    .params
                    .get("id")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "missing `id`".into(),
                    })?;
                let job = self.jobs.iter_mut().find(|j| j.id == id).ok_or_else(|| {
                    ActionError::ExecutionFailed {
                        reason: format!("job {id} not found"),
                    }
                })?;
                job.paused = !job.paused;
                Ok(json!({ "id": id, "paused": job.paused }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("queue")?, SemanticRole::Document)
                .with_label("WASI Queue Demo"),
        )?;
        let list = b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("queue/jobs")?, SemanticRole::List)
                .with_label("Jobs"),
        )?;
        for job in &self.jobs {
            b.add_child(
                list,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("queue/jobs/item:{}", job.id))?,
                    SemanticRole::ListItem,
                )
                .with_label(job.name.clone())
                .with_value(if job.paused { "paused" } else { "active" })
                .with_state(SemanticState::default())
                .with_action(ActionBinding::new("job.toggle_pause")),
            )?;
        }
        b.build()
    }
}

fn default_config() -> KernelConfig {
    let policy = CapabilityPolicy::human_and_system_default().with_rule(
        CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Agent,
        })
        .with_action_pattern("job.*")
        .with_max_risk(ActionRisk::Write),
    );
    KernelConfig::default().with_policy(policy)
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().collect();
    let kernel =
        AgentKernel::mount_with_config(WasiQueueApp::sample(), default_config()).expect("mount");
    let handle = KernelHandle::local(kernel);

    if args.iter().any(|arg| arg == "--mcp-stdio") {
        let mut adapter = McpServerAdapter::new(handle, Actor::agent("wasi-mcp-client"));
        return match serve_stdio(&mut adapter) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("mcp stdio error: {err}");
                ExitCode::FAILURE
            }
        };
    }

    type ReplayFn = fn(&str) -> Result<CliReplaySummary, String>;
    let no_replay: Option<ReplayFn> = None;
    let mut stdout = io::stdout().lock();
    let mut stderr = io::stderr().lock();
    let code = execute_cli(&args, &handle, no_replay, &mut stdout, &mut stderr);
    ExitCode::from(code.code())
}
