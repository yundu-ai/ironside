//! End-to-end integration tests verifying Criterion 2 real host/engine wiring:
//! 1. Mobile `AppController` routing touch/drag/scroll through `GestureArena`,
//!    `resolve_nested_scroll_delta`, and nonlinear `AxisScrollPhysics`.
//! 2. `MotionDirtyState` compositor-only animations skipping redundant Taffy relayout.
//! 3. `DesktopApp` default-mounted `DesktopOsCapabilityHost`.
//! 4. `DesktopApp::sync_native_controls` driving `NativeIslandManager::sync_controls` + occlusion
//!    and dispatching inbound `NativeControlEvent` back into `Runtime`.
//! 5. Decoupled `RenderThreadHost` frame submission, resize barrier, and readback through
//!    `AppController`.
//! 6. Live Preview UI-side `PreviewIpcBridge` (`--features debug`) streaming non-empty
//!    `RenderScene` frames and routing remote pointer inputs end-to-end across
//!    `PreviewIpcHost` + `PreviewServer` + `PreviewClient`.

use std::time::Duration;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Insets, Size, Transform};
use ironside_core::native_control::NativeControlEvent;
use ironside_core::semantic::SemanticKey;
use ironside_core::style::{Color, Overflow, TransitionEasing};
use ironside_core::text::TextEditor;
use ironside_engine::runtime::ArenaRecognizerKind;
use ironside_platform::{MockNativeViewHost, NativeIslandManager};
use ironside_reactivity::Signal;
use ironside_ui::app_controller::RenderBackendKind;
use ironside_ui::{AppController, DesktopApp, TouchPhase};
use ironside_widget::{StyledNode, Switch, TextInput, col, text};

struct NestedScrollApp;

impl Component for NestedScrollApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let inner_items: Vec<WidgetNode> = (0..6)
            .map(|i| text(format!("inner-{i}")).h(40.0).shrink(0.0).w_full())
            .collect();
        let inner_scroll = col(inner_items)
            .w_full()
            .h(120.0)
            .shrink(0.0)
            .overflow_y(Overflow::Auto)
            .semantic_key(SemanticKey::new("nested/inner").unwrap());

        let outer_filler: Vec<WidgetNode> = (0..11)
            .map(|i| text(format!("outer-{i}")).h(40.0).shrink(0.0).w_full())
            .collect();
        let mut outer_children = vec![inner_scroll];
        outer_children.extend(outer_filler);

        col(outer_children)
            .w_full()
            .h(260.0)
            .overflow_y(Overflow::Auto)
            .semantic_key(SemanticKey::new("nested/outer").unwrap())
    }
}

fn find_widget_by_key(app: &DesktopApp, key: &str) -> ironside_core::types::WidgetId {
    let tree = app.runtime().widget_tree().expect("mounted tree");
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let Some(w) = tree.get(id) else {
            continue;
        };
        if w.semantics().is_some_and(|s| s.key.as_str() == key)
            || w.semantic_key().is_some_and(|k| k.as_str() == key)
        {
            return id;
        }
        stack.extend_from_slice(w.children());
    }
    panic!("semantic key `{key}` not found");
}

