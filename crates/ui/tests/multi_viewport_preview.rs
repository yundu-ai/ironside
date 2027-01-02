//! Integration tests for Ticket 02: Multi-viewport headless `AppController` runner sharing
//! one `AgentKernel` and runtime `TargetPlatform` layout context (ADR-0042).

use ironside_core::agent::{ActionRequest, Actor};
use ironside_core::scene::DrawCall;
use ironside_core::viewport::{TargetPlatform, with_target_platform};
use ironside_engine::bitmap::DecodedBitmap;
use ironside_kernel::{AgentKernel, KernelHandle};
use ironside_ui::flagship::DaypulseApp;
use ironside_ui::todo_app::TodoKernelApp;
use ironside_ui::{
    AppController, MultiViewportPreviewRunner, RemoteViewportSpec, SemanticRenderMetrics,
};
use serde_json::json;

#[test]
fn multi_viewport_runner_shares_single_kernel_across_dark_iphone_and_light_ipad() {
    let kernel = AgentKernel::mount(TodoKernelApp::with_sample_items()).expect("mount todo kernel");
    let handle = KernelHandle::spawn(kernel);

    let mut runner = MultiViewportPreviewRunner::with_shared_kernel(
        handle.clone(),
        SemanticRenderMetrics::mobile(),
    );

    // Register a static bitmap and verify incremental upload delta plan.
    let img_id = runner
        .register_bitmap(DecodedBitmap::from_rgba(2, 2, vec![255u8; 16]).expect("valid 2x2 rgba"));
    let uploads_first = runner.take_pending_bitmap_uploads();
    assert_eq!(uploads_first.len(), 1);
    assert_eq!(uploads_first[0].id, img_id);
    assert!(
        runner.take_pending_bitmap_uploads().is_empty(),
        "second incremental sync without changes must be empty"
    );

    // Session 1: iPhone in Dark Mode with large Dynamic Type (1.5x) and notch safe area.
    let iphone_vp = RemoteViewportSpec {
        logical_width: 393.0,
        logical_height: 852.0,
        scale_factor: 3.0,
        safe_area: [59.0, 0.0, 34.0, 0.0],
        target_platform: TargetPlatform::Ios,
        dark_mode: true,
        font_scale: 1.5,
        reduce_motion: true,
    };
    let f_iphone = runner
        .attach_session(1, iphone_vp)
        .expect("attach iphone session");

    // Session 2: iPad in Light Mode with 1.0x font scale and zero notch safe area.
    let ipad_vp = RemoteViewportSpec {
        logical_width: 820.0,
        logical_height: 1180.0,
        scale_factor: 2.0,
        safe_area: [24.0, 0.0, 20.0, 0.0],
        target_platform: TargetPlatform::Ios,
        dark_mode: false,
        font_scale: 1.0,
        reduce_motion: false,
    };
    let f_ipad = runner
        .attach_session(2, ipad_vp)
        .expect("attach ipad session");

    assert!(!f_iphone.scene.draw_calls.is_empty());
    assert!(!f_ipad.scene.draw_calls.is_empty());
    assert_eq!(f_iphone.kernel_revision, f_ipad.kernel_revision);

    // Verify font_scale=1.5 produces larger text draw calls on iPhone than iPad's 1.0x.
    let max_font = |calls: &[DrawCall]| -> f32 {
        calls
            .iter()
            .filter_map(|c| match c {
                DrawCall::Text { font_size, .. } => Some(*font_size),
                _ => None,
            })
            .fold(0.0_f32, f32::max)
    };
    assert!(
        max_font(&f_iphone.scene.draw_calls) > max_font(&f_ipad.scene.draw_calls),
        "iPhone 1.5x Dynamic Type must scale font size above iPad 1.0x"
    );

    // Dispatch an Action to the shared KernelHandle; both attached devices advance revision
    // and render updated scenes containing the newly added item.
    let _ = handle
        .dispatch(ActionRequest::new(
            Actor::human("preview-device-1"),
            "todo.add",
            json!({ "title": "Shared Kernel Sync Item" }),
        ))
        .wait()
        .expect("dispatch todo.add");

    let synced_frames = runner.render_dirty_sessions(true);
    assert_eq!(synced_frames.len(), 2);
    for frame in &synced_frames {
        assert!(frame.kernel_revision > f_iphone.kernel_revision);
        let has_item = frame.scene.draw_calls.iter().any(|c| match c {
            DrawCall::Text { text, .. } => text.contains("Shared Kernel Sync Item"),
            _ => false,
        });
        assert!(
            has_item,
            "session {} should reflect shared kernel revision update",
            frame.session_id
        );
    }
}

