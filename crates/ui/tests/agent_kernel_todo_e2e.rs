//! 阶段 1 总验收端到端集成测试（联合全部 3 层已确认测试 Seam）：
//! 同一无头 `AgentKernel(TodoKernelApp)` 实例同时附着：
//! 1. 内存双工 JSON-RPC 2.0 / MCP 协议适配与标准化无头 `--json` CLI；
//! 2. 离线 Terminal `CellBuffer` 渲染面；
//! 3. 离线 Desktop GPU 无头离屏 RGBA 像素渲染面；
//!
//! 并验证 EditLease 防护、Approval 跨端审批、三端 Revision 与画面同步一致以及 NDJSON 确定性回放。

use std::io::Cursor;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicUsize, Ordering},
};

use ironside_core::agent::{Actor, Revision};
use ironside_core::geometry::Size;
use ironside_core::semantic::SemanticKey;
use ironside_kernel::{
    AgentKernel, KernelHandle, parse_action_log_ndjson, replay_action_log_ndjson,
};
use ironside_protocol::cli::{
    CliReplaySummary, EXIT_CONFLICT, EXIT_OK, EXIT_USAGE_OR_CONTRACT, cli_envelope_schema,
    execute_cli,
};
use ironside_protocol::jsonrpc::ERR_LEASE_CONFLICT;
use ironside_protocol::mcp::{MCP_PROTOCOL_VERSION, McpServerAdapter, serve_stream};
use ironside_protocol::schema::{
    CoreSchemaName, export_core_schema, validate_instance, validate_meta_schema,
};
use ironside_ui::todo_app::{TodoKernelApp, todo_default_kernel_config, todo_view_overrides};
use ironside_ui::{
    DesktopApp, GpuRenderer, KernelSurface, Key, KeyModifiers, PointerButton,
    SemanticRenderMetrics, TerminalApp, TerminalColorMode, TerminalInput, WidgetKind,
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
    let replay_fn = |ndjson: &str| -> Result<CliReplaySummary, String> {
        let count = parse_action_log_ndjson(ndjson)?.len();
        let replayed = replay_action_log_ndjson(
            TodoKernelApp::with_sample_items(),
            todo_default_kernel_config().with_human_attached(true),
            ndjson,
        )?;
        Ok(CliReplaySummary {
            revision: replayed.revision(),
            total_nodes: replayed.semantic_tree().len(),
            replayed_entries: count,
        })
    };
    let code = execute_cli(argv, handle, Some(replay_fn), &mut stdout, &mut stderr);
    let out_str = String::from_utf8(stdout).unwrap();
    let err_str = String::from_utf8(stderr).unwrap();
    let json_val: Value = serde_json::from_str(out_str.trim()).expect("valid CLI JSON stdout");
    validate_instance(&cli_envelope_schema(), &json_val).expect("CLI output matches Draft 2020-12");
    (code.code(), json_val, err_str)
}

fn find_desktop_widget_center_physical(
    app: &DesktopApp,
    text_contains: &str,
) -> Option<(f64, f64)> {
    let tree = app.runtime().widget_tree()?;
    let scale = app.scale_factor();
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let widget = tree.get(id)?;
        if let WidgetKind::Text(t) = widget.kind()
            && t.contains(text_contains)
        {
            let rect = app.layout().geometry(id)?.rect;
            return Some((
                f64::from((rect.x + rect.width * 0.5) * scale),
                f64::from((rect.y + rect.height * 0.5) * scale),
            ));
        }
        for &child in widget.children().iter().rev() {
            stack.push(child);
        }
    }
    None
}

