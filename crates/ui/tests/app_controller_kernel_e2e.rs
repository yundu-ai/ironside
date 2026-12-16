//! Offline 3x headless GPU + in-memory duplex MCP/CLI Agent end-to-end test seam for Stage 3B.

use std::io::Cursor;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use ironside_core::agent::{Actor, Revision};
use ironside_core::semantic::SemanticKey;
use ironside_kernel::{AgentKernel, KernelHandle};
use ironside_protocol::cli::{EXIT_OK, cli_envelope_schema, execute_cli};
use ironside_protocol::jsonrpc::ERR_LEASE_CONFLICT;
use ironside_protocol::mcp::{McpServerAdapter, serve_stream};
use ironside_protocol::schema::validate_instance;
use ironside_ui::todo_app::{TodoKernelApp, todo_default_kernel_config, todo_view_overrides};
use ironside_ui::{
    AppController, AppLifecycleState, SemanticRenderMetrics, TouchPhase, WidgetKind,
};
use serde_json::{Value, json};

fn run_mcp_batch(adapter: &mut McpServerAdapter, lines: &[&str]) -> Vec<Value> {
    struct SharedSink(Arc<Mutex<Vec<u8>>>);
    impl std::io::Write for SharedSink {
        fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
            self.0.lock().unwrap().extend_from_slice(buf);
            Ok(buf.len())
        }
        fn flush(&mut self) -> std::io::Result<()> {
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
    .expect("memory duplex MCP stream succeeds");
    let raw = String::from_utf8(sink.lock().unwrap().clone()).unwrap();
    raw.lines()
        .filter(|l| !l.trim().is_empty())
        .map(|l| serde_json::from_str::<Value>(l).expect("valid JSON-RPC frame"))
        .collect()
}

fn run_todo_cli(handle: &KernelHandle, argv: &[&str]) -> (u8, Value, String) {
    let mut stdout = Vec::new();
    let mut stderr = Vec::new();
    let code = execute_cli(
        argv,
        handle,
        None::<fn(&str) -> Result<_, String>>,
        &mut stdout,
        &mut stderr,
    );
    let out_str = String::from_utf8(stdout).unwrap();
    let err_str = String::from_utf8(stderr).unwrap();
    let json_val: Value = serde_json::from_str(out_str.trim()).expect("valid CLI JSON stdout");
    validate_instance(&cli_envelope_schema(), &json_val).expect("CLI output matches Draft 2020-12");
    (code.code(), json_val, err_str)
}

fn find_widget_center_physical(controller: &AppController, needle: &str) -> Option<(f32, f32)> {
    let app = controller.app()?;
    let tree = app.runtime().widget_tree()?;
    let scale = app.scale_factor();
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let widget = tree.get(id)?;
        if let WidgetKind::Text(text) = widget.kind()
            && text.contains(needle)
        {
            let rect = app.layout().geometry(id)?.rect;
            return Some((
                (rect.x + rect.width * 0.5) * scale,
                (rect.y + rect.height * 0.5) * scale,
            ));
        }
        for &child in widget.children().iter().rev() {
            stack.push(child);
        }
    }
    None
}

fn widget_tree_contains_text(controller: &AppController, needle: &str) -> bool {
    find_widget_center_physical(controller, needle).is_some()
}