#[test]
fn mobile_touch_routes_through_gesture_arena_nested_scroll_and_nonlinear_axis_physics() {
    let mut ctrl = AppController::new();
    ctrl.start(NestedScrollApp);
    ctrl.attach_headless_surface(320, 260, 1.0)
        .expect("attach headless surface");

    // 1. Vertical drag inside inner scrollable container: GestureArena awards VerticalDrag
    //    and nested scroll consumes inner first, then spills remainder into outer container.
    let _ = ctrl.on_touch_at(TouchPhase::Down, 80.0, 100.0, Duration::from_millis(0));
    let _ = ctrl.on_touch_at(TouchPhase::Move, 80.0, 20.0, Duration::from_millis(16));
    let _ = ctrl.on_touch_at(TouchPhase::Move, 80.0, -140.0, Duration::from_millis(32));

    let winner = ctrl
        .last_gesture_winner()
        .expect("GestureArena must resolve a winning recognizer");
    assert_eq!(winner.1, ArenaRecognizerKind::VerticalDrag);

    let app = ctrl.app().expect("mounted app");
    let inner_id = find_widget_by_key(app, "nested/inner");
    let outer_id = find_widget_by_key(app, "nested/outer");
    let inner_y = app.runtime().scroll_offset(inner_id).y;
    let outer_y = app.runtime().scroll_offset(outer_id).y;
    assert!(
        inner_y > 0.0,
        "inner scrollable container must consume initial scroll delta, got {inner_y}"
    );
    assert!(
        outer_y > 0.0,
        "overflow scroll delta past inner boundary must cascade to outer container, got {outer_y}"
    );

    let _ = ctrl.on_touch_at(TouchPhase::Up, 80.0, -140.0, Duration::from_millis(48));

    // 2. Pulling past the top boundary (offset == 0) engages nonlinear AxisScrollPhysics
    //    rubber-band resistance (second equal pull increases displacement less than the first).
    let mut top_ctrl = AppController::new();
    top_ctrl.start(NestedScrollApp);
    top_ctrl
        .attach_headless_surface(320, 260, 1.0)
        .expect("attach headless surface");
    let _ = top_ctrl.on_touch_at(TouchPhase::Down, 80.0, 40.0, Duration::from_millis(0));
    let _ = top_ctrl.on_touch_at(TouchPhase::Move, 80.0, 100.0, Duration::from_millis(16));
    let first_overscroll = top_ctrl.overscroll_offset().1;
    let _ = top_ctrl.on_touch_at(TouchPhase::Move, 80.0, 160.0, Duration::from_millis(32));
    let second_overscroll = top_ctrl.overscroll_offset().1;
    let first_gain = first_overscroll;
    let second_gain = second_overscroll - first_overscroll;
    assert!(
        first_overscroll > 0.0 && second_overscroll > first_overscroll,
        "expected positive overscroll progression: first={first_overscroll}, second={second_overscroll}"
    );
    assert!(
        second_gain < first_gain,
        "rubber-band physics must be nonlinearly diminishing: first_gain={first_gain}, second_gain={second_gain}"
    );

    // Release triggers spring return back toward 0.
    let _ = top_ctrl.on_touch_at(TouchPhase::Up, 80.0, 160.0, Duration::from_millis(48));
    for step in 1..=40 {
        let _ = top_ctrl.advance_time(Duration::from_millis(48 + step * 16));
    }
    assert!(
        top_ctrl.overscroll_offset().1.abs() < 1.0,
        "overscroll spring should settle near 0, got {:?}",
        top_ctrl.overscroll_offset()
    );
}

struct CompositorTransitionApp {
    active: Signal<bool>,
}

impl Component for CompositorTransitionApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let active = self.active.get();
        col([text("Animated")])
            .bg(if active {
                Color::rgb(59, 130, 246)
            } else {
                Color::rgb(30, 41, 59)
            })
            .opacity(if active { 1.0 } else { 0.3 })
            .transform(if active {
                Transform::translate(40.0, 0.0)
            } else {
                Transform::identity()
            })
            .size(120.0, 48.0)
            .transition(200, TransitionEasing::Linear)
    }
}

#[test]
fn compositor_only_motion_updates_skip_redundant_taffy_layout_recomputation() {
    let active = Signal::new(false);
    let mut app = DesktopApp::new(
        CompositorTransitionApp { active },
        Size::new(320.0, 200.0),
        1.0,
    );
    let _ = app.take_scene_if_needed();

    // Trigger declarative opacity + transform + background transition.
    active.set(true);
    assert!(app.flush_external_updates());
    let layout_count_after_trigger = app.layout_compute_count();
    let _ = app.take_scene_if_needed();

    // Advance time through multiple compositor-only animation frames.
    let mut changed_frames = 0usize;
    for ms in [40u64, 80, 120, 160] {
        if app.advance_time(Duration::from_millis(ms)) {
            changed_frames += 1;
            let scene = app
                .take_scene_if_needed()
                .expect("dirty compositor frame must emit scene");
            assert!(!scene.draw_calls.is_empty());
        }
    }

    assert!(
        changed_frames >= 2,
        "expected multiple animated compositor frames, got {changed_frames}"
    );
    assert!(
        app.compositor_only_redraw_count() >= 2,
        "expected compositor-only redraws to be recorded, got {}",
        app.compositor_only_redraw_count()
    );
    assert_eq!(
        app.layout_compute_count(),
        layout_count_after_trigger,
        "compositor-only motion frames must NOT trigger redundant Taffy layout recomputation"
    );
}

struct SimpleLabelApp(&'static str);

impl Component for SimpleLabelApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        col([text(self.0).bold().text_size(20.0)])
            .p_insets(Insets::all(16.0))
            .bg(Color::rgb(20, 30, 50))
    }
}

#[test]
fn desktop_app_mounts_default_os_capability_host_and_queries_device_state() {
    let app = DesktopApp::new(
        SimpleLabelApp("OS Host Probe"),
        Size::new(240.0, 120.0),
        1.0,
    );
    let state = app
        .device_state()
        .expect("DesktopOsCapabilityHost should report device state snapshot");
    let gateway = app
        .os_capability_gateway_default_deny()
        .expect("default-deny OS capability gateway should mount");
    assert_eq!(gateway.kernel().revision().value(), 0);
    let _ = (state.thermal_state, state.network, state.power_source);
}

struct NativeControlsFormApp {
    editor: Signal<TextEditor>,
    enabled: Signal<bool>,
}