#[test]
fn daypulse_honors_runtime_target_platform_for_ios_native_tabbar_yield() {
    // Under macOS/Android runtime TargetPlatform, Daypulse renders its floating GPU bottom bar
    // (which includes the bottom tab labels / floating chrome). Under iOS runtime TargetPlatform,
    // Daypulse yields the bottom bar to the native UIKit TabBar, resulting in fewer draw calls.
    let mut ctrl_android = AppController::new();
    ctrl_android.start(DaypulseApp::new());
    ctrl_android
        .attach_remote_preview(393.0, 852.0, 3.0)
        .expect("attach android preview");
    ctrl_android.apply_remote_viewport(&RemoteViewportSpec {
        target_platform: TargetPlatform::Android,
        ..RemoteViewportSpec::default()
    });
    let scene_android = ctrl_android
        .render_remote_scene(true)
        .expect("android scene");

    let mut ctrl_ios = AppController::new();
    ctrl_ios.start(DaypulseApp::new());
    ctrl_ios
        .attach_remote_preview(393.0, 852.0, 3.0)
        .expect("attach ios preview");
    ctrl_ios.apply_remote_viewport(&RemoteViewportSpec {
        target_platform: TargetPlatform::Ios,
        ..RemoteViewportSpec::default()
    });
    let scene_ios = ctrl_ios.render_remote_scene(true).expect("ios scene");

    assert!(
        scene_android.draw_calls.len() > scene_ios.draw_calls.len(),
        "iOS runtime TargetPlatform should omit GPU floating bottom dock (android={} vs ios={})",
        scene_android.draw_calls.len(),
        scene_ios.draw_calls.len()
    );

    // Ensure thread-local TargetPlatform override restores cleanly.
    let before = ironside_core::viewport::current_target_platform();
    let inside = with_target_platform(TargetPlatform::HarmonyOS, || {
        ironside_core::viewport::current_target_platform()
    });
    assert_eq!(inside, TargetPlatform::HarmonyOS);
    assert_eq!(ironside_core::viewport::current_target_platform(), before);
}

