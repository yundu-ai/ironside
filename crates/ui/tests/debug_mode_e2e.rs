//! End-to-end verification of Ironside's industry-standard headless-first Debug Mode:
//! - Structured typed fields, nested RAII spans, counters, and FrameId across all layers
//! - Automated `TreeDoctor`, `FrameAnalyzer`, and `CausalExplainer`
//! - Perfetto Chrome Trace Event JSON (Metadata `M`, Spans `X`, Counters `C`, Flows `s`/`f`)
//! - Live read-only MCP `2025-03-26` + JSON-RPC 2.0 Inspector over local Unix socket
//! - Remote Inspector widget highlight rendering without mutating app state
//! - Headless Mobile C-FFI `ironside_app_debug_snapshot_json` export

#![cfg(feature = "debug")]

use ironside_core::component::{BuildContext, Component, WidgetNode, WidgetSemantics};
use ironside_core::geometry::Size;
use ironside_core::scene::DrawCall;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{Color, FlexDirection, FlexLayout, LayoutMode, Style};
use ironside_debug::{DebugEventKind, DebugLayer};
use ironside_devtools::{
    DebugModeConfig, DebugModeGuard, FrameAnalyzer, TreeDoctor, capture_ui_snapshot,
    clear_captured_frame, clear_ui_snapshot, explain_frame, export_chrome_trace_json, flush_frame,
    latest_ui_snapshot, publish_captured_frame, set_highlighted_widget,
};
use ironside_engine::runtime::PointerButton;
use ironside_reactivity::Signal;
use ironside_render_gpu::GpuRenderer;
use ironside_ui::DesktopApp;
use ironside_widget::Button;

struct DebugCounterApp {
    count: Signal<u32>,
}

impl Component for DebugCounterApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let sig = self.count;
        WidgetNode::container(vec![
            WidgetNode::text(format!("Count: {}", self.count.get())),
            WidgetNode::component(
                Button::new("Increment")
                    .semantic_key(SemanticKey::new("demo/increment").unwrap())
                    .on_click(move || {
                        sig.set(sig.get() + 1);
                    }),
            ),
            // Deliberate UI bug: interactive semantic button without focusable or label, zero size.
            WidgetNode::container(Vec::new())
                .with_style(Style {
                    width: Some(0.0),
                    height: Some(0.0),
                    ..Style::default()
                })
                .semantics(WidgetSemantics::new(
                    SemanticKey::new("demo/broken-btn").unwrap(),
                    SemanticRole::Button,
                )),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 8.0,
                ..FlexLayout::default()
            })),
            ..Style::default()
        })
    }
}

