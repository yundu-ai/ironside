use ironside_core::agent::{ActionRequest, Actor, ActorKind, DispatchOutcome};
use ironside_core::rich_text::TextSpan;
use ironside_engine::layout::LayoutTree;
use ironside_engine::runtime::Runtime;
use ironside_kernel::{AgentKernel, KernelHandle};
use ironside_protocol::jsonrpc::{JSONRPC_VERSION, JsonRpcRequest};
use ironside_protocol::mcp::McpServerAdapter;
use ironside_ui::flagship::{
    DaypulseApp, DaypulseKernelApp, DaypulseTab, daypulse_default_kernel_config,
};
use serde_json::json;

use super::{click_semantic_key, scene_rich_text_spans, scene_texts, sync_layout};

#[test]
fn human_ui_and_ai_agent_mcp_share_single_live_state_and_monotonic_revision() {
    let app = DaypulseApp::new();
    let handle = app.kernel_handle();
    let shared = app.shared_state();

    let mut rt = Runtime::new();
    let mut layout = LayoutTree::new();
    rt.mount(app.clone());
    sync_layout(&mut rt, &mut layout);

    let r0 = handle.snapshot().wait().revision.value();

    // 1. Human clicks floating `+` button -> opens sheet through AgentKernel.
    click_semantic_key(&mut rt, &mut layout, "daypulse/nav/sheet");
    let r1 = handle.snapshot().wait().revision.value();
    assert!(r1 > r0, "human opening sheet must advance kernel revision");
    assert!(shared.read().unwrap().log_sheet.is_open());

    // Settle sheet transition so submit pill is laid out cleanly, then human clicks submit.
    {
        let mut st = shared.write().unwrap();
        for _ in 0..8 {
            st.step_animations(100);
        }
        st.draft_title = "Human Essay".to_string();
        st.draft_duration_min = 40;
    }
    app.sync_from_kernel();
    click_semantic_key(&mut rt, &mut layout, "daypulse/sheet/submit");
    let r2 = handle.snapshot().wait().revision.value();
    assert!(
        r2 > r1,
        "human logging session must advance kernel revision"
    );
    assert_eq!(shared.read().unwrap().sessions[0].title, "Human Essay");

    // 2. Human clicks `My shelf` nav pill -> dispatches daypulse.switch_tab through AgentKernel.
    {
        let mut st = shared.write().unwrap();
        for _ in 0..8 {
            st.step_animations(100);
        }
    }
    app.state_signal().update(|s| {
        s.step_animations(500);
    });
    click_semantic_key(&mut rt, &mut layout, "daypulse/nav/my_shelf");
    let r3 = handle.snapshot().wait().revision.value();
    assert!(r3 > r2, "human switching tab must advance kernel revision");
    assert_eq!(shared.read().unwrap().active_tab, DaypulseTab::MyShelf);

    let snap_after_human = handle.snapshot().wait();
    let shelf_nav = snap_after_human
        .semantic_tree
        .nodes()
        .values()
        .find(|n| n.key.as_str() == "daypulse/nav/my_shelf")
        .expect("shelf nav semantic node");
    assert!(shelf_nav.state.selected);

    // 3. AI Agent dispatches directly via shared KernelHandle.
    let agent_res = handle
        .dispatch(ActionRequest::new(
            Actor::agent("planner-agent"),
            "daypulse.log_session",
            json!({
                "category": "movies",
                "title": "Quantum Dune",
                "notes": "Agent curated screening",
                "duration_min": 110
            }),
        ))
        .wait()
        .expect("agent log_session");
    assert!(matches!(agent_res, DispatchOutcome::Applied(_)));
    let r4 = handle.snapshot().wait().revision.value();
    assert!(r4 > r3, "agent log_session must advance monotonic revision");

    // 4. Real MCP 2026-07-28 server adapter executes `tools/call` on the EXACT same KernelHandle.
    let mut mcp = McpServerAdapter::new(handle.clone(), Actor::agent("mcp-copilot"));
    let log_resp = mcp
        .handle_request(JsonRpcRequest {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id: Some(json!(1)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "daypulse.log_session",
                "arguments": {
                    "category": "music",
                    "title": "MCP Symphonic",
                    "notes": "Logged via MCP 2026-07-28",
                    "duration_min": 75
                }
            })),
        })
        .expect("mcp log_session response");
    assert!(
        log_resp.error.is_none(),
        "MCP log_session error: {:?}",
        log_resp.error
    );
    let r5 = handle.snapshot().wait().revision.value();
    assert!(r5 > r4);

    let tab_resp = mcp
        .handle_request(JsonRpcRequest {
            jsonrpc: JSONRPC_VERSION.to_string(),
            id: Some(json!(2)),
            method: "tools/call".to_string(),
            params: Some(json!({
                "name": "daypulse.switch_tab",
                "arguments": { "tab": "today" }
            })),
        })
        .expect("mcp switch_tab response");
    assert!(
        tab_resp.error.is_none(),
        "MCP switch_tab error: {:?}",
        tab_resp.error
    );
    let r6 = app.sync_from_kernel();
    assert!(r6 > r5);
    assert_eq!(app.revision_signal().get(), r6);

    // 5. Mounted UI RenderScene and SemanticTree both reflect Human + Agent + MCP edits live.
    sync_layout(&mut rt, &mut layout);
    let texts = scene_texts(&rt, &layout);
    assert!(
        texts.iter().any(|t| t.contains("Human Essay")),
        "RenderScene should show human session: {texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.contains("Quantum Dune")),
        "RenderScene should show direct agent session: {texts:?}"
    );
    assert!(
        texts.iter().any(|t| t.contains("MCP Symphonic")),
        "RenderScene should show MCP agent session: {texts:?}"
    );

    let final_snap = handle.snapshot().wait();
    assert_eq!(final_snap.revision.value(), r6);
    assert!(final_snap.semantic_tree.nodes().values().any(|n| {
        n.label
            .as_deref()
            .is_some_and(|l| l.contains("MCP Symphonic"))
    }));
    assert!(final_snap.semantic_tree.nodes().values().any(|n| {
        n.label
            .as_deref()
            .is_some_and(|l| l.contains("Quantum Dune"))
    }));
    assert!(
        final_snap
            .semantic_tree
            .nodes()
            .values()
            .any(|n| n.key.as_str() == "daypulse/nav/today" && n.state.selected)
    );

    let log = handle.action_log().wait().expect("action log");
    assert!(log.iter().any(|e| e.actor.kind == ActorKind::Human));
    assert!(log.iter().any(|e| e.actor.kind == ActorKind::Agent));
}