#[test]
fn dev_reload_state_replays_action_log_and_falls_back_safely_on_schema_mismatch() {
    use ironside_ui::app_controller::{ActionReplayEntry, DevReloadState, ReplayOutcome};

    let tmp_dir = std::env::temp_dir().join(format!("ironside-reload-t04-{}", std::process::id()));
    let snap_path = tmp_dir.join("dev-reload.json");

    // 1. Persist Action Log tail + transient UI state atomically and restore on restart.
    let state = DevReloadState {
        schema_version: 1,
        kernel_revision: 2,
        active_route: "history".to_string(),
        scroll_offset_y: 148.5,
        draft_text: "in-progress draft".to_string(),
        action_log_tail: vec![ActionReplayEntry {
            action: "todo.add".to_string(),
            params: json!({ "title": "Persisted across rebuild" }),
            actor_id: Some("human-dev".to_string()),
        }],
    };
    state.save_atomic(&snap_path).expect("save reload state");

    let loaded = DevReloadState::load_or_default(&snap_path).expect("load reload state");
    assert_eq!(loaded.active_route, "history");
    assert_eq!(loaded.draft_text, "in-progress draft");
    assert!((loaded.scroll_offset_y - 148.5).abs() < 1e-3);

    let mut fresh_kernel =
        AgentKernel::mount(TodoKernelApp::with_sample_items()).expect("mount fresh kernel");
    let outcome = loaded.replay_into_kernel(&mut fresh_kernel);
    assert!(matches!(
        outcome,
        ReplayOutcome::Applied {
            replayed_count: 1,
            revision
        } if revision >= 1
    ));

    // 2. Schema-breaking action in snapshot safely falls back without panicking.
    let broken = DevReloadState {
        action_log_tail: vec![ActionReplayEntry {
            action: "todo.nonexistent_v2_action".to_string(),
            params: json!({ "renamed_field": 123 }),
            actor_id: None,
        }],
        ..DevReloadState::default()
    };
    let mut clean_kernel =
        AgentKernel::mount(TodoKernelApp::with_sample_items()).expect("mount clean kernel");
    let fallback = broken.replay_into_kernel(&mut clean_kernel);
    assert!(matches!(
        fallback,
        ReplayOutcome::SchemaMismatchFallback { ref failed_action, .. }
            if failed_action == "todo.nonexistent_v2_action"
    ));

    // 3. Cold reset clears persisted state cleanly.
    DevReloadState::clear(&snap_path).expect("clear reload state");
    assert!(!snap_path.exists());
    let _ = std::fs::remove_dir_all(&tmp_dir);
}