#[test]
fn multi_surface_todo_agent_kernel_end_to_end_collaboration_and_replay() {
    // 0. 启动单个无头 TodoKernelApp 内核实例
    let kernel = AgentKernel::mount_with_config(
        TodoKernelApp::with_sample_items(),
        todo_default_kernel_config(),
    )
    .expect("mount TodoKernelApp");
    let handle = KernelHandle::spawn(kernel);

    // 附着 Terminal 渲染面（带 SemanticKey 定制标题覆写与外部唤醒计数）
    let (term_surface, term_sync) = KernelSurface::attach(
        handle.clone(),
        Actor::human("alice").with_session("terminal-1"),
        SemanticRenderMetrics::terminal(),
        todo_view_overrides(),
    );
    let term_wakes = Arc::new(AtomicUsize::new(0));
    let tw = Arc::clone(&term_wakes);
    let _term_sub = term_sync.bind_wakeup(move |_| {
        tw.fetch_add(1, Ordering::SeqCst);
    });
    let mut term = TerminalApp::new(term_surface, 88, 24, TerminalColorMode::TrueColor);

    // 附着 Desktop GPU 渲染面（2x HiDPI 无头离屏像素 Seam）
    let (gpu_surface, gpu_sync) = KernelSurface::attach(
        handle.clone(),
        Actor::human("alice").with_session("desktop-1"),
        SemanticRenderMetrics::desktop(),
        todo_view_overrides(),
    );
    let gpu_wakes = Arc::new(AtomicUsize::new(0));
    let gw = Arc::clone(&gpu_wakes);
    let _gpu_sub = gpu_sync.bind_wakeup(move |_| {
        gw.fetch_add(1, Ordering::SeqCst);
    });
    let logical = Size::new(760.0, 520.0);
    let scale = 2.0_f32;
    let mut desktop = DesktopApp::new(gpu_surface, logical, scale);
    let mut gpu = GpuRenderer::new_headless().expect("headless GPU");
    let frame_initial = gpu
        .render_to_rgba(
            &desktop.take_scene_if_needed().expect("initial GPU frame"),
            logical,
            scale,
        )
        .expect("render initial GPU frame");

    // 附着 MCP Agent 适配器（同一内核实例）
    let mut mcp = McpServerAdapter::new(
        handle.clone(),
        Actor::agent("coding-agent").with_session("mcp-session-1"),
    );

    // 1. 验证 MCP 握手、全部 Todo Action InputSchema 通过 Draft 2020-12 Meta-Schema 校验并订阅变更
    let init_frames = run_mcp_batch(
        &mut mcp,
        &[
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"tools/list"}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"resources/subscribe","params":{"uri":"ironside://semantic/summary"}}"#,
        ],
    );
    assert_eq!(
        init_frames[0]["result"]["protocolVersion"].as_str(),
        Some(MCP_PROTOCOL_VERSION)
    );
    let tools = init_frames[1]["result"]["tools"].as_array().unwrap();
    assert_eq!(tools.len(), 6);
    for tool in tools {
        validate_meta_schema(&tool["inputSchema"]).expect("todo tool schema valid Draft 2020-12");
    }

    // 2. 人类在 Terminal 聚焦 todo/input -> 自动持有 EditLease -> MCP Agent 冲突写入被阻断 (-32003)
    term.focus_next();
    let conflict_frames = run_mcp_batch(
        &mut mcp,
        &[
            r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"todo.add","arguments":{"title":"冲突插入"},"_meta":{"target":"todo/input"}}}"#,
        ],
    );
    assert_eq!(
        conflict_frames[0]["error"]["code"].as_i64(),
        Some(ERR_LEASE_CONFLICT)
    );
    assert_eq!(handle.snapshot().wait().revision, Revision::initial());

    // 3. 人类在 Terminal 输入中文待办并按 Enter -> 提交 todo.add (Revision -> 1)
    for ch in "完成内核验收".chars() {
        term.handle_input(TerminalInput::Key {
            key: Key::Character(ch.to_string()),
            modifiers: KeyModifiers::default(),
        });
    }
    term.handle_input(TerminalInput::Key {
        key: Key::Enter,
        modifiers: KeyModifiers::default(),
    });
    assert_eq!(handle.snapshot().wait().revision, Revision::new(1));
    let term_text = term.renderer().buffer().to_plain_text();
    assert!(term_text.contains("Ironside Agent Todo · 协同待办"));
    assert!(term_text.contains("完成内核验收"));

    // 4. 标准化无头 CLI (--json) 校验 Schema 错误 (2)、乐观并发冲突 (4) 与正常勾选 todo.toggle (0, Revision -> 2)
    let (bad_code, _, _) = run_todo_cli(
        &handle,
        &[
            "todo-agent",
            "--json",
            "invoke",
            "todo.add",
            "--params",
            r#"{"title":"","unknown":true}"#,
        ],
    );
    assert_eq!(bad_code, EXIT_USAGE_OR_CONTRACT);

    let (stale_code, _, _) = run_todo_cli(
        &handle,
        &[
            "todo-agent",
            "--json",
            "invoke",
            "todo.toggle",
            "--params",
            r#"{"id":3}"#,
            "--expected-revision",
            "0",
        ],
    );
    assert_eq!(stale_code, EXIT_CONFLICT);

    let (ok_code, toggle_env, err_str) = run_todo_cli(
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
            "--traceparent",
            "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
        ],
    );
    assert_eq!(ok_code, EXIT_OK);
    assert!(err_str.is_empty());
    assert_eq!(toggle_env["data"]["revision"], json!(2));

    // 5. MCP Agent 发起高风险破坏性删除 todo.delete { id: 1 } -> 挂起为原生 Approval + 唤醒双端 UI
    let del_frames = run_mcp_batch(
        &mut mcp,
        &[
            r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"todo.delete","arguments":{"id":1},"_meta":{"target":"todo/list/item:1"}}}"#,
        ],
    );
    let del_resp = del_frames
        .iter()
        .find(|f| f.get("id").and_then(Value::as_i64) == Some(5))
        .expect("delete response");
    let structured = &del_resp["result"]["structuredContent"];
    validate_instance(
        &export_core_schema(CoreSchemaName::DispatchOutcome),
        structured,
    )
    .expect("pending DispatchOutcome matches Draft 2020-12");
    assert_eq!(structured["state"].as_str(), Some("pending_approval"));
    assert!(
        del_frames.iter().any(|f| {
            f.get("method").and_then(Value::as_str) == Some("notifications/resources/updated")
        }),
        "MCP subscriber receives resource update notification for pending approval"
    );
    assert!(term_wakes.load(Ordering::SeqCst) >= 1);
    assert!(gpu_wakes.load(Ordering::SeqCst) >= 1);

    // 同步 Terminal 与 Desktop GPU，确认双端均呈现出待审批面板
    assert!(term_sync.sync_if_dirty());
    assert!(term.flush_frame());
    assert!(
        term.renderer()
            .buffer()
            .to_plain_text()
            .contains("待人工审批")
    );

    assert!(gpu_sync.sync_if_dirty());
    assert!(desktop.flush_external_updates());
    let frame_with_approval = gpu
        .render_to_rgba(
            &desktop
                .take_scene_if_needed()
                .expect("GPU redraw with approval panel"),
            logical,
            scale,
        )
        .expect("render GPU approval frame");
    assert_ne!(frame_initial.pixels, frame_with_approval.pixels);

    // 6. 人类在 Desktop GPU 端以 2x HiDPI 物理坐标点击「[批准]」按钮 -> 批准执行 (Revision -> 3)
    let (approve_x, approve_y) =
        find_desktop_widget_center_physical(&desktop, "[批准]").expect("locate GPU approve button");
    assert!(desktop.handle_physical_click(approve_x, approve_y, PointerButton::Left));
    assert_eq!(handle.snapshot().wait().revision, Revision::new(3));

    let frame_after_approve = gpu
        .render_to_rgba(
            &desktop
                .take_scene_if_needed()
                .expect("GPU redraw after approve"),
            logical,
            scale,
        )
        .expect("render GPU after approve");
    assert_ne!(frame_with_approval.pixels, frame_after_approve.pixels);

    // 7. 同步 Terminal 与读取 MCP Resource，验证三端 Revision 与数据内容完全一致
    assert!(term_sync.sync_if_dirty());
    assert!(term.flush_frame());
    let final_term = term.renderer().buffer().to_plain_text();
    assert!(!final_term.contains("体验 Ironside Agent Kernel"));
    assert!(!final_term.contains("待人工审批"));
    assert!(final_term.contains("完成内核验收"));

    let mcp_read = run_mcp_batch(
        &mut mcp,
        &[
            r#"{"jsonrpc":"2.0","id":6,"method":"resources/read","params":{"uri":"ironside://semantic/tree"}}"#,
        ],
    );
    let tree_text = mcp_read[0]["result"]["contents"][0]["text"]
        .as_str()
        .unwrap();
    let tree_json: Value = serde_json::from_str(tree_text).unwrap();
    validate_instance(
        &export_core_schema(CoreSchemaName::SemanticTree),
        &tree_json,
    )
    .expect("final MCP SemanticTree matches Draft 2020-12");
    assert!(
        handle
            .snapshot()
            .wait()
            .semantic_tree
            .get_by_key(&SemanticKey::new("todo/list/item:1").unwrap())
            .is_none()
    );
    assert!(
        handle
            .snapshot()
            .wait()
            .semantic_tree
            .get_by_key(&SemanticKey::new("todo/list/item:3").unwrap())
            .is_some()
    );

    // 8. CLI 导出标准 NDJSON Action Log 并离线确定性重放至全新 TodoKernelApp 实例
    let (exp_code, exported, _) = run_todo_cli(&handle, &["todo-agent", "--json", "log", "export"]);
    assert_eq!(exp_code, EXIT_OK);
    let ndjson = exported["data"]["ndjson"].as_str().unwrap();

    let (rep_code, replay_env, _) = run_todo_cli(
        &handle,
        &["todo-agent", "--json", "log", "replay", "--ndjson", ndjson],
    );
    assert_eq!(rep_code, EXIT_OK);
    assert_eq!(replay_env["data"]["revision"], json!(3));

    let direct_replayed = replay_action_log_ndjson(
        TodoKernelApp::with_sample_items(),
        todo_default_kernel_config().with_human_attached(true),
        ndjson,
    )
    .expect("direct deterministic replay");
    assert_eq!(
        direct_replayed.revision(),
        handle.snapshot().wait().revision
    );
    assert_eq!(
        direct_replayed.semantic_tree(),
        &handle.snapshot().wait().semantic_tree
    );
}