#[test]
fn daypulse_render_scene_emits_native_rich_text_multi_style_spans_in_today_and_recap() {
    let app = DaypulseApp::new();
    let handle = app.kernel_handle();

    let mut rt = Runtime::new();
    let mut layout = LayoutTree::new();
    rt.mount(app.clone());
    sync_layout(&mut rt, &mut layout);

    // Populate both Human and Agent entries in the live Action Log.
    click_semantic_key(&mut rt, &mut layout, "daypulse/day/6");
    let _ = handle
        .dispatch(ActionRequest::new(
            Actor::agent("insight-agent"),
            "daypulse.log_session",
            json!({
                "category": "reading",
                "title": "RichText Native Proof",
                "notes": "Multi-style inline spans",
                "duration_min": 60
            }),
        ))
        .wait()
        .expect("agent log_session");
    app.sync_from_kernel();
    sync_layout(&mut rt, &mut layout);

    let today_rich = scene_rich_text_spans(&rt, &layout);
    assert!(
        today_rich.len() >= 3,
        "expected >= 3 native DrawCall::RichText calls in Today view, got {}",
        today_rich.len()
    );
    let today_spans: Vec<&TextSpan> = today_rich.iter().flat_map(|v| v.iter()).collect();
    assert!(
        today_spans.iter().any(|s| s.style.bold
            && s.style.background_color.is_some()
            && s.text.contains("AI CO-PILOT")),
        "Today RichText must include colored bold AI CO-PILOT badge span: {today_spans:?}"
    );
    assert!(
        today_spans
            .iter()
            .any(|s| s.style.bold && s.text.contains('%')),
        "Today RichText must include bold goal percentage metric span: {today_spans:?}"
    );
    assert!(
        today_spans
            .iter()
            .any(|s| s.style.monospace && s.text.contains("rev #")),
        "Today RichText must include monospace Revision span: {today_spans:?}"
    );
    assert!(
        today_spans
            .iter()
            .any(|s| s.style.strikethrough && s.text.contains("6h")),
        "Today RichText must include strikethrough old weekly goal comparison span: {today_spans:?}"
    );
    assert!(
        today_spans.iter().any(|s| s.text.contains("[AGENT]")),
        "Today Action Log feed must render styled [AGENT] span: {today_spans:?}"
    );
    assert!(
        today_spans.iter().any(|s| s.text.contains("[HUMAN]")),
        "Today Action Log feed must render styled [HUMAN] span: {today_spans:?}"
    );

    // Switch to WeeklyRecap and verify native DrawCall::RichText insight card there too.
    click_semantic_key(&mut rt, &mut layout, "daypulse/today/recap");
    let recap_rich = scene_rich_text_spans(&rt, &layout);
    assert!(
        recap_rich.len() >= 2,
        "expected >= 2 native DrawCall::RichText calls in WeeklyRecap view, got {}",
        recap_rich.len()
    );
    let recap_spans: Vec<&TextSpan> = recap_rich.iter().flat_map(|v| v.iter()).collect();
    assert!(
        recap_spans.iter().any(|s| s.style.bold
            && s.style.background_color.is_some()
            && s.text.contains("WEEKLY INSIGHT")),
        "WeeklyRecap RichText must include colored WEEKLY INSIGHT badge: {recap_spans:?}"
    );
    assert!(
        recap_spans
            .iter()
            .any(|s| s.style.strikethrough && s.text.contains("6h")),
        "WeeklyRecap RichText must include strikethrough old goal comparison: {recap_spans:?}"
    );
    assert!(
        recap_spans
            .iter()
            .any(|s| s.style.monospace && s.text.contains("rev #")),
        "WeeklyRecap RichText must include monospace Revision span: {recap_spans:?}"
    );
}

