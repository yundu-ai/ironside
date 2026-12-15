use std::io::Cursor;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    CapabilityPolicy, CapabilityRule, SemanticSummary,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, KernelHandle};
use ironside_protocol::jsonrpc::{
    ERR_INVALID_REQUEST, ERR_LEASE_CONFLICT, ERR_METHOD_NOT_FOUND, ERR_PARSE_ERROR,
    ERR_PERMISSION_DENIED, ERR_REVISION_CONFLICT, ERR_SCHEMA_VALIDATION,
};
use ironside_protocol::mcp::{MCP_PROTOCOL_VERSION, McpServerAdapter, serve_stream};
use ironside_protocol::schema::{
    CoreSchemaName, export_core_schema, validate_instance, validate_meta_schema,
};
use serde_json::{Value, json};

struct TaskBoardApp {
    tasks: Vec<(u64, String)>,
    next_id: u64,
}

impl TaskBoardApp {
    fn sample() -> Self {
        Self {
            tasks: vec![(1, "Ship Agent Kernel".into())],
            next_id: 2,
        }
    }
}

impl KernelApp for TaskBoardApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("taskboard.mcp", "TaskBoard", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "task.create",
                "Create Task",
                "Create a new task item",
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
                "Delete a task permanently",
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
                "Restricted admin action",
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
                action: other.into(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("board")?, SemanticRole::Document)
                .with_label("TaskBoard"),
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

fn spawn_taskboard_handle() -> KernelHandle {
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
    let kernel = AgentKernel::mount_with_config(
        TaskBoardApp::sample(),
        KernelConfig::default()
            .with_policy(policy)
            .with_human_attached(true),
    )
    .expect("mount");
    KernelHandle::spawn(kernel)
}

fn run_memory_duplex(adapter: &mut McpServerAdapter, requests: &[&str]) -> Vec<Value> {
    let input = format!("{}\n", requests.join("\n"));
    let mut output = Vec::<u8>::new();
    // Wrap output in a shared sink so serve_stream can own the writer
    struct SharedVec(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);
    impl std::io::Write for SharedVec {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
            Ok(())
        }
    }
    let buf = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    serve_stream(
        adapter,
        Cursor::new(input.into_bytes()),
        SharedVec(buf.clone()),
    )
    .expect("serve_stream succeeds");
    output.extend_from_slice(&buf.lock().unwrap());
    let text = String::from_utf8(output).expect("valid utf-8 stream output");
    text.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|line| serde_json::from_str::<Value>(line).expect("valid json-rpc output frame"))
        .collect()
}