#[test]
fn debug_mode_full_headless_loop_spans_doctor_perfetto_mcp_highlight_and_cffi() {
    let tmp = std::env::temp_dir().join(format!("ironside-debug-e2e-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    let trace_path = tmp.join("session.ironside-trace");
    let discovery_dir = tmp.join("discovery");

    ironside_debug::clear_sinks();
    set_highlighted_widget(None);
    clear_ui_snapshot();
    clear_captured_frame();
    let _ = ironside_debug::drain_events();

    let mut cfg = DebugModeConfig::new("debug-e2e-app");
    cfg.pretty_stderr = false;
    cfg.trace_output = Some(trace_path.clone());
    cfg.discovery_dir = Some(discovery_dir.clone());
    let guard = DebugModeGuard::start(cfg).expect("start debug mode");

    let count = Signal::new(0u32);
    let mut app = DesktopApp::new(DebugCounterApp { count }, Size::new(320.0, 200.0), 1.0);
    let mut gpu = GpuRenderer::new_headless().expect("headless gpu");

    // Frame 1: initial render
    let _f1 = ironside_debug::begin_frame();
    let scene0 = app.take_scene_if_needed().expect("initial scene");
    let _ = gpu
        .render_to_rgba(&scene0, Size::new(320.0, 200.0), 1.0)
        .expect("gpu frame 0");

    // Frame 2: click button -> HitTest + SignalWrite + WidgetRebuild + LayoutPass + Scene + GPU
    let f2 = ironside_debug::begin_frame();
    let _ = app.handle_physical_click(40.0, 35.0, PointerButton::Left);
    assert_eq!(count.get(), 1);

    let scene1 = app.take_scene_if_needed().expect("updated scene");
    let frame1_rgba = gpu
        .render_to_rgba(&scene1, Size::new(320.0, 200.0), 1.0)
        .expect("gpu frame 1");
    let _ = flush_frame();

    // On-demand diagnostics: with F12 overlay off and no attached inspector, normal frames must
    // skip cloning/publishing the full UI snapshot and running synchronous TreeDoctor.
    assert!(
        latest_ui_snapshot().is_none(),
        "snapshot must not be published when F12 overlay is off and no inspector is attached"
    );

    // 1. Verify multi-layer structured events, counters, and spans captured.
    let records = guard.snapshot_records();
    let has = |layer: DebugLayer, kind: DebugEventKind| {
        records
            .iter()
            .any(|r| r.layer == layer.as_str() && r.kind == kind.as_str())
    };
    assert!(has(DebugLayer::Reactivity, DebugEventKind::SignalWrite));
    assert!(has(DebugLayer::Engine, DebugEventKind::WidgetRebuild));
    assert!(has(DebugLayer::Layout, DebugEventKind::LayoutPass));
    assert!(has(DebugLayer::Layout, DebugEventKind::HitTest));
    assert!(has(DebugLayer::Scene, DebugEventKind::FrameTiming));
    assert!(has(DebugLayer::Render, DebugEventKind::FrameTiming));
    assert!(
        records
            .iter()
            .any(|r| r.kind == DebugEventKind::Counter.as_str())
    );

    // 2. Verify FrameAnalyzer & CausalExplainer explain Frame 2 causally.
    let reports = FrameAnalyzer::analyze(&records);
    assert!(reports.iter().any(|r| r.frame_id == f2));
    let chain = explain_frame(&records, f2);
    assert!(!chain.steps.is_empty());
    assert!(chain.summary.contains(&format!("Frame #{f2}")));

    // 3. Verify TreeDoctor detects intentional UI bugs headlessly.
    let findings = app.diagnose_ui();
    assert!(
        findings.iter().any(|f| f.code == "ZERO_SIZE_VISIBLE"),
        "TreeDoctor must flag zero-size container: {findings:?}"
    );
    assert!(
        findings
            .iter()
            .any(|f| f.code == "INTERACTIVE_NOT_FOCUSABLE"),
        "TreeDoctor must flag non-focusable interactive button: {findings:?}"
    );
    assert!(
        findings.iter().any(|f| f.code == "MISSING_A11Y_LABEL"),
        "TreeDoctor must flag unlabeled interactive button: {findings:?}"
    );

    // 4. Verify live read-only MCP 2026-07-28 Inspector over persistent local Unix socket.
    #[cfg(unix)]
    {
        use ironside_devtools::{LocalAttachSession, has_active_inspector};

        let mut session =
            LocalAttachSession::connect(guard.endpoint()).expect("connect persistent inspector");

        let discover_req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "server/discover",
            "params": {
                "_meta": { "io.modelcontextprotocol/protocolVersion": "2026-07-28" }
            }
        })
        .to_string();
        let discover_resp = session.send_raw(&discover_req).unwrap();
        assert_eq!(discover_resp["result"]["resultType"], "complete");
        assert!(
            discover_resp["result"]["supportedVersions"]
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v == "2026-07-28")
        );
        assert!(has_active_inspector());

        // Now that an inspector is actively attached, the next frame publishes the snapshot on demand.
        app.request_redraw();
        let _ = app.take_scene_if_needed().expect("attached scene");
        assert!(latest_ui_snapshot().is_some());
        publish_captured_frame(frame1_rgba.width, frame1_rgba.height, &frame1_rgba.pixels);

        let bad_ver_req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 99,
            "method": "resources/list",
            "params": {
                "_meta": { "io.modelcontextprotocol/protocolVersion": "1999-01-01" }
            }
        })
        .to_string();
        let bad_ver_resp = session.send_raw(&bad_ver_req).unwrap();
        assert_eq!(bad_ver_resp["error"]["code"], -32022);

        let doctor_req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "resources/read",
            "params": { "uri": "ironside://debug/doctor" }
        })
        .to_string();
        let doctor_resp = session.send_raw(&doctor_req).unwrap();
        let doctor_text = doctor_resp["result"]["contents"][0]["text"]
            .as_str()
            .unwrap();
        assert!(doctor_text.contains("INTERACTIVE_NOT_FOCUSABLE"));

        // Capture frame pixels via read-only MCP tool without mutating business state.
        let cap_req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/call",
            "params": { "name": "debug.capture_frame", "arguments": {} }
        })
        .to_string();
        let cap_resp = session.send_raw(&cap_req).unwrap();
        assert_eq!(cap_resp["result"]["structuredContent"]["available"], true);
        assert_eq!(cap_resp["result"]["structuredContent"]["width"], 320);
        assert_eq!(cap_resp["result"]["structuredContent"]["height"], 200);
        assert_eq!(
            cap_resp["result"]["structuredContent"]["byte_len"],
            frame1_rgba.pixels.len()
        );
        assert_eq!(count.get(), 1);

        // Highlight increment button remotely via MCP tool without mutating business state.
        let snap = capture_ui_snapshot(app.runtime(), app.layout(), app.logical_size());
        let btn_node = snap
            .nodes
            .iter()
            .find(|n| n.semantic_key.as_deref() == Some("demo/increment"))
            .expect("increment button in snapshot");
        assert!(!TreeDoctor::diagnose(&snap).is_empty());

        let hi_req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "debug.highlight_widget",
                "arguments": { "widget_id": btn_node.id }
            }
        })
        .to_string();
        let _ = session.send_raw(&hi_req).unwrap();
        app.request_redraw();
        let hi_scene = app.take_scene_if_needed().expect("highlighted scene");
        assert!(
            hi_scene.draw_calls.iter().any(|dc| matches!(
                dc,
                DrawCall::Rectangle { color, .. } if *color == Color::rgba(232, 121, 249, 44)
            )),
            "remote MCP highlight_widget must render magenta highlight box"
        );
    }

    // 5. Verify Perfetto Chrome Trace JSON contains M (metadata), X (spans), C (counters), s/f (flows).
    let perfetto = export_chrome_trace_json(&records);
    let parsed: serde_json::Value = serde_json::from_str(&perfetto).expect("valid perfetto json");
    let events = parsed["traceEvents"].as_array().unwrap();
    for phase in ["M", "X", "C", "s", "f"] {
        assert!(
            events.iter().any(|e| e["ph"].as_str() == Some(phase)),
            "Perfetto export missing phase `{phase}`"
        );
    }

    // 6. Verify headless Mobile C-FFI `ironside_app_debug_snapshot_json`.
    #[cfg(feature = "mobile-bridge")]
    #[allow(unsafe_code)]
    unsafe {
        use ironside_ui::mobile_bridge::{
            ironside_app_attach_headless, ironside_app_create_todo_kernel,
            ironside_app_debug_snapshot_json, ironside_app_destroy, ironside_string_free,
        };
        let handle = ironside_app_create_todo_kernel();
        assert_eq!(ironside_app_attach_headless(handle, 390, 844, 3.0), 0);
        let ptr = ironside_app_debug_snapshot_json(handle);
        assert!(!ptr.is_null());
        let json = std::ffi::CStr::from_ptr(ptr).to_str().unwrap();
        assert!(json.contains("doctor_findings"));
        ironside_string_free(ptr);
        ironside_app_destroy(handle);
    }

    drop(guard);
    set_highlighted_widget(None);
    clear_ui_snapshot();
    clear_captured_frame();
    ironside_debug::clear_sinks();
    let _ = std::fs::remove_dir_all(&tmp);
}
