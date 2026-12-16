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

#[test]
fn seam_a_memory_duplex_mcp_four_hop_trace_stages_conflicts_and_metrics() {
    let app = BoardApp::sample();
    let meta = app.metadata();
    let harness = OtelTelemetryBundle::in_memory(
        OtelResourceConfig::new("ironside-e2e-mcp").with_app_metadata(&meta),
    );
    let kernel = AgentKernel::mount_with_config(app, board_config())
        .unwrap()
        .with_trace_observer(harness.kernel_observer() as Arc<dyn KernelTraceObserver>);
    let handle = KernelHandle::spawn(kernel);

    handle
        .acquire_edit_lease(
            SemanticKey::new("board/tasks/item:1").unwrap(),
            Actor::human("alice"),
            50,
        )
        .wait()
        .expect("acquire human edit lease");

    let agent = Actor::agent("mcp-agent").with_session("mcp-e2e-1");
    let mut adapter = McpServerAdapter::with_telemetry(
        handle.clone(),
        agent,
        harness.protocol_telemetry() as Arc<dyn ProtocolTelemetry>,
    );

    let ts = "vendor=ok,ironside=v1";
    let frames = run_memory_duplex(
        &mut adapter,
        &[
            format!(
                r#"{{"jsonrpc":"2.0","id":1,"method":"resources/subscribe","params":{{"uri":"ironside://semantic/node/board/tasks","_meta":{{"traceparent":"{EXT_TP_A}","tracestate":"{ts}"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":2,"method":"resources/read","params":{{"uri":"ironside://semantic/node/board/tasks","_meta":{{"traceparent":"{EXT_TP_A}","tracestate":"{ts}"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":3,"method":"resources/read","params":{{"uri":"ironside://semantic/catch-up/0","_meta":{{"traceparent":"{EXT_TP_A}"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{{"name":"task.create","arguments":{{"title":"MCP Traced Task"}},"_meta":{{"expected_revision":0,"traceparent":"{EXT_TP_A}","tracestate":"{ts}"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{{"name":"task.create","arguments":{{"title":"Bad","extra":1}},"_meta":{{"traceparent":"{EXT_TP_A}"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{{"name":"admin.wipe","arguments":{{}},"_meta":{{"traceparent":"{EXT_TP_A}"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{{"name":"task.create","arguments":{{"title":"Stale"}},"_meta":{{"expected_revision":0,"traceparent":"{EXT_TP_A}"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{{"name":"task.delete","arguments":{{"id":1}},"_meta":{{"target":"board/tasks/item:1","traceparent":"{EXT_TP_A}"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":9,"method":"resources/unsubscribe","params":{{"uri":"ironside://semantic/node/board/tasks","_meta":{{"traceparent":"{EXT_TP_A}"}}}}}}"#
            ),
        ],
    );

    let find_resp = |id: i64| -> &Value {
        frames
            .iter()
            .find(|f| f.get("id").and_then(Value::as_i64) == Some(id))
            .unwrap_or_else(|| panic!("missing json-rpc response for id={id}"))
    };
    assert_eq!(
        find_resp(4)["result"]["structuredContent"]["state"].as_str(),
        Some("applied")
    );
    assert_eq!(
        find_resp(5)["error"]["code"].as_i64(),
        Some(ERR_SCHEMA_VALIDATION)
    );
    assert_eq!(
        find_resp(6)["error"]["code"].as_i64(),
        Some(ERR_PERMISSION_DENIED)
    );
    assert_eq!(
        find_resp(7)["error"]["code"].as_i64(),
        Some(ERR_REVISION_CONFLICT)
    );
    assert_eq!(
        find_resp(8)["error"]["code"].as_i64(),
        Some(ERR_LEASE_CONFLICT)
    );

    harness.flush().expect("flush metrics");
    let spans = harness.finished_spans();

    // Verify normalized low-cardinality MCP resource templates on subscribe & reads.
    let sub_spans: Vec<_> = spans
        .iter()
        .filter(|s| s.name == SPAN_MCP_RESOURCES_SUBSCRIBE)
        .collect();
    assert_eq!(sub_spans.len(), 2);
    assert_eq!(
        span_attr(sub_spans[0], ATTR_MCP_RESOURCE_TEMPLATE).as_deref(),
        Some("ironside://semantic/node/{semantic_key}")
    );
    assert_eq!(sub_spans[0].parent_span_id.to_string(), EXT_SPAN_ID_A);

    let read_spans: Vec<_> = spans
        .iter()
        .filter(|s| s.name == SPAN_MCP_RESOURCES_READ)
        .collect();
    assert_eq!(read_spans.len(), 2);
    assert_eq!(
        span_attr(read_spans[0], ATTR_MCP_RESOURCE_TEMPLATE).as_deref(),
        Some("ironside://semantic/node/{semantic_key}")
    );
    assert_eq!(
        span_attr(read_spans[1], ATTR_MCP_RESOURCE_TEMPLATE).as_deref(),
        Some("ironside://semantic/catch-up/{last_revision}")
    );

    // Verify 4-hop continuous trace: external -> MCP tools/call -> Kernel action -> ActionLogEntry.
    let mcp_ok_span = spans
        .iter()
        .find(|s| {
            s.name == SPAN_MCP_TOOLS_CALL
                && span_attr(s, ATTR_ACTION_OUTCOME).as_deref() == Some("applied")
        })
        .expect("applied MCP tools/call span");
    assert_eq!(mcp_ok_span.span_kind, SpanKind::Server);
    assert_eq!(mcp_ok_span.status, Status::Ok);
    assert_eq!(
        mcp_ok_span.span_context.trace_id().to_string(),
        EXT_TRACE_ID_A
    );
    assert_eq!(mcp_ok_span.parent_span_id.to_string(), EXT_SPAN_ID_A);

    let kernel_ok_span = spans
        .iter()
        .find(|s| {
            s.name == SPAN_KERNEL_ACTION
                && span_attr(s, ATTR_ACTION_OUTCOME).as_deref() == Some("applied")
        })
        .expect("applied kernel action span");
    assert_eq!(kernel_ok_span.span_kind, SpanKind::Internal);
    assert_eq!(kernel_ok_span.status, Status::Ok);
    assert_eq!(
        kernel_ok_span.span_context.trace_id(),
        mcp_ok_span.span_context.trace_id()
    );
    assert_eq!(
        kernel_ok_span.parent_span_id,
        mcp_ok_span.span_context.span_id()
    );

    let stage_names: Vec<&str> = kernel_ok_span
        .events
        .iter()
        .map(|e| e.name.as_ref())
        .collect();
    assert_eq!(
        stage_names,
        vec![
            EVENT_STAGE_VALIDATE,
            EVENT_STAGE_CAPABILITY,
            EVENT_STAGE_CONCURRENCY,
            EVENT_STAGE_EDIT_LEASE,
            EVENT_STAGE_APPROVAL_GATE,
            EVENT_STAGE_COMMIT,
        ]
    );

    let log = handle.action_log().wait().expect("action log");
    let expected_tp = format!(
        "00-{}-{}-01",
        EXT_TRACE_ID_A,
        kernel_ok_span.span_context.span_id()
    );
    assert_eq!(log[0].traceparent(), Some(expected_tp.as_str()));
    assert_eq!(
        log[0].trace.as_ref().and_then(|t| t.tracestate.as_deref()),
        Some(ts)
    );

    // Schema validation error stays at MCP Server boundary (Status::Unset, no kernel span).
    let schema_err_span = spans
        .iter()
        .find(|s| {
            s.name == SPAN_MCP_TOOLS_CALL
                && span_attr(s, ATTR_SCHEMA_VALIDATION).as_deref() == Some("failed")
        })
        .expect("schema failure MCP span");
    assert_eq!(schema_err_span.status, Status::Unset);
    assert_eq!(
        span_attr(schema_err_span, ATTR_ERROR_TYPE).as_deref(),
        Some("schema_validation_failed")
    );

    // PermissionDenied, RevisionConflict, LeaseConflict: Server span Unset vs Kernel span Error.
    for expected_err in ["permission_denied", "revision_conflict", "lease_conflict"] {
        let server_span = spans
            .iter()
            .find(|s| {
                s.name == SPAN_MCP_TOOLS_CALL
                    && span_attr(s, ATTR_ERROR_TYPE).as_deref() == Some(expected_err)
            })
            .unwrap_or_else(|| panic!("missing MCP span for {expected_err}"));
        assert_eq!(server_span.status, Status::Unset);

        let kernel_span = spans
            .iter()
            .find(|s| {
                s.name == SPAN_KERNEL_ACTION
                    && span_attr(s, ATTR_ERROR_TYPE).as_deref() == Some(expected_err)
            })
            .unwrap_or_else(|| panic!("missing kernel span for {expected_err}"));
        assert!(matches!(kernel_span.status, Status::Error { .. }));
        assert_eq!(
            kernel_span.parent_span_id,
            server_span.span_context.span_id()
        );
    }

    // Assert exact core metric counts across all 4 kernel dispatches.
    assert_eq!(
        harness.counter_sum(
            METRIC_KERNEL_ACTIONS_TOTAL,
            &[("ironside.action.outcome", "applied")],
        ),
        1
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_KERNEL_ACTIONS_TOTAL,
            &[("ironside.action.outcome", "rejected")],
        ),
        3
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_KERNEL_CONFLICTS_TOTAL,
            &[("ironside.conflict.kind", "revision")],
        ),
        1
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_KERNEL_CONFLICTS_TOTAL,
            &[("ironside.conflict.kind", "edit_lease")],
        ),
        1
    );
    assert_eq!(
        harness.histogram_count(METRIC_KERNEL_ACTION_DURATION, &[]),
        4
    );

    harness.shutdown().expect("shutdown");
}