#[test]
fn mobile_3x_headless_gpu_and_mcp_cli_agent_full_collaboration_and_lifecycle_e2e() {
    // 1. Mount TodoKernelApp + attach mobile AppController with mobile metrics & RedrawCallback.
    let kernel = AgentKernel::mount_with_config(
        TodoKernelApp::with_sample_items(),
        todo_default_kernel_config(),
    )
    .expect("mount TodoKernelApp");
    let handle = KernelHandle::spawn(kernel);

    let wakes = Arc::new(AtomicUsize::new(0));
    let wakes_ref = Arc::clone(&wakes);
    let mut ctrl = AppController::new();
    ctrl.set_redraw_callback(move || {
        wakes_ref.fetch_add(1, Ordering::SeqCst);
    });
    ctrl.start_with_kernel(
        handle.clone(),
        Actor::human("mobile-user").with_session("mobile"),
        SemanticRenderMetrics::mobile(),
        todo_view_overrides(),
    );
    assert_eq!(ctrl.state(), AppLifecycleState::StartedNoSurface);
    assert!(handle.snapshot().wait().active_leases.is_empty());

    ctrl.attach_headless_surface(1170, 2532, 3.0)
        .expect("attach 3x portrait headless GPU surface");
    assert_eq!(ctrl.state(), AppLifecycleState::Active);
    let frame_initial = ctrl
        .render_frame()
        .expect("initial 3x render")
        .expect("initial RGBA frame");
    assert_eq!((frame_initial.width, frame_initial.height), (1170, 2532));

    let mut mcp = McpServerAdapter::new(
        handle.clone(),
        Actor::agent("coding-agent").with_session("mcp-mobile-e2e"),
    );

    // 2. Tap `todo/input` at computed physical coordinates -> acquires EditLease -> blocks MCP agent.
    let (input_x, input_y) =
        find_widget_center_physical(&ctrl, "输入待办").expect("locate mobile todo/input");
    assert!(ctrl.on_touch(TouchPhase::Down, input_x, input_y));
    assert!(!ctrl.on_touch(TouchPhase::Up, input_x, input_y));
    assert_eq!(handle.snapshot().wait().active_leases.len(), 1);

    let conflict_frames = run_mcp_batch(
        &mut mcp,
        &[
            r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"todo.add","arguments":{"title":"租约冲突拦截"},"_meta":{"target":"todo/input"}}}"#,
        ],
    );
    assert_eq!(
        conflict_frames[0]["error"]["code"].as_i64(),
        Some(ERR_LEASE_CONFLICT)
    );
    assert_eq!(handle.snapshot().wait().revision, Revision::initial());

    // 3. Soft keyboard text input + backspace + Enter submit -> commits Revision(1) & updates pixels.
    assert!(ctrl.handle_text_input("移动端协同X"));
    assert!(ctrl.handle_backspace());
    assert!(ctrl.handle_submit());
    assert_eq!(handle.snapshot().wait().revision, Revision::new(1));
    assert_eq!(ctrl.revision(), Some(Revision::new(1)));
    let frame_after_mobile_add = ctrl
        .render_frame()
        .expect("render after mobile submit")
        .expect("updated RGBA frame");
    assert_ne!(frame_initial.pixels, frame_after_mobile_add.pixels);
    assert!(widget_tree_contains_text(&ctrl, "移动端协同"));

    // 4. External headless CLI toggles item 3 -> Revision(2); MCP agent triggers destructive delete -> PendingApproval.
    let (cli_code, cli_env, cli_err) = run_todo_cli(
        &handle,
        &[
            "todo-agent",
            "--json",
            "invoke",
            "todo.toggle",
            "--params",
            r#"{"id":3}"#,
            "--expected-revision",
            "1",
        ],
    );
    assert_eq!(cli_code, EXIT_OK);
    assert!(cli_err.is_empty());
    assert_eq!(cli_env["data"]["revision"], json!(2));

    let wakes_before_agent = wakes.load(Ordering::SeqCst);
    assert!(wakes_before_agent >= 1);
    assert!(ctrl.sync_from_kernel_if_dirty());
    assert_eq!(ctrl.revision(), Some(Revision::new(2)));
    let frame_after_cli = ctrl
        .render_frame()
        .expect("render after CLI toggle")
        .expect("CLI frame");
    assert_ne!(frame_after_mobile_add.pixels, frame_after_cli.pixels);

    let wakes_before_delete = wakes.load(Ordering::SeqCst);
    let del_frames = run_mcp_batch(
        &mut mcp,
        &[
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"todo.delete","arguments":{"id":1},"_meta":{"target":"todo/list/item:1"}}}"#,
        ],
    );
    let structured = &del_frames[0]["result"]["structuredContent"];
    assert_eq!(structured["state"].as_str(), Some("pending_approval"));

    // 5. RedrawCallback wakes mobile controller; main-thread sync + render displays ApprovalPanel.
    assert!(wakes.load(Ordering::SeqCst) > wakes_before_delete);
    assert!(ctrl.sync_from_kernel_if_dirty());
    assert_eq!(ctrl.pending_approvals().len(), 1);
    let frame_with_approval = ctrl
        .render_frame()
        .expect("render approval panel")
        .expect("approval RGBA frame");
    assert_ne!(frame_after_cli.pixels, frame_with_approval.pixels);
    assert!(widget_tree_contains_text(&ctrl, "待人工审批"));
    assert!(widget_tree_contains_text(&ctrl, "[批准]"));
    assert!(widget_tree_contains_text(&ctrl, "[拒绝]"));

    // 6. Single-finger tap on `[批准]` physical center routes through Hit Test -> commits Revision(3).
    let (approve_x, approve_y) =
        find_widget_center_physical(&ctrl, "[批准]").expect("locate mobile approve button");
    assert!(ctrl.on_touch(TouchPhase::Down, approve_x, approve_y));
    assert!(!ctrl.on_touch(TouchPhase::Up, approve_x, approve_y));
    assert_eq!(handle.snapshot().wait().revision, Revision::new(3));
    assert_eq!(ctrl.revision(), Some(Revision::new(3)));
    assert!(ctrl.pending_approvals().is_empty());
    let frame_after_approve = ctrl
        .render_frame()
        .expect("render after approve")
        .expect("post-approve RGBA frame");
    assert_ne!(frame_with_approval.pixels, frame_after_approve.pixels);
    assert!(!widget_tree_contains_text(&ctrl, "待人工审批"));
    assert!(
        handle
            .snapshot()
            .wait()
            .semantic_tree
            .get_by_key(&SemanticKey::new("todo/list/item:1").unwrap())
            .is_none()
    );

    // 7. Tap `todo/input` again to hold an EditLease, then background -> leases immediately drop to 0.
    let (input_x2, input_y2) =
        find_widget_center_physical(&ctrl, "输入待办").expect("relocate mobile todo/input");
    assert!(ctrl.on_touch(TouchPhase::Down, input_x2, input_y2));
    assert_eq!(handle.snapshot().wait().active_leases.len(), 1);

    let wakes_before_bg = wakes.load(Ordering::SeqCst);
    ctrl.on_background();
    assert_eq!(ctrl.state(), AppLifecycleState::Paused);
    assert!(ctrl.render_frame().expect("paused skip").is_none());
    assert!(handle.snapshot().wait().active_leases.is_empty());
    assert!(ctrl.kernel_handle().is_some());

    // 8. While backgrounded, MCP agent writes to `todo/input` without conflict -> Revision(4), no redundant wakeups.
    let bg_add_frames = run_mcp_batch(
        &mut mcp,
        &[
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"todo.add","arguments":{"title":"后台写入恢复项"},"_meta":{"target":"todo/input"}}}"#,
        ],
    );
    assert!(bg_add_frames[0].get("error").is_none());
    assert_eq!(handle.snapshot().wait().revision, Revision::new(4));
    assert_eq!(wakes.load(Ordering::SeqCst), wakes_before_bg);

    // 9. Resume foreground -> force sync_now() catches up to Revision(4) & renders fresh 3x frame.
    ctrl.resume_headless_surface(1170, 2532, 3.0)
        .expect("resume 3x headless surface");
    assert_eq!(ctrl.state(), AppLifecycleState::Active);
    assert_eq!(ctrl.revision(), Some(Revision::new(4)));
    let frame_resumed = ctrl
        .render_frame()
        .expect("resumed render")
        .expect("resumed RGBA frame");
    assert_eq!((frame_resumed.width, frame_resumed.height), (1170, 2532));
    assert_ne!(frame_after_approve.pixels, frame_resumed.pixels);
    assert!(widget_tree_contains_text(&ctrl, "后台写入恢复项"));
}
