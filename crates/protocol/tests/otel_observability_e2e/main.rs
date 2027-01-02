#![cfg(all(feature = "otel", feature = "mcp", feature = "cli"))]

use std::io::Cursor;
use std::sync::{Arc, Mutex};

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    CapabilityPolicy, CapabilityRule, MAX_TRACESTATE_BYTES, ParsedTraceParent, Revision,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{
    AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, KernelHandle, KernelTraceObserver,
    parse_action_log_ndjson, replay_action_log_ndjson,
};
use ironside_protocol::cli::{
    CliReplaySummary, EXIT_APPROVAL_PENDING, EXIT_OK, cli_envelope_schema,
    execute_cli_with_telemetry,
};
use ironside_protocol::jsonrpc::{
    ERR_LEASE_CONFLICT, ERR_PERMISSION_DENIED, ERR_REVISION_CONFLICT, ERR_SCHEMA_VALIDATION,
};
use ironside_protocol::mcp::{McpServerAdapter, serve_stream};
use ironside_protocol::otel::semconv::{
    ATTR_ACTION_OUTCOME, ATTR_ACTION_PARAMS_BYTE_LEN, ATTR_ACTION_PARAMS_KEY_COUNT,
    ATTR_ACTION_PARAMS_KIND, ATTR_APPROVAL_ID, ATTR_CLI_COMMAND, ATTR_CLI_EXIT_CODE,
    ATTR_CLI_JSON_MODE, ATTR_ERROR_TYPE, ATTR_MCP_RESOURCE_TEMPLATE, ATTR_SCHEMA_VALIDATION,
    EVENT_STAGE_APPROVAL_GATE, EVENT_STAGE_CAPABILITY, EVENT_STAGE_COMMIT, EVENT_STAGE_CONCURRENCY,
    EVENT_STAGE_EDIT_LEASE, EVENT_STAGE_VALIDATE, EVENT_TRACE_INVALID_CONTEXT,
    METRIC_KERNEL_ACTION_DURATION, METRIC_KERNEL_ACTIONS_TOTAL, METRIC_KERNEL_APPROVALS_TOTAL,
    METRIC_KERNEL_CONFLICTS_TOTAL, METRIC_TRACE_INVALID_CONTEXT_TOTAL, SPAN_CLI_COMMAND,
    SPAN_KERNEL_ACTION, SPAN_KERNEL_APPROVAL_DECIDE, SPAN_MCP_RESOURCES_READ,
    SPAN_MCP_RESOURCES_SUBSCRIBE, SPAN_MCP_TOOLS_CALL,
};
use ironside_protocol::otel::{
    OtelResourceConfig, OtelTelemetryBundle, assert_no_secret_leak, span_attr,
};
use ironside_protocol::schema::validate_instance;
use ironside_protocol::telemetry::ProtocolTelemetry;
use opentelemetry::trace::{SpanKind, Status};
use serde_json::{Value, json};

mod part_1;
mod part_2;
mod part_3;

const EXT_TRACE_ID_A: &str = "4bf92f3577b34da6a3ce929d0e0e4736";
const EXT_SPAN_ID_A: &str = "00f067aa0ba902b7";
const EXT_TP_A: &str = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";

const EXT_TRACE_ID_B: &str = "7f1c2b3a4d5e6f708192a3b4c5d6e7f8";
const EXT_SPAN_ID_B: &str = "1122334455667788";
const EXT_TP_B: &str = "00-7f1c2b3a4d5e6f708192a3b4c5d6e7f8-1122334455667788-01";

const SENTINEL: &str = "SECRET_TOKEN_98765";

struct BoardApp {
    tasks: Vec<(u64, String)>,
    next_id: u64,
}

impl BoardApp {
    fn sample() -> Self {
        Self {
            tasks: vec![(1, "Seed Task".into())],
            next_id: 2,
        }
    }
}

impl KernelApp for BoardApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("board.otel.e2e", "Board OTel E2E", "0.4.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "task.create",
                "Create Task",
                "Create a task item",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": { "title": { "type": "string", "minLength": 1 } },
                    "required": ["title"],
                    "additionalProperties": false
                }),
            ),
            ActionDescriptor::new(
                "task.delete",
                "Delete Task",
                "Permanently delete a task",
                ActionRisk::Destructive,
                json!({
                    "type": "object",
                    "properties": { "id": { "type": "integer", "minimum": 1 } },
                    "required": ["id"],
                    "additionalProperties": false
                }),
            ),
            ActionDescriptor::new(
                "admin.wipe",
                "Wipe All",
                "Restricted admin wipe",
                ActionRisk::External,
                json!({ "type": "object", "additionalProperties": false }),
            ),
        ]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "task.create" => {
                let title = request.params["title"].as_str().unwrap().to_string();
                let id = self.next_id;
                self.next_id += 1;
                self.tasks.push((id, title.clone()));
                Ok(json!({ "id": id, "title": title }))
            }
            "task.delete" => {
                let id = request.params["id"].as_u64().unwrap();
                self.tasks.retain(|(tid, _)| *tid != id);
                Ok(json!({ "deleted": id }))
            }
            "admin.wipe" => {
                self.tasks.clear();
                Ok(json!({ "wiped": true }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("board")?, SemanticRole::Document)
                .with_label("Board"),
        )?;
        let list = b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("board/tasks")?, SemanticRole::List),
        )?;
        for (id, title) in &self.tasks {
            b.add_child(
                list,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("board/tasks/item:{id}"))?,
                    SemanticRole::ListItem,
                )
                .with_label(title.clone()),
            )?;
        }
        b.build()
    }
}

fn board_config() -> KernelConfig {
    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("task.*")
            .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("task.*")
            .with_min_risk(ActionRisk::Destructive),
        );
    KernelConfig::default()
        .with_policy(policy)
        .with_human_attached(true)
}

fn run_memory_duplex(adapter: &mut McpServerAdapter, requests: &[String]) -> Vec<Value> {
    struct SharedBuf(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for SharedBuf {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let input = format!("{}\n", requests.join("\n"));
    let buf = Arc::new(Mutex::new(Vec::new()));
    serve_stream(
        adapter,
        Cursor::new(input.into_bytes()),
        SharedBuf(Arc::clone(&buf)),
    )
    .expect("serve_stream succeeds");
    let text = String::from_utf8(buf.lock().unwrap().clone()).expect("valid utf-8 output");
    text.lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| serde_json::from_str::<Value>(line).expect("valid json-rpc frame"))
        .collect()
}

fn run_cli(
    handle: &KernelHandle,
    telemetry: &dyn ProtocolTelemetry,
    argv: &[&str],
) -> (u8, String, String) {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let replay_fn = |ndjson: &str| -> Result<CliReplaySummary, String> {
        let count = parse_action_log_ndjson(ndjson)?.len();
        let replayed = replay_action_log_ndjson(BoardApp::sample(), board_config(), ndjson)?;
        Ok(CliReplaySummary {
            revision: replayed.revision(),
            total_nodes: replayed.semantic_tree().len(),
            replayed_entries: count,
        })
    };
    let code = execute_cli_with_telemetry(
        argv,
        handle,
        Some(replay_fn),
        telemetry,
        &mut stdout,
        &mut stderr,
    );
    (
        code.code(),
        String::from_utf8(stdout).unwrap(),
        String::from_utf8(stderr).unwrap(),
    )
}