#[test]
fn seam_b_headless_cli_trace_async_approval_correlation_and_ndjson_replay() {
    let envelope_schema = cli_envelope_schema();
    let app = BoardApp::sample();
    let meta = app.metadata();
    let harness = OtelTelemetryBundle::in_memory(
        OtelResourceConfig::new("ironside-e2e-cli").with_app_metadata(&meta),
    );
    let kernel = AgentKernel::mount_with_config(app, board_config())
        .unwrap()
        .with_trace_observer(harness.kernel_observer() as Arc<dyn KernelTraceObserver>);
    let handle = KernelHandle::spawn(kernel);
    let telemetry = harness.protocol_telemetry();
    let ts = "cli=e2e,vendor=1";

    // 1. observe
    let (code, out, err) = run_cli(
        &handle,
        telemetry.as_ref(),
        &[
            "ironside-headless",
            "--json",
            "--traceparent",
            EXT_TP_B,
            "--tracestate",
            ts,
            "observe",
        ],
    );
    assert_eq!(code, EXIT_OK);
    assert!(err.is_empty());
    validate_instance(&envelope_schema, &serde_json::from_str(&out).unwrap()).unwrap();

    // 2. invoke write action (also exercises backward-compatible `--traceparent` placement after `invoke`)
    let (code, out, _) = run_cli(
        &handle,
        telemetry.as_ref(),
        &[
            "ironside-headless",
            "--json",
            "invoke",
            "task.create",
            "--params",
            r#"{"title":"CLI Traced Task"}"#,
            "--traceparent",
            EXT_TP_B,
            "--tracestate",
            ts,
        ],
    );
    assert_eq!(code, EXIT_OK);
    validate_instance(&envelope_schema, &serde_json::from_str(&out).unwrap()).unwrap();

    // 3. invoke destructive action -> PendingApproval
    let (code, out, _) = run_cli(
        &handle,
        telemetry.as_ref(),
        &[
            "ironside-headless",
            "--json",
            "--traceparent",
            EXT_TP_B,
            "--tracestate",
            ts,
            "invoke",
            "task.delete",
            "--params",
            r#"{"id":1}"#,
        ],
    );
    assert_eq!(code, EXIT_APPROVAL_PENDING);
    let pending_env: Value = serde_json::from_str(&out).unwrap();
    validate_instance(&envelope_schema, &pending_env).unwrap();
    let approval_id = pending_env["data"]["id"].as_u64().unwrap().to_string();

    // 4. approvals approve (Human actor)
    let (code, out, _) = run_cli(
        &handle,
        telemetry.as_ref(),
        &[
            "ironside-headless",
            "--json",
            "--actor-kind",
            "human",
            "--actor-id",
            "alice",
            "--traceparent",
            EXT_TP_B,
            "--tracestate",
            ts,
            "approvals",
            "approve",
            &approval_id,
            "--reason",
            "approved in seam b",
        ],
    );
    assert_eq!(code, EXIT_OK);
    validate_instance(&envelope_schema, &serde_json::from_str(&out).unwrap()).unwrap();

    // 5. log export & deterministic NDJSON replay
    let (code, out, _) = run_cli(
        &handle,
        telemetry.as_ref(),
        &[
            "ironside-headless",
            "--json",
            "--traceparent",
            EXT_TP_B,
            "log",
            "export",
        ],
    );
    assert_eq!(code, EXIT_OK);
    let export_env: Value = serde_json::from_str(&out).unwrap();
    validate_instance(&envelope_schema, &export_env).unwrap();
    let ndjson = export_env["data"]["ndjson"].as_str().unwrap();
    let replayed = replay_action_log_ndjson(BoardApp::sample(), board_config(), ndjson)
        .expect("exported NDJSON replays cleanly");
    assert_eq!(replayed.revision(), Revision::new(2));

    harness.flush().expect("flush metrics");
    let spans = harness.finished_spans();

    // Verify CLI spans cover observe, invoke(x2), approvals.approve, log.export under EXT_TRACE_ID_B.
    let cli_spans: Vec<_> = spans
        .iter()
        .filter(|s| s.name == SPAN_CLI_COMMAND)
        .collect();
    assert_eq!(cli_spans.len(), 5);
    for s in &cli_spans {
        assert_eq!(s.span_kind, SpanKind::Server);
        assert_eq!(s.span_context.trace_id().to_string(), EXT_TRACE_ID_B);
        assert_eq!(s.parent_span_id.to_string(), EXT_SPAN_ID_B);
        assert_eq!(span_attr(s, ATTR_CLI_JSON_MODE).as_deref(), Some("true"));
    }

    let cli_pending = cli_spans
        .iter()
        .find(|s| span_attr(s, ATTR_ACTION_OUTCOME).as_deref() == Some("pending_approval"))
        .expect("CLI pending approval span");
    assert_eq!(cli_pending.status, Status::Unset);
    assert_eq!(
        span_attr(cli_pending, ATTR_CLI_EXIT_CODE).as_deref(),
        Some("5")
    );
    assert_eq!(
        span_attr(cli_pending, ATTR_APPROVAL_ID).as_deref(),
        Some(approval_id.as_str())
    );

    // Verify PendingApproval kernel span -> async ApprovalDecide kernel span parent-child continuity.
    let kernel_pending = spans
        .iter()
        .find(|s| {
            s.name == SPAN_KERNEL_ACTION
                && span_attr(s, ATTR_ACTION_OUTCOME).as_deref() == Some("pending_approval")
        })
        .expect("kernel pending span");
    assert_eq!(kernel_pending.status, Status::Unset);
    assert_eq!(
        kernel_pending.span_context.trace_id().to_string(),
        EXT_TRACE_ID_B
    );
    assert_eq!(
        kernel_pending.parent_span_id,
        cli_pending.span_context.span_id()
    );

    let decide_span = spans
        .iter()
        .find(|s| s.name == SPAN_KERNEL_APPROVAL_DECIDE)
        .expect("kernel approval decide span");
    assert_eq!(decide_span.status, Status::Ok);
    assert_eq!(
        decide_span.span_context.trace_id(),
        kernel_pending.span_context.trace_id()
    );
    assert_eq!(
        decide_span.parent_span_id,
        kernel_pending.span_context.span_id()
    );

    let observe_span = cli_spans
        .iter()
        .find(|s| span_attr(s, ATTR_CLI_COMMAND).as_deref() == Some("observe"))
        .unwrap();
    assert_eq!(observe_span.status, Status::Ok);

    assert_eq!(
        harness.counter_sum(
            METRIC_KERNEL_APPROVALS_TOTAL,
            &[("ironside.approval.event", "created")],
        ),
        1
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_KERNEL_APPROVALS_TOTAL,
            &[("ironside.approval.event", "approved")],
        ),
        1
    );
    harness.shutdown().expect("shutdown");
}