#[test]
fn memory_duplex_mcp_covers_handshake_resources_tools_schemas_subscriptions_and_errors() {
    let handle = spawn_taskboard_handle();
    let agent = Actor::agent("claude-agent").with_session("mcp-1");
    let mut adapter = McpServerAdapter::new(handle.clone(), agent);

    // Human holds EditLease on item:1 before the MCP session runs
    handle
        .acquire_edit_lease(
            SemanticKey::new("board/tasks/item:1").unwrap(),
            Actor::human("alice"),
            50,
        )
        .wait()
        .expect("human lease");

    let tp = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
    let frames = run_memory_duplex(
        &mut adapter,
        &[
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            r#"not-valid-json"#,
            r#"{"jsonrpc":"2.0","id":99}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"unknown/method"}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#,
            r#"{"jsonrpc":"2.0","id":4,"method":"resources/list"}"#,
            r#"{"jsonrpc":"2.0","id":5,"method":"resources/subscribe","params":{"uri":"ironside://semantic/summary"}}"#,
            r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"task.create","arguments":{"title":"New Task","unexpected":1}}}"#,
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"admin.wipe","arguments":{}}}"#,
            &format!(
                r#"{{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{{"name":"task.create","arguments":{{"title":"Verified MCP Task"}},"_meta":{{"expected_revision":0,"traceparent":"{tp}"}}}}}}"#
            ),
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"task.create","arguments":{"title":"Stale"},"_meta":{"expected_revision":0}}}"#,
            r#"{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"task.delete","arguments":{"id":1},"_meta":{"target":"board/tasks/item:1"}}}"#,
            r#"{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"task.delete","arguments":{"id":2},"_meta":{"target":"board/tasks/item:2"}}}"#,
            r#"{"jsonrpc":"2.0","id":12,"method":"resources/read","params":{"uri":"ironside://semantic/summary"}}"#,
            r#"{"jsonrpc":"2.0","id":13,"method":"resources/read","params":{"uri":"ironside://approvals/pending"}}"#,
            r#"{"jsonrpc":"2.0","id":14,"method":"resources/read","params":{"uri":"ironside://semantic/catch-up/0"}}"#,
            r#"{"jsonrpc":"2.0","id":15,"method":"resources/read","params":{"uri":"ironside://semantic/node/board/tasks"}}"#,
        ],
    );

    let find_resp = |id: i64| -> &Value {
        frames
            .iter()
            .find(|f| f.get("id").and_then(Value::as_i64) == Some(id))
            .unwrap_or_else(|| panic!("missing response for id={id}"))
    };

    // 1. Handshake version locked
    assert_eq!(
        find_resp(1)["result"]["protocolVersion"].as_str(),
        Some(MCP_PROTOCOL_VERSION)
    );

    // 2. Parse error (-32700), Invalid Request (-32600) & unknown method (-32601)
    assert!(
        frames
            .iter()
            .any(|f| f["error"]["code"].as_i64() == Some(ERR_PARSE_ERROR))
    );
    assert_eq!(
        find_resp(99)["error"]["code"].as_i64(),
        Some(ERR_INVALID_REQUEST)
    );
    assert_eq!(
        find_resp(2)["error"]["code"].as_i64(),
        Some(ERR_METHOD_NOT_FOUND)
    );

    // 3. tools/list only exposes authorized actions & every inputSchema passes Draft 2020-12 meta-schema
    let tools = find_resp(3)["result"]["tools"].as_array().unwrap();
    let tool_names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(tool_names.contains(&"task.create"));
    assert!(tool_names.contains(&"task.delete"));
    assert!(!tool_names.contains(&"admin.wipe"));
    for tool in tools {
        validate_meta_schema(&tool["inputSchema"]).expect("tool inputSchema passes Draft 2020-12");
    }

    // 4. Schema validation rejection on unknown field
    assert_eq!(
        find_resp(6)["error"]["code"].as_i64(),
        Some(ERR_SCHEMA_VALIDATION)
    );

    // 5. Permission denied on restricted action
    assert_eq!(
        find_resp(7)["error"]["code"].as_i64(),
        Some(ERR_PERMISSION_DENIED)
    );

    // 6. Valid tool call succeeds & matches DispatchOutcome JSON Schema
    let dispatch_schema = export_core_schema(CoreSchemaName::DispatchOutcome);
    let call8 = &find_resp(8)["result"]["structuredContent"];
    validate_instance(&dispatch_schema, call8).expect("valid applied DispatchOutcome");
    assert_eq!(call8["state"].as_str(), Some("applied"));

    // 7. Stale revision conflict & EditLease conflict
    assert_eq!(
        find_resp(9)["error"]["code"].as_i64(),
        Some(ERR_REVISION_CONFLICT)
    );
    assert_eq!(
        find_resp(10)["error"]["code"].as_i64(),
        Some(ERR_LEASE_CONFLICT)
    );

    // 8. Destructive action suspends as PendingApproval & validates against DispatchOutcome schema
    let call11 = &find_resp(11)["result"]["structuredContent"];
    validate_instance(&dispatch_schema, call11).expect("valid pending DispatchOutcome");
    assert_eq!(call11["state"].as_str(), Some("pending_approval"));

    // 9. Subscription pushed notifications/resources/updated
    let update_notes: Vec<&Value> = frames
        .iter()
        .filter(|f| {
            f.get("method").and_then(Value::as_str) == Some("notifications/resources/updated")
        })
        .collect();
    assert!(
        !update_notes.is_empty(),
        "expected at least one MCP resource update notification"
    );
    assert_eq!(
        update_notes[0]["params"]["uri"].as_str(),
        Some("ironside://semantic/summary")
    );

    // 10. Resource reads validate cleanly against core Draft 2020-12 schemas
    let summary_text = find_resp(12)["result"]["contents"][0]["text"]
        .as_str()
        .unwrap();
    let summary_val: Value = serde_json::from_str(summary_text).unwrap();
    validate_instance(
        &export_core_schema(CoreSchemaName::SemanticSummary),
        &summary_val,
    )
    .expect("summary resource passes schema");
    let summary: SemanticSummary = serde_json::from_value(summary_val).unwrap();
    assert_eq!(summary.pending_approvals, 1);

    let approvals_text = find_resp(13)["result"]["contents"][0]["text"]
        .as_str()
        .unwrap();
    let approvals: Vec<Value> = serde_json::from_str(approvals_text).unwrap();
    assert_eq!(approvals.len(), 1);
    validate_instance(
        &export_core_schema(CoreSchemaName::ApprovalRecord),
        &approvals[0],
    )
    .expect("approval record passes schema");

    let catch_up_text = find_resp(14)["result"]["contents"][0]["text"]
        .as_str()
        .unwrap();
    let catch_up_val: Value = serde_json::from_str(catch_up_text).unwrap();
    validate_instance(
        &export_core_schema(CoreSchemaName::CatchUpResponse),
        &catch_up_val,
    )
    .expect("catch-up resource passes schema");

    let subtree_text = find_resp(15)["result"]["contents"][0]["text"]
        .as_str()
        .unwrap();
    let subtree_val: Value = serde_json::from_str(subtree_text).unwrap();
    validate_instance(
        &export_core_schema(CoreSchemaName::SemanticSubtree),
        &subtree_val,
    )
    .expect("subtree resource passes schema");

    // 11. Verify traceparent reached ActionLog
    let log = handle.action_log().wait();
    assert!(
        log.iter().any(|entry| {
            entry.trace.as_ref().and_then(|t| t.traceparent.as_deref()) == Some(tp)
        })
    );
}