impl Component for NativeControlsFormApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        col([
            WidgetNode::component(TextInput::new(self.editor).placeholder("Name").native()),
            WidgetNode::component(Switch::new("Alerts", self.enabled).native()),
        ])
        .p(12.0)
        .gap(10.0)
    }
}

#[test]
fn desktop_app_syncs_native_controls_and_dispatches_inbound_control_events() {
    let editor = Signal::new(TextEditor::with_text("Ada"));
    let enabled = Signal::new(false);
    let mut app = DesktopApp::new(
        NativeControlsFormApp { editor, enabled },
        Size::new(360.0, 220.0),
        1.0,
    );

    let mut manager = NativeIslandManager::new(MockNativeViewHost::default());
    let initial_events = app.sync_native_controls(&mut manager);
    assert!(initial_events.is_empty());
    assert_eq!(
        manager.live_control_count(),
        2,
        "expected both .native() TextInput and Switch to synchronize"
    );

    let snapshots = app.collect_native_controls();
    let switch_snap = snapshots
        .iter()
        .find(|s| s.descriptor.kind.discriminant_name() == "switch")
        .expect("native switch snapshot");
    let switch_id = ironside_core::types::WidgetId::new(switch_snap.id);

    manager
        .host_mut()
        .push_control_event(NativeControlEvent::SwitchToggled {
            widget_id: switch_id,
            checked: true,
            revision: switch_snap.descriptor.sync_revision + 1,
        });
    let dispatched = app.sync_native_controls(&mut manager);
    assert_eq!(dispatched.len(), 1);
    assert!(
        enabled.get(),
        "inbound NativeControlEvent::SwitchToggled must update Switch reactive Signal"
    );
}

#[test]
fn app_controller_decoupled_render_thread_submits_resizes_and_reads_back_pixels() {
    let mut ctrl = AppController::new();
    ctrl.start(SimpleLabelApp("Threaded GPU Frame"));
    ctrl.attach_headless_threaded(240, 160, 1.0)
        .expect("attach decoupled RenderThreadHost");
    assert_eq!(ctrl.backend_kind(), RenderBackendKind::ThreadedHeadlessGpu);

    // 1. Async mailbox submission + flush barrier.
    assert!(ctrl.submit_frame_threaded().expect("submit frame"));
    let stats_after_submit = ctrl
        .flush_render_thread()
        .expect("flush barrier")
        .expect("threaded stats");
    assert!(stats_after_submit.rendered_frames >= 1);

    // 2. Resize barrier + synchronous readback verification.
    ctrl.resize(300, 180, 1.0);
    let frame = ctrl
        .render_frame()
        .expect("readback frame via RenderThreadHost")
        .expect("headless readback frame");
    assert_eq!((frame.width, frame.height), (300, 180));
    assert!(
        frame.pixels.iter().any(|&b| b != 0),
        "threaded GPU readback frame must contain non-zero rendered pixels"
    );

    let final_stats = ctrl
        .shutdown_render_thread()
        .expect("shutdown_render_thread returns final stats");
    assert!(final_stats.rendered_frames >= 2);
}