#[test]
fn seam_c_redacts_secret_sentinel_and_safely_degrades_invalid_w3c_headers() {
    let envelope_schema = cli_envelope_schema();
    let app = BoardApp::sample();
    let meta = app.metadata();
    let harness = OtelTelemetryBundle::in_memory(
        OtelResourceConfig::new("ironside-e2e-security").with_app_metadata(&meta),
    );
    let kernel = AgentKernel::mount_with_config(app, board_config())
        .unwrap()
        .with_trace_observer(harness.kernel_observer() as Arc<dyn KernelTraceObserver>);
    let handle = KernelHandle::spawn(kernel);
    let telemetry = harness.protocol_telemetry();

    let agent = Actor::agent("sec-agent").with_session("sec-1");
    let mut adapter = McpServerAdapter::with_telemetry(
        handle.clone(),
        agent,
        Arc::clone(&telemetry) as Arc<dyn ProtocolTelemetry>,
    );

    let oversized_ts = format!(
        "ok=1,BADKEY={SENTINEL},{}",
        (0..40)
            .map(|i| format!("k{i}=vvvvvvvvvvvvvvvvvvv{i}"))
            .collect::<Vec<_>>()
            .join(",")
    );

    // 1. MCP version=ff, 2. MCP all-zero trace-id, 3. MCP valid traceparent + malformed/oversized tracestate.
    let frames = run_memory_duplex(
        &mut adapter,
        &[
            format!(
                r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"task.create","arguments":{{"title":"T1 {SENTINEL}"}},"_meta":{{"traceparent":"ff-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01","tracestate":"rojo=1"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"task.create","arguments":{{"title":"T2 {SENTINEL}"}},"_meta":{{"traceparent":"00-00000000000000000000000000000000-00f067aa0ba902b7-01"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"task.create","arguments":{{"title":"T3 {SENTINEL}"}},"_meta":{{"traceparent":"{EXT_TP_A}","tracestate":"{oversized_ts}"}}}}}}"#
            ),
        ],
    );
    for id in [1i64, 2, 3] {
        let resp = frames
            .iter()
            .find(|f| f.get("id").and_then(Value::as_i64) == Some(id))
            .unwrap();
        assert_eq!(
            resp["result"]["structuredContent"]["state"].as_str(),
            Some("applied"),
            "invalid trace header must never block MCP action id={id}"
        );
    }

    // 4. CLI all-zero parent-id & 5. CLI uppercase hex (both under --json verifying clean stdout).
    for bad_tp in [
        "00-4bf92f3577b34da6a3ce929d0e0e4736-0000000000000000-01",
        "00-4BF92F3577B34DA6A3CE929D0E0E4736-00f067aa0ba902b7-01",
    ] {
        let params = format!(r#"{{"title":"CLI {SENTINEL}"}}"#);
        let (code, out, _) = run_cli(
            &handle,
            telemetry.as_ref(),
            &[
                "ironside-headless",
                "--json",
                "--traceparent",
                bad_tp,
                "invoke",
                "task.create",
                "--params",
                &params,
            ],
        );
        assert_eq!(code, EXIT_OK);
        let env: Value = serde_json::from_str(out.trim()).expect("pure JSON stdout");
        validate_instance(&envelope_schema, &env).unwrap();
    }

    // Verify all 5 business actions committed & Revision reached 5.
    let log = handle.action_log().wait().expect("action log");
    assert_eq!(log.len(), 5);
    assert_eq!(handle.snapshot().wait().revision, Revision::new(5));

    // Invalid traceparent cases (entries 0, 1, 3, 4) persist `trace == None`.
    for idx in [0usize, 1, 3, 4] {
        assert!(
            log[idx].trace.is_none(),
            "entry {idx} with invalid traceparent must persist trace == None"
        );
    }

    // Entry 2 (valid traceparent + malformed/oversized tracestate) preserves valid canonical traceparent & sanitized tracestate.
    let entry2_trace = log[2].trace.as_ref().expect("entry 2 retains valid trace");
    let parsed_tp =
        ParsedTraceParent::parse(entry2_trace.traceparent.as_deref().unwrap()).expect("valid tp");
    assert_eq!(parsed_tp.trace_id_hex(), EXT_TRACE_ID_A);
    let sanitized_ts = entry2_trace.tracestate.as_deref().expect("sanitized ts");
    assert!(sanitized_ts.starts_with("ok=1"));
    assert!(sanitized_ts.len() <= MAX_TRACESTATE_BYTES);
    assert!(!sanitized_ts.contains(SENTINEL));

    harness.flush().expect("flush metrics");
    let spans = harness.finished_spans();
    let metrics = harness.finished_metrics();

    // Hard redaction invariant: sentinel NEVER appears anywhere in spans, events, status, or metrics.
    assert_no_secret_leak(&spans, &metrics, SENTINEL);

    // Kernel action spans still carry safe redacted params shape metadata.
    let kernel_spans: Vec<_> = spans
        .iter()
        .filter(|s| s.name == SPAN_KERNEL_ACTION)
        .collect();
    assert_eq!(kernel_spans.len(), 5);
    for ks in &kernel_spans {
        assert_eq!(
            span_attr(ks, ATTR_ACTION_PARAMS_KIND).as_deref(),
            Some("object")
        );
        assert_eq!(
            span_attr(ks, ATTR_ACTION_PARAMS_KEY_COUNT).as_deref(),
            Some("1")
        );
        assert!(span_attr(ks, ATTR_ACTION_PARAMS_BYTE_LEN).is_some());
    }

    // Verify invalid-context Span Events were emitted on all 5 adapter spans.
    let invalid_event_count = spans
        .iter()
        .flat_map(|s| s.events.iter())
        .filter(|e| e.name == EVENT_TRACE_INVALID_CONTEXT)
        .count();
    assert!(
        invalid_event_count >= 5,
        "expected >= 5 invalid context events, got {invalid_event_count}"
    );

    // Verify low-cardinality diagnostic counters incremented per protocol & error code.
    assert_eq!(
        harness.counter_sum(
            METRIC_TRACE_INVALID_CONTEXT_TOTAL,
            &[
                ("ironside.protocol", "mcp"),
                ("ironside.trace.field", "traceparent"),
                ("ironside.trace.error", "invalid_traceparent_version"),
            ],
        ),
        1
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_TRACE_INVALID_CONTEXT_TOTAL,
            &[
                ("ironside.protocol", "mcp"),
                ("ironside.trace.field", "traceparent"),
                ("ironside.trace.error", "all_zero_trace_id"),
            ],
        ),
        1
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_TRACE_INVALID_CONTEXT_TOTAL,
            &[
                ("ironside.protocol", "mcp"),
                ("ironside.trace.field", "tracestate"),
                ("ironside.trace.error", "invalid_tracestate_entry"),
            ],
        ),
        1
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_TRACE_INVALID_CONTEXT_TOTAL,
            &[
                ("ironside.protocol", "cli"),
                ("ironside.trace.field", "traceparent"),
                ("ironside.trace.error", "all_zero_parent_id"),
            ],
        ),
        1
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_TRACE_INVALID_CONTEXT_TOTAL,
            &[
                ("ironside.protocol", "cli"),
                ("ironside.trace.field", "traceparent"),
                ("ironside.trace.error", "invalid_traceparent_hex"),
            ],
        ),
        1
    );

    harness.shutdown().expect("shutdown");
}