#[test]
fn from_kernel_with_spawned_worker_syncs_revision_and_state_to_ui() {
    let kernel_app = DaypulseKernelApp::with_sample_data();
    let shared = kernel_app.shared_state();
    let kernel = AgentKernel::mount_with_config(kernel_app, daypulse_default_kernel_config())
        .expect("mount kernel");
    let handle = KernelHandle::spawn(kernel);

    let app = DaypulseApp::from_kernel(handle.clone(), shared);
    let mut rt = Runtime::new();
    let mut layout = LayoutTree::new();
    rt.mount(app.clone());
    sync_layout(&mut rt, &mut layout);

    let before_rev = app.revision_signal().get();
    let _ = handle
        .dispatch(ActionRequest::new(
            Actor::agent("bg-worker"),
            "daypulse.log_session",
            json!({
                "category": "reading",
                "title": "Cross-Thread Sync Book",
                "notes": "Dispatched on KernelHandle::spawn worker",
                "duration_min": 55
            }),
        ))
        .wait()
        .expect("spawned worker log_session");

    let synced_rev = app.sync_from_kernel();
    assert!(synced_rev > before_rev);
    assert_eq!(app.revision_signal().get(), synced_rev);

    sync_layout(&mut rt, &mut layout);
    let texts = scene_texts(&rt, &layout);
    assert!(
        texts.iter().any(|t| t == "Cross-Thread Sync Book"),
        "UI must reflect cross-thread spawned worker kernel mutation after sync_from_kernel"
    );
}