#[cfg(feature = "debug")]
#[test]
fn live_preview_ui_ipc_bridge_streams_non_empty_scene_and_routes_remote_click() {
    use ironside_core::geometry::Point;
    use ironside_core::scene::DrawCall;
    use ironside_devtools::preview::{
        AppToRelayMsg, PreviewClient, PreviewClientCapabilities, PreviewClientConfig,
        PreviewErrorCode, PreviewHostMsg, PreviewInputEvent, PreviewIpcHost, PreviewPointerKind,
        PreviewServer, PreviewServerConfig, RelayToAppMsg, ViewportMetrics,
    };
    use ironside_ui::PreviewIpcBridge;
    use ironside_widget::{Button, ThemeMode, set_theme_mode, theme_signal};

    struct CounterPreviewApp(Signal<u32>);
    impl Component for CounterPreviewApp {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            let count = self.0;
            col([
                text(format!("preview-count={}", count.get()))
                    .text_size(18.0)
                    .bold(),
                WidgetNode::component(
                    Button::new("Increment").on_click(move || count.update(|n| *n += 1)),
                ),
            ])
            .p(16.0)
            .gap(12.0)
            .w_full()
        }
    }

    set_theme_mode(ThemeMode::Light);
    let initial_theme = theme_signal().get_untracked();
    let mut ipc_host = PreviewIpcHost::start().expect("start PreviewIpcHost");
    let token = "ui-ipc-bridge-e2e-token-1234567890ab".to_string();
    let mut server = PreviewServer::start(PreviewServerConfig {
        bind_addr: "127.0.0.1:0".into(),
        advertise_host: "127.0.0.1".into(),
        token: Some(token.clone()),
        usb_only: true,
        ..PreviewServerConfig::default()
    })
    .expect("start PreviewServer");

    let count = Signal::new(0u32);
    let mut app = DesktopApp::new(CounterPreviewApp(count), Size::new(1280.0, 800.0), 1.0);
    let mut bridge =
        PreviewIpcBridge::connect(&ipc_host.local_addr().to_string(), ipc_host.secret())
            .expect("connect PreviewIpcBridge");

    let addr = server.local_addr().to_string();
    let cfg = |viewport| PreviewClientConfig {
        addr: addr.clone(),
        token: token.clone(),
        viewport,
        asset_cache_capacity: 16,
    };

    // Fail-Loud negative check: client lacking remote renderer capability is rejected immediately.
    let rejected = PreviewClient::connect_with_capabilities(
        cfg(ViewportMetrics::default()),
        PreviewClientCapabilities::unsupported(),
    )
    .err()
    .expect("uncapable client must be rejected");
    assert_eq!(
        rejected.code(),
        Some(PreviewErrorCode::RendererCapabilityMissing)
    );
    assert_eq!(server.connected_client_count(), 0);

    let mut mobile_client = PreviewClient::connect(cfg(ViewportMetrics {
        logical_width: 393.0,
        logical_height: 852.0,
        scale_factor: 3.0,
        safe_area: [59.0, 0.0, 34.0, 0.0],
        platform: "ios".into(),
        dark_mode: true,
        font_scale: 1.25,
        reduce_motion: false,
    }))
    .expect("connect mobile PreviewClient");

    let pump_relay = |srv: &PreviewServer, ipc: &PreviewIpcHost| -> usize {
        for ev in srv.drain_events() {
            ipc.send_to_app(&RelayToAppMsg::from_client_event(ev))
                .expect("relay client event to app");
        }
        let mut forwarded = 0;
        for msg in ipc.drain_inbound() {
            if let AppToRelayMsg::SessionFrame {
                session_id: s,
                kernel_revision: r,
                scene,
                native_controls: nc,
            } = msg
            {
                srv.send_frame_to_session(s, r, &scene, &nc)
                    .expect("relay session frame to mobile");
                forwarded += 1;
            }
        }
        forwarded
    };
    let has_text = |scene: &ironside_core::scene::RenderScene, want: &str| {
        scene
            .draw_calls
            .iter()
            .any(|dc| matches!(dc, DrawCall::Text { text, .. } if text == want))
    };

    for _ in 0..80 {
        let mut forwarded = pump_relay(&server, &ipc_host);
        let _ = bridge.pump(&mut app, 1).expect("pump bridge");
        forwarded += pump_relay(&server, &ipc_host);
        if forwarded > 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    let first_scene = match mobile_client.recv_next().expect("recv first live frame") {
        PreviewHostMsg::Frame { scene, .. } => scene,
        other => panic!("expected initial Frame, got {other:?}"),
    };
    assert!(has_text(&first_scene, "preview-count=0"));

    let btn_pos = first_scene
        .draw_calls
        .iter()
        .find_map(|dc| match dc {
            DrawCall::Text { position, text, .. } if text == "Increment" => Some(*position),
            _ => None,
        })
        .expect("Increment button text position in streamed scene");
    let tap = Point::new(btn_pos.x + 12.0, btn_pos.y + 8.0);
    let ptr = |kind| PreviewInputEvent::Pointer {
        pointer_id: 1,
        kind,
        position: tap,
    };
    // Queue a revision-only frame with the old count before the click reaches the app.
    bridge.pump(&mut app, 2).expect("pump revision change");
    mobile_client
        .send_inputs(&[ptr(PreviewPointerKind::Down), ptr(PreviewPointerKind::Up)])
        .unwrap();

    // Keep relaying until the client sees the update, even if the signal changed earlier.
    let mut updated_ok = false;
    for _ in 0..80 {
        pump_relay(&server, &ipc_host);
        bridge.pump(&mut app, 2).expect("pump after remote click");
        pump_relay(&server, &ipc_host);
        let frame = mobile_client.drain_latest_frame().expect("live frame");
        if frame.is_some_and(|frame| has_text(&frame.scene, "preview-count=1")) {
            updated_ok = true;
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(count.get(), 1, "remote click must increment live UI Signal");
    assert!(updated_ok, "mobile must receive updated `preview-count=1`");

    // Local 1280x800 Light DesktopApp must NEVER be overwritten by remote 393x852 Dark mobile!
    assert_eq!(app.logical_size(), Size::new(1280.0, 800.0));
    assert_eq!(app.scale_factor(), 1.0);
    assert_eq!(app.safe_area_insets(), Insets::all(0.0));
    assert_eq!(theme_signal().get_untracked(), initial_theme);
    server.stop();
    ipc_host.stop();
}
