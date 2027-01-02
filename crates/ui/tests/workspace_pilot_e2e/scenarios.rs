use std::io::{self, Cursor, Write};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use ironside_core::agent::{ActionLogOutcome, Actor, ApprovalStatus, Revision};
use ironside_core::component::{Event, PointerButton, PointerEvent, PointerEventKind};
use ironside_core::geometry::Size;
use ironside_core::rich_text::{TextSpan, rich_text_plain};
use ironside_core::scene::DrawCall;
use ironside_core::semantic::SemanticKey;
use ironside_core::types::WidgetId;
use ironside_core::widget::WidgetTree;
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::runtime::Runtime;
use ironside_kernel::{
    AgentKernel, KernelHandle, parse_action_log_ndjson, replay_action_log_ndjson,
};
use ironside_protocol::jsonrpc::{
    ERR_LEASE_CONFLICT, ERR_PERMISSION_DENIED, JSONRPC_VERSION, JsonRpcRequest,
};
use ironside_protocol::mcp::{MCP_PROTOCOL_VERSION, McpServerAdapter, serve_stream};
use ironside_protocol::schema::{
    CoreSchemaName, export_core_schema, validate_instance, validate_meta_schema,
};
use ironside_ui::{
    KernelSurface, SemanticRenderMetrics, TerminalApp, TerminalColorMode, ViewOverrideRegistry,
};
use serde_json::{Value, json};

use super::kernel_app::{PilotE2eKernelApp, pilot_e2e_config};
use super::workbench_view::{PilotWorkbenchView, WorkbenchUiSignals};

const VIEWPORT: Size<f32> = Size {
    width: 1280.0,
    height: 800.0,
};

fn run_mcp_batch(adapter: &mut McpServerAdapter, lines: &[&str]) -> Vec<Value> {
    struct SharedSink(Arc<Mutex<Vec<u8>>>);
    impl Write for SharedSink {
        fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    let input = format!("{}\n", lines.join("\n"));
    let sink = Arc::new(Mutex::new(Vec::new()));
    serve_stream(
        adapter,
        Cursor::new(input.into_bytes()),
        SharedSink(Arc::clone(&sink)),
    )
    .expect("in-memory MCP stream succeeds");
    let raw = String::from_utf8(sink.lock().unwrap().clone()).unwrap();
    raw.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str::<Value>(l).expect("valid JSON-RPC frame"))
        .collect()
}

fn sync_layout(rt: &mut Runtime, layout: &mut LayoutTree) {
    rt.update();
    let tree = rt.widget_tree().expect("mounted widget tree");
    layout.sync_widget_tree(tree);
    layout.compute(
        Constraints::tight(VIEWPORT),
        &MonospaceTextMeasurer::default(),
    );
}

fn find_by_semantic_key(tree: &WidgetTree, key: &str) -> Option<WidgetId> {
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let Some(w) = tree.get(id) else {
            continue;
        };
        if w.semantics().is_some_and(|s| s.key.as_str() == key)
            || w.semantic_key().is_some_and(|k| k.as_str() == key)
        {
            return Some(id);
        }
        stack.extend_from_slice(w.children());
    }
    None
}

fn click_semantic_key(rt: &mut Runtime, layout: &mut LayoutTree, key: &str) {
    sync_layout(rt, layout);
    let tree = rt.widget_tree().expect("widget tree");
    let id = find_by_semantic_key(tree, key)
        .unwrap_or_else(|| panic!("semantic key `{key}` not found in mounted tree"));
    let rect = layout.geometry(id).expect("geometry").rect;
    let center = (rect.x + rect.width * 0.5, rect.y + rect.height * 0.5);
    let down = PointerEvent::down(id, center, PointerButton::Left);
    let mut up = down.clone();
    up.kind = PointerEventKind::Up;
    let _ = rt.dispatch_event(Event::Pointer(down));
    let _ = rt.dispatch_event(Event::Pointer(up));
    sync_layout(rt, layout);
}