#[cfg(feature = "debug")]
#[test]
fn live_preview_bridge_isolates_two_mobile_viewports_and_preserves_desktop_window() {
    use std::time::Duration;

    use ironside_core::geometry::{Insets, Point, Size};
    use ironside_devtools::preview::{
        AppToRelayMsg, PreviewClient, PreviewClientCapabilities, PreviewClientConfig,
        PreviewErrorCode, PreviewInputEvent, PreviewIpcHost, PreviewPointerKind, PreviewServer,
        PreviewServerConfig, RelayToAppMsg, ViewportMetrics,
    };
    use ironside_ui::{DesktopApp, KernelSurface, PreviewIpcBridge, ViewOverrideRegistry};
    use ironside_widget::{ThemeMode, set_theme_mode, theme_signal};

    // 1. Mount shared AgentKernel + local 1280x800 Light DesktopApp.
    set_theme_mode(ThemeMode::Light);
    let initial_desktop_theme = theme_signal().get_untracked();
    let kernel = AgentKernel::mount(TodoKernelApp::with_sample_items()).expect("mount todo kernel");
    let handle = KernelHandle::spawn(kernel);
    let (desktop_surface, desktop_sync) = KernelSurface::attach(
        handle.clone(),
        Actor::human("desktop-dev"),
        SemanticRenderMetrics::desktop(),
        ViewOverrideRegistry::new(),
    );
    let mut desktop_app = DesktopApp::with_kernel_sync(
        desktop_surface,
        desktop_sync.clone(),
        Size::new(1280.0, 800.0),
        1.0,
    );
    let initial_rev = desktop_sync.revision().value();

    let mut ipc_host = PreviewIpcHost::start().expect("start ipc host");
    let token = "multi-vp-shared-kernel-token-123456".to_string();
    let mut server = PreviewServer::start(PreviewServerConfig {
        bind_addr: "127.0.0.1:0".into(),
        advertise_host: "127.0.0.1".into(),
        token: Some(token.clone()),
        usb_only: true,
        ..PreviewServerConfig::default()
    })
    .expect("start preview server");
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

    // 2. Negative Fail-Loud handshake checks: missing renderer + disabled Android/HarmonyOS.
    let no_renderer = PreviewClient::connect_with_capabilities(
        cfg(ViewportMetrics::default()),
        PreviewClientCapabilities::unsupported(),
    )
    .err()
    .expect("client without remote renderer must fail handshake");
    assert_eq!(
        no_renderer.code(),
        Some(PreviewErrorCode::RendererCapabilityMissing)
    );
    assert!(no_renderer.user_facing_message().contains("preview-client"));

    for platform in ["android", "harmonyos"] {
        let vp = ViewportMetrics {
            platform: platform.into(),
            ..ViewportMetrics::default()
        };
        let gated = PreviewClient::connect_with_capabilities(
            cfg(vp),
            PreviewClientCapabilities::remote_scene_enabled(),
        )
        .err()
        .expect("experimental platform must be rejected by default");
        assert_eq!(
            gated.code(),
            Some(PreviewErrorCode::ExperimentalPlatformDisabled)
        );
    }
    assert_eq!(server.connected_client_count(), 0);
    assert_eq!(server.rejected_handshake_count(), 3);

    // 3. Connect two heterogeneous valid iOS clients simultaneously:
    //    - iPhone: Light 390x844, safe area [59,0,34,0], 1.0x font scale
    //    - iPad:   Dark  820x1180, safe area [24,0,20,0], 1.35x font scale
    let make_vp = |w, h, scale, safe, dark, fs| ViewportMetrics {
        logical_width: w,
        logical_height: h,
        scale_factor: scale,
        safe_area: safe,
        platform: "ios".into(),
        dark_mode: dark,
        font_scale: fs,
        reduce_motion: dark,
    };
    let mut iphone = PreviewClient::connect(cfg(make_vp(
        390.0,
        844.0,
        3.0,
        [59.0, 0.0, 34.0, 0.0],
        false,
        1.0,
    )))
    .expect("connect light iphone");
    let mut ipad = PreviewClient::connect(cfg(make_vp(
        820.0,
        1180.0,
        2.0,
        [24.0, 0.0, 20.0, 0.0],
        true,
        1.35,
    )))
    .expect("connect dark ipad");

    let pump_relay = |srv: &PreviewServer, ipc: &PreviewIpcHost| {
        for ev in srv.drain_events() {
            let _ = ipc.send_to_app(&RelayToAppMsg::from_client_event(ev));
        }
        for msg in ipc.drain_inbound() {
            if let AppToRelayMsg::SessionFrame {
                session_id: s,
                kernel_revision: r,
                scene,
                native_controls: nc,
            } = msg
            {
                let _ = srv.send_frame_to_session(s, r, &scene, &nc);
            }
        }
    };
    let assert_desktop_intact = |app: &DesktopApp| {
        assert_eq!(app.logical_size(), Size::new(1280.0, 800.0));
        assert_eq!(app.scale_factor(), 1.0);
        assert_eq!(app.safe_area_insets(), Insets::all(0.0));
        assert_eq!(theme_signal().get_untracked(), initial_desktop_theme);
    };
    let root_rect_and_color = |scene: &ironside_core::scene::RenderScene| {
        scene
            .draw_calls
            .iter()
            .find_map(|dc| match dc {
                DrawCall::Rectangle { rect, color, .. } => Some((*rect, *color)),
                _ => None,
            })
            .expect("root background rectangle in scene")
    };

    let (mut iphone_f0, mut ipad_f0) = (None, None);
    for _ in 0..60 {
        pump_relay(&server, &ipc_host);
        bridge
            .pump(&mut desktop_app, desktop_sync.revision().value())
            .unwrap();
        pump_relay(&server, &ipc_host);
        iphone_f0 = iphone_f0.or_else(|| iphone.drain_latest_frame().unwrap());
        ipad_f0 = ipad_f0.or_else(|| ipad.drain_latest_frame().unwrap());
        if iphone_f0.is_some() && ipad_f0.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let (iphone_f0, ipad_f0) = (
        iphone_f0.expect("iphone frame"),
        ipad_f0.expect("ipad frame"),
    );
    let (iphone_rect, iphone_bg) = root_rect_and_color(&iphone_f0.scene);
    let (ipad_rect, ipad_bg) = root_rect_and_color(&ipad_f0.scene);
    assert_eq!(
        (
            (iphone_rect.width, iphone_rect.height),
            (ipad_rect.width, ipad_rect.height)
        ),
        ((390.0, 844.0), (820.0, 1180.0))
    );
    assert!(
        iphone_bg.r > 200 && ipad_bg.r < 60,
        "Light iPhone vs Dark iPad canvases"
    );
    assert_eq!(
        (iphone_f0.kernel_revision, ipad_f0.kernel_revision),
        (initial_rev, initial_rev)
    );
    assert_desktop_intact(&desktop_app);

    // 5. Tap "未完成 Active" filter button on iPhone -> dispatches shared KernelApp action!
    let active_pos = iphone_f0
        .scene
        .draw_calls
        .iter()
        .find_map(|dc| match dc {
            DrawCall::Text { position, text, .. } if text.contains("Active") => Some(*position),
            _ => None,
        })
        .expect("Active tab button in iPhone scene");
    let tap = Point::new(active_pos.x + 8.0, active_pos.y + 8.0);
    let ptr = |kind| PreviewInputEvent::Pointer {
        pointer_id: 1,
        kind,
        position: tap,
    };
    iphone
        .send_inputs(&[ptr(PreviewPointerKind::Down), ptr(PreviewPointerKind::Up)])
        .unwrap();

    let (mut iphone_f1, mut ipad_f1) = (None, None);
    for _ in 0..60 {
        pump_relay(&server, &ipc_host);
        bridge
            .pump(&mut desktop_app, desktop_sync.revision().value())
            .unwrap();
        pump_relay(&server, &ipc_host);
        let next_rev = |c: &mut PreviewClient| {
            c.drain_latest_frame()
                .unwrap()
                .filter(|f| f.kernel_revision > initial_rev)
        };
        iphone_f1 = iphone_f1.or_else(|| next_rev(&mut iphone));
        ipad_f1 = ipad_f1.or_else(|| next_rev(&mut ipad));
        if iphone_f1.is_some() && ipad_f1.is_some() && desktop_sync.revision().value() > initial_rev
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let (iphone_f1, ipad_f1) = (iphone_f1.expect("iphone rev1"), ipad_f1.expect("ipad rev1"));
    let desktop_rev1 = desktop_sync.revision().value();
    assert!(desktop_rev1 > initial_rev);
    assert_eq!(
        (iphone_f1.kernel_revision, ipad_f1.kernel_revision),
        (desktop_rev1, desktop_rev1)
    );
    let (r1, bg1) = root_rect_and_color(&iphone_f1.scene);
    let (r2, bg2) = root_rect_and_color(&ipad_f1.scene);
    assert_eq!(
        (r1.width, r1.height, r2.width, r2.height),
        (390.0, 844.0, 820.0, 1180.0)
    );
    assert!(bg1.r > 200 && bg2.r < 60);

    // 6. Remote rotation + Dark switch on iPhone never touches DesktopApp (1280x800 Light).
    let rot_vp = make_vp(844.0, 390.0, 3.0, [0.0, 59.0, 21.0, 59.0], true, 1.0);
    iphone.send_viewport(rot_vp).unwrap();
    let mut rotated = None;
    for _ in 0..40 {
        pump_relay(&server, &ipc_host);
        bridge
            .pump(&mut desktop_app, desktop_sync.revision().value())
            .unwrap();
        pump_relay(&server, &ipc_host);
        rotated = iphone.drain_latest_frame().unwrap();
        if rotated.is_some() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let (rot_rect, rot_bg) = root_rect_and_color(&rotated.expect("rotated iphone frame").scene);
    assert_eq!((rot_rect.width, rot_rect.height), (844.0, 390.0));
    assert!(rot_bg.r < 60, "rotated iPhone must switch to Dark canvas");

    assert_desktop_intact(&desktop_app);
    let (desk_rect, desk_bg) = root_rect_and_color(&desktop_app.build_scene().unwrap());
    assert_eq!(desk_rect.width, 1280.0);
    assert!(desk_bg.r > 200, "local desktop canvas must remain Light");
    server.stop();
    ipc_host.stop();
}