#[test]
fn mcp_agent_approval_updates_shared_rich_text_render_scene_terminal_and_replays_ndjson() {
    let kernel = AgentKernel::mount_with_config(PilotE2eKernelApp::sample(), pilot_e2e_config())
        .expect("mount PilotE2eKernelApp");
    let handle = KernelHandle::spawn(kernel);

    // Attach Surface A: native DockWorkspace + StreamingMarkdownView desktop workbench.
    let ui = WorkbenchUiSignals::new(handle.clone());
    let mut rt = Runtime::new();
    let mut layout = LayoutTree::new();
    rt.mount(PilotWorkbenchView { ui: ui.clone() });
    sync_layout(&mut rt, &mut layout);

    // Attach Surface B: Terminal TUI sharing the EXACT same KernelHandle.
    let (term_surface, term_sync) = KernelSurface::attach(
        handle.clone(),
        Actor::human("alice").with_session("terminal-tui"),
        SemanticRenderMetrics::terminal(),
        ViewOverrideRegistry::new(),
    );
    let term_wakes = Arc::new(AtomicUsize::new(0));
    let tw = Arc::clone(&term_wakes);
    let _term_sub = term_sync.bind_wakeup(move |_| {
        tw.fetch_add(1, Ordering::SeqCst);
    });
    let mut term = TerminalApp::new(term_surface, 92, 24, TerminalColorMode::TrueColor);

    // 1. MCP 2026-07-28 initialize -> tools/list -> semantic.observe (resources/read & subscribe).
    let mut mcp = McpServerAdapter::new(
        handle.clone(),
        Actor::agent("workspace-janitor-mcp").with_session("mcp-2026"),
    );
    let boot = run_mcp_batch(
        &mut mcp,
        &[
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"resources/subscribe","params":{"uri":"ironside://semantic/summary"}}"#,
            r#"{"jsonrpc":"2.0","id":4,"method":"resources/read","params":{"uri":"ironside://semantic/summary"}}"#,
            r#"{"jsonrpc":"2.0","id":5,"method":"resources/read","params":{"uri":"ironside://semantic/tree"}}"#,
        ],
    );
    assert_eq!(
        boot[0]["result"]["protocolVersion"].as_str(),
        Some(MCP_PROTOCOL_VERSION)
    );
    let tools = boot[1]["result"]["tools"].as_array().expect("tools list");
    assert_eq!(tools.len(), 4);
    for tool in tools {
        validate_meta_schema(&tool["inputSchema"]).expect("valid Draft 2020-12 inputSchema");
    }
    let cleanup_tool = tools
        .iter()
        .find(|t| t["name"] == "pilot.execute_cleanup")
        .expect("pilot.execute_cleanup tool");
    assert_eq!(cleanup_tool["annotations"]["destructiveHint"], json!(true));

    let summary_json: Value =
        serde_json::from_str(boot[3]["result"]["contents"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(summary_json["revision"], json!(0));
    assert_eq!(summary_json["root"]["key"], json!("pilot"));

    let tree_json: Value =
        serde_json::from_str(boot[4]["result"]["contents"][0]["text"].as_str().unwrap()).unwrap();
    validate_instance(
        &export_core_schema(CoreSchemaName::SemanticTree),
        &tree_json,
    )
    .expect("observed SemanticTree matches Draft 2020-12");

    // 2. Human EditLease on `pilot/cleanup` blocks conflicting MCP Agent writes.
    let cleanup_key = SemanticKey::new("pilot/cleanup").unwrap();
    let human = Actor::human("desktop-reviewer");
    let _lease = handle
        .acquire_edit_lease(cleanup_key.clone(), human.clone(), 60)
        .wait()
        .expect("acquire edit lease");
    ui.sync_from_kernel();
    sync_layout(&mut rt, &mut layout);
    let lease_scene = SceneBuilder::build_for_runtime(&rt, &layout).expect("scene with lease");
    let lease_texts: Vec<String> = lease_scene
        .draw_calls
        .iter()
        .filter_map(|c| match c {
            DrawCall::RichText { spans, .. } => Some(rich_text_plain(spans)),
            _ => None,
        })
        .collect();
    assert!(
        lease_texts
            .iter()
            .any(|t| t.contains("EditLease: pilot/cleanup")),
        "status bar RichText must display active EditLease: {lease_texts:?}"
    );

    let blocked = run_mcp_batch(
        &mut mcp,
        &[
            r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"pilot.queue_cleanup","arguments":{"path":"target"},"_meta":{"target":"pilot/cleanup"}}}"#,
        ],
    );
    assert_eq!(
        blocked[0]["error"]["code"].as_i64(),
        Some(ERR_LEASE_CONFLICT)
    );
    assert_eq!(handle.snapshot().wait().revision, Revision::initial());
    assert!(handle.release_edit_lease(cleanup_key, human).wait());

    // 3. Agent queues `target` (Write -> Applied) and triggers high-risk `pilot.execute_cleanup`
    // (Destructive -> PendingApproval).
    let proposal = run_mcp_batch(
        &mut mcp,
        &[
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"pilot.queue_cleanup","arguments":{"path":"target"}}}"#,
            r#"{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"pilot.execute_cleanup","arguments":{"reason":"clean target cache"}}}"#,
        ],
    );
    let queue_resp = proposal
        .iter()
        .find(|f| f.get("id").and_then(Value::as_i64) == Some(7))
        .expect("queue response");
    assert!(queue_resp.get("error").is_none());
    assert_eq!(
        queue_resp["result"]["structuredContent"]["state"],
        json!("applied")
    );

    let exec_resp = proposal
        .iter()
        .find(|f| f.get("id").and_then(Value::as_i64) == Some(8))
        .expect("execute_cleanup response");
    assert!(exec_resp.get("error").is_none());
    assert_eq!(exec_resp["result"]["_meta"]["pendingApproval"], json!(true));
    let structured = &exec_resp["result"]["structuredContent"];
    validate_instance(
        &export_core_schema(CoreSchemaName::DispatchOutcome),
        structured,
    )
    .expect("PendingApproval matches CoreSchemaName::DispatchOutcome");
    assert_eq!(structured["state"], json!("pending_approval"));
    let approval_id = structured["id"].as_u64().expect("pending approval id");
    assert!(
        proposal.iter().any(|f| {
            f.get("method").and_then(Value::as_str) == Some("notifications/resources/updated")
        }),
        "MCP subscriber must receive resource update notification"
    );

    // 4. Same KernelHandle immediately updates BOTH Desktop RenderScene (with native
    // DrawCall::RichText + inline approval slot) AND Terminal TUI.
    ui.sync_from_kernel();
    sync_layout(&mut rt, &mut layout);
    let pending_scene = SceneBuilder::build_for_runtime(&rt, &layout).expect("pending scene");
    let rich_calls: Vec<&Vec<TextSpan>> = pending_scene
        .draw_calls
        .iter()
        .filter_map(|c| match c {
            DrawCall::RichText { spans, .. } => Some(spans),
            _ => None,
        })
        .collect();
    assert!(
        rich_calls.len() >= 4,
        "expected >= 4 native DrawCall::RichText calls from StreamingMarkdownView + status bar, got {}",
        rich_calls.len()
    );
    let all_spans: Vec<&TextSpan> = rich_calls.iter().flat_map(|v| v.iter()).collect();
    assert!(all_spans.iter().any(|s| s.style.bold));
    assert!(all_spans.iter().any(|s| s.style.italic));
    assert!(all_spans.iter().any(|s| s.style.strikethrough));
    assert!(all_spans.iter().any(|s| s.style.monospace));
    assert!(all_spans.iter().any(|s| {
        s.style.bold && s.style.background_color.is_some() && s.text.contains("内联审批拦截")
    }));

    assert!(term_wakes.load(Ordering::SeqCst) >= 1);
    assert!(term_sync.sync_if_dirty());
    assert!(term.flush_frame());
    assert!(
        term.renderer()
            .buffer()
            .to_plain_text()
            .contains("待人工审批")
    );

    // 5. Human clicks the inline `批准执行` button inside StreamingMarkdownView -> immediate
    // execution, Revision 1 -> 2, and live RenderScene + Terminal TUI update.
    click_semantic_key(
        &mut rt,
        &mut layout,
        &format!("pilot/inline-approval/approve-{approval_id}"),
    );
    assert_eq!(handle.snapshot().wait().revision, Revision::new(2));
    assert!(handle.snapshot().wait().pending_approvals.is_empty());

    let approved_scene = SceneBuilder::build_for_runtime(&rt, &layout).expect("approved scene");
    let approved_rich_texts: Vec<String> = approved_scene
        .draw_calls
        .iter()
        .filter_map(|c| match c {
            DrawCall::RichText { spans, .. } => Some(rich_text_plain(spans)),
            _ => None,
        })
        .collect();
    assert!(
        approved_rich_texts
            .iter()
            .any(|t| t.contains("已批准执行") && t.contains("rev #2")),
        "approved RenderScene must emit updated DrawCall::RichText at rev #2: {approved_rich_texts:?}"
    );
    assert!(
        !approved_rich_texts
            .iter()
            .any(|t| t.contains("内联审批拦截")),
        "inline pending banner must clear after human approval"
    );

    assert!(term_sync.sync_if_dirty());
    assert!(term.flush_frame());
    let final_term = term.renderer().buffer().to_plain_text();
    assert!(!final_term.contains("待人工审批"));
    assert!(final_term.contains("executed:1"));

    // 6. Export NDJSON Action Log via both KernelHandle & MCP resource and verify deterministic
    // replay reproduces exact Revision & SemanticTree field-for-field.
    let ndjson = handle
        .export_action_log_ndjson()
        .wait()
        .expect("export ndjson");
    let mcp_log = run_mcp_batch(
        &mut mcp,
        &[
            r#"{"jsonrpc":"2.0","id":9,"method":"resources/read","params":{"uri":"ironside://action-log/ndjson"}}"#,
        ],
    );
    assert_eq!(
        mcp_log[0]["result"]["contents"][0]["text"].as_str(),
        Some(ndjson.as_str())
    );

    let entries = parse_action_log_ndjson(&ndjson).expect("parse ndjson");
    assert!(
        entries
            .iter()
            .any(|e| matches!(e.outcome, ActionLogOutcome::PendingApproval { .. }))
    );
    assert!(entries.iter().any(|e| matches!(
        e.outcome,
        ActionLogOutcome::ApprovalDecided {
            status: ApprovalStatus::Approved,
            ..
        }
    )));

    let replayed =
        replay_action_log_ndjson(PilotE2eKernelApp::sample(), pilot_e2e_config(), &ndjson)
            .expect("deterministic replay succeeds");
    let live_snap = handle.snapshot().wait();
    assert_eq!(replayed.revision(), live_snap.revision);
    assert_eq!(replayed.semantic_tree(), &live_snap.semantic_tree);
    assert_eq!(replayed.app().executed_cleanups, vec!["target".to_string()]);
}

#[test]
fn default_deny_policy_rejects_unauthorized_actor_over_mcp() {
    let kernel = AgentKernel::mount_with_config(PilotE2eKernelApp::sample(), pilot_e2e_config())
        .expect("mount");
    let handle = KernelHandle::local(kernel);
    let mut mcp = McpServerAdapter::new(handle.clone(), Actor::plugin("untrusted-plugin"));

    let resp = mcp
        .handle_request(JsonRpcRequest {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id: Some(json!(1)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "pilot.queue_cleanup",
                "arguments": { "path": "target" }
            })),
        })
        .expect("plugin call response");
    assert_eq!(
        resp.error.as_ref().map(|e| e.code),
        Some(ERR_PERMISSION_DENIED)
    );
    assert_eq!(handle.snapshot().wait().revision, Revision::initial());
}
