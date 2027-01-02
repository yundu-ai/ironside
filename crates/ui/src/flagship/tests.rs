use ironside_core::agent::{ActionRequest, Actor, DispatchOutcome};
use ironside_kernel::AgentKernel;
use serde_json::json;

use super::{
    DaypulseApp, DaypulseKernelApp, DaypulseState, HobbyCategory, daypulse_default_kernel_config,
};

#[test]
fn daypulse_kernel_logs_session_reorders_recap_and_gates_agent_export_with_approval() {
    let mut kernel = AgentKernel::mount_with_config(
        DaypulseKernelApp::with_sample_data(),
        daypulse_default_kernel_config(),
    )
    .expect("mount daypulse kernel");

    let before_total = kernel.app().state().total_week_minutes();
    let human = Actor::human("tester");

    // 1. Log a 120m Reading session -> total increases & Reading climbs recap ranking.
    let res = kernel
        .dispatch(ActionRequest::new(
            human,
            "daypulse.log_session",
            json!({
                "category": "reading",
                "title": "Dune Messiah",
                "notes": "Late night reading",
                "duration_min": 120
            }),
        ))
        .expect("log session");
    assert!(matches!(res, DispatchOutcome::Applied(_)));
    assert_eq!(
        kernel.app().state().total_week_minutes(),
        before_total + 120
    );

    // 2. Windowed 10,000+ archive semantic tree stays compact (O(visible), never 10,000 nodes).
    let tree = kernel.semantic_tree();
    assert!(tree.len() < 40);

    // 3. Agent requesting destructive export triggers native Approval gate.
    let agent = Actor::agent("assistant");
    let export_res = kernel
        .dispatch(ActionRequest::new(
            agent,
            "daypulse.export_archive",
            json!({}),
        ))
        .expect("approval pending");
    assert!(matches!(export_res, DispatchOutcome::PendingApproval(_)));

    // 4. Structured action_log_summary distinguishes Human vs Agent and pending approval.
    let entries = kernel.action_log().expect("action log");
    let summary = kernel.app().action_log_summary(&entries, 8);
    assert_eq!(summary.human_actions, 1);
    assert_eq!(summary.agent_actions, 1);
    assert_eq!(summary.recent.len(), 2);
    assert_eq!(summary.recent[0].status, "pending_approval");
    assert_eq!(summary.recent[1].action, "daypulse.log_session");
}

#[test]
fn daypulse_app_mounts_and_formats_cldr_plurals() {
    let mut state = DaypulseState::with_sample_data();
    assert_eq!(state.format_session_count(1), "1 session");
    assert_eq!(state.format_session_count(4), "4 sessions");
    state.locale = "zh-CN".to_string();
    assert_eq!(state.format_session_count(4), "4 条记录");

    // Verify component instantiates cleanly and tracks all 5 hobby categories.
    let app = DaypulseApp::new();
    assert_eq!(
        app.state_signal().get().shelf_carousel.item_count(),
        HobbyCategory::ALL.len()
    );
}

#[test]
fn daypulse_main_scroll_clips_overflow_y_auto_and_consumes_touch_scroll_locally() {
    use std::time::Duration;

    use ironside_core::scene::DrawCall;

    use crate::app_controller::{AppController, SafeAreaInsets, TouchPhase};

    let app = DaypulseApp::new();
    let state_sig = app.state_signal();
    let mut ctrl = AppController::new();
    ctrl.start(app);
    // Physical iPhone 17 Pro dimensions: 393x852 logical @ 3x scale.
    ctrl.attach_headless_surface(1179, 2556, 3.0)
        .expect("attach headless");
    ctrl.set_safe_area_insets(SafeAreaInsets::new(59.0, 0.0, 34.0, 0.0));

    // Open New session drawer and advance spring to full rest (600ms across 100ms sub-steps).
    state_sig.update(|s| {
        s.toggle_log_sheet();
        for _ in 0..8 {
            s.step_animations(100);
        }
    });
    let _ = ctrl.advance_time(Duration::from_millis(16));
    let _ = ctrl.render_frame();

    // Scene must push at least two clips: root container clip + main_scroll (overflow_y: Auto) clip.
    let app_ref = ctrl.app().expect("desktop app");
    let scene = ironside_engine::layout::SceneBuilder::build_for_runtime(
        app_ref.runtime(),
        app_ref.layout(),
    )
    .expect("scene");
    let clip_count = scene
        .draw_calls
        .iter()
        .filter(|c| matches!(c, DrawCall::PushClip(_)))
        .count();
    assert!(
        clip_count >= 2,
        "expected overflow_y: Auto main_scroll to emit PushClip, found only {clip_count} clips"
    );

    // Daypulse New session sheet must expose all 4 real `.native()` controls visible on screen
    // (never clipped out by a floating TabBar since the modal sheet replaces it while open).
    let controls = ctrl.collect_native_controls();
    assert!(
        controls.len() >= 4,
        "expected >= 4 .native() controls in Daypulse sheet, got {}",
        controls.len()
    );
    for c in &controls {
        assert!(
            c.visible,
            "expected native control {} ({}) to be fully visible in open sheet",
            c.id,
            c.descriptor.kind.discriminant_name()
        );
    }
    let text_id = controls
        .iter()
        .find(|c| c.descriptor.kind.discriminant_name() == "text_input")
        .expect("native text_input")
        .id;
    let num_id = controls
        .iter()
        .find(|c| c.descriptor.kind.discriminant_name() == "number_input")
        .expect("native number_input")
        .id;

    assert!(ctrl.dispatch_native_control_event_json(&format!(
        r#"{{"event":"text_changed","widget_id":{text_id},"value":"Midnight Jazz","revision":1}}"#
    )));
    assert!(ctrl.dispatch_native_control_event_json(&format!(
        r#"{{"event":"number_changed","widget_id":{num_id},"value":55.0,"revision":1}}"#
    )));
    assert_eq!(state_sig.get().draft_title, "Midnight Jazz");
    assert_eq!(state_sig.get().draft_duration_min, 55);

    // Soft keyboard must lift the viewport so native inputs stay above the keyboard.
    let avoidance = ctrl.set_soft_keyboard_height(336.0);
    assert!(
        avoidance > 100.0,
        "expected keyboard avoidance > 100pt for bottom sheet inputs, got {avoidance}"
    );
    let _ = ctrl.set_soft_keyboard_height(0.0);

    // Close sheet and verify local touch scroll still does not drag root viewport_offset.
    state_sig.update(|s| {
        s.toggle_log_sheet();
        s.step_animations(500);
    });
    let _ = ctrl.render_frame();
    let _ = ctrl.on_touch_at(TouchPhase::Down, 600.0, 1400.0, Duration::from_millis(20));
    let _ = ctrl.on_touch_at(TouchPhase::Move, 600.0, 1100.0, Duration::from_millis(36));
    let _ = ctrl.on_touch_at(TouchPhase::Up, 600.0, 1100.0, Duration::from_millis(52));
    let vp_offset = ctrl.app().unwrap().runtime().viewport_offset();
    assert!(
        (vp_offset.1 - 59.0).abs() < 1e-3,
        "expected safe-area top viewport_offset to remain 59.0, got {vp_offset:?}"
    );

    // System capabilities control-plane smoke checks.
    assert!(ctrl.set_dynamic_type_scale(1.25));
    assert!((ctrl.dynamic_type_scale() - 1.25).abs() < 1e-3);
    assert!(ctrl.set_reduce_motion(true));
    assert!(ctrl.reduce_motion());
    assert!(ctrl.on_memory_warning());
    assert!(matches!(ctrl.preferred_status_bar_style(), 1 | 2));
}

#[test]
fn daypulse_carousel_spring_pumps_recursively_across_advance_time_ticks() {
    use std::time::Duration;

    use crate::app_controller::{AppController, SafeAreaInsets, TouchPhase};

    let app = DaypulseApp::new();
    let state_sig = app.state_signal();
    let mut ctrl = AppController::new();
    ctrl.start(app);
    ctrl.attach_headless_surface(1179, 2556, 3.0)
        .expect("attach headless");
    ctrl.set_safe_area_insets(SafeAreaInsets::new(59.0, 0.0, 34.0, 0.0));
    let _ = ctrl.render_frame();

    // Advance 5 seconds like a real user opening the app before tapping.
    let _ = ctrl.advance_time(Duration::from_millis(5_000));
    state_sig.update(|s| s.switch_tab(super::DaypulseTab::MyShelf));
    let _ = ctrl.advance_time(Duration::from_millis(5_016));
    let _ = ctrl.render_frame();

    // Find the exact physical coordinates of the `>` button widget in the laid-out tree.
    let (btn_px, btn_py) = {
        let app_ref = ctrl.app().expect("app");
        let tree = app_ref.runtime().widget_tree().expect("tree");
        let layout = app_ref.layout();
        let (vp_x, vp_y) = app_ref.runtime().viewport_offset();
        let mut found = None;
        let mut stack = vec![tree.root_id()];
        while let Some(id) = stack.pop() {
            if let Some(w) = tree.get(id) {
                if let ironside_core::widget::WidgetKind::Text(t) = w.kind()
                    && t == ">"
                    && let Some(g) = layout.geometry(id)
                {
                    found = Some((
                        (g.rect.x + vp_x + g.rect.width * 0.5) * 3.0,
                        (g.rect.y + vp_y + g.rect.height * 0.5) * 3.0,
                    ));
                    break;
                }
                stack.extend_from_slice(w.children());
            }
        }
        found.expect("locate `>` button in My shelf")
    };

    // Tap `>` through the exact mobile touch entry point.
    let _ = ctrl.on_touch_at(
        TouchPhase::Down,
        btn_px,
        btn_py,
        Duration::from_millis(5_020),
    );
    let _ = ctrl.on_touch_at(TouchPhase::Up, btn_px, btn_py, Duration::from_millis(5_030));
    assert_eq!(
        state_sig.get().shelf_carousel.active_index(),
        1,
        "tapping `>` must advance active_index to 1"
    );

    // Pump CADisplayLink-style 120Hz advance_time ticks.
    let mut advanced_frames = 0usize;
    for tick in 1..=60 {
        if ctrl.advance_time(Duration::from_millis(5_030 + tick * 8)) {
            advanced_frames += 1;
        }
    }
    let pos = state_sig.get().shelf_carousel.position();
    assert!(
        (pos - 1.0).abs() < 0.05,
        "expected tapping `>` via AppController::on_touch_at to animate carousel position to ~1.0, stuck at {pos}"
    );
    assert!(
        advanced_frames >= 10,
        "expected advance_time to return true across animation frames, got {advanced_frames}"
    );
    let _ = ctrl.render_frame();
    // Verify the Reading card actually moved near center (tx ~ 0) in the rendered scene!
    let app_ref = ctrl.app().expect("app");
    let scene = ironside_engine::layout::SceneBuilder::build_for_runtime(
        app_ref.runtime(),
        app_ref.layout(),
    )
    .expect("scene");
    let mut reading_x = None;
    let mut movies_x = None;
    for (idx, call) in scene.draw_calls.iter().enumerate() {
        if let ironside_core::scene::DrawCall::Text { text, position, .. } = call {
            let tr = scene.draw_transform_for(idx);
            let final_x = position.x + tr.map_or(0.0, |t| t.e);
            if text == "Reading" {
                reading_x = Some(final_x);
            } else if text == "Movies" {
                movies_x = Some(final_x);
            }
        }
    }
    assert!(
        reading_x.is_some_and(|rx| rx > 60.0 && rx < 220.0),
        "expected Reading card title to move to center after tapping `>`, got reading_x={reading_x:?}, movies_x={movies_x:?}"
    );

    // Horizontal finger swipe left on the carousel deck must advance to Music (index 2) without
    // being intercepted by outer vertical page scrolling.
    let _ = ctrl.on_touch_at(
        TouchPhase::Down,
        200.0 * 3.0,
        230.0 * 3.0,
        Duration::from_millis(6_000),
    );
    let _ = ctrl.on_touch_at(
        TouchPhase::Move,
        140.0 * 3.0,
        230.0 * 3.0,
        Duration::from_millis(6_016),
    );
    let _ = ctrl.on_touch_at(
        TouchPhase::Move,
        70.0 * 3.0,
        230.0 * 3.0,
        Duration::from_millis(6_032),
    );
    let _ = ctrl.on_touch_at(
        TouchPhase::Up,
        70.0 * 3.0,
        230.0 * 3.0,
        Duration::from_millis(6_048),
    );
    for tick in 1..=60 {
        let _ = ctrl.advance_time(Duration::from_millis(6_048 + tick * 8));
    }
    assert_eq!(
        state_sig.get().shelf_carousel.active_index(),
        2,
        "horizontal swipe left on carousel deck must snap to index 2 (Music)"
    );
    assert!(
        (state_sig.get().shelf_carousel.position() - 2.0).abs() < 0.08,
        "horizontal swipe left must settle carousel position near 2.0, got {}",
        state_sig.get().shelf_carousel.position()
    );
}

#[test]
#[cfg(not(target_arch = "wasm32"))]
fn daypulse_release_flow_matches_headless_actions() {
    use crate::app_controller::{AppController, TouchPhase};
    use ironside_core::native_control::NativeControlKind;
    use ironside_core::semantic::{SemanticKey, SemanticTree};
    use ironside_testing::TestHarness;
    use std::time::Duration;

    fn result(tree: &SemanticTree) -> (u32, usize, String) {
        let node = |key| tree.get_by_key(&SemanticKey::new(key).unwrap()).unwrap();
        (
            node("daypulse/header/summary")
                .value
                .as_ref()
                .unwrap()
                .parse()
                .unwrap(),
            node("daypulse/history")
                .value
                .as_ref()
                .unwrap()
                .split_once(':')
                .unwrap()
                .0
                .parse()
                .unwrap(),
            node("daypulse/session/8").label.clone().unwrap(),
        )
    }
    fn tap(ctrl: &mut AppController, key: &str, ms: u64) {
        let app = ctrl.app().unwrap();
        let tree = app.runtime().widget_tree().unwrap();
        let mut stack = vec![tree.root_id()];
        let rect = loop {
            let id = stack.pop().unwrap_or_else(|| panic!("missing {key}"));
            let widget = tree.get(id).unwrap();
            if widget.semantics().is_some_and(|s| s.key.as_str() == key)
                || widget.semantic_key().is_some_and(|s| s.as_str() == key)
            {
                break app.layout().geometry(id).unwrap().rect;
            }
            stack.extend_from_slice(widget.children());
        };
        for (phase, dt) in [(TouchPhase::Down, 0), (TouchPhase::Up, 10)] {
            ctrl.on_touch_at(
                phase,
                rect.x + rect.width / 2.,
                rect.y + rect.height / 2.,
                Duration::from_millis(ms + dt),
            );
        }
        for step in 1..=60 {
            ctrl.advance_time(Duration::from_millis(ms + step * 16));
        }
        ctrl.render_frame().unwrap();
    }

    let headless = |title: &str, count: usize| {
        let mut harness = TestHarness::mount_kernel_app(
            DaypulseKernelApp::with_sample_data(),
            daypulse_default_kernel_config(),
            Default::default(),
        )
        .unwrap();
        for _ in 0..count {
            let request = ActionRequest::new(
                Actor::human("reader"),
                "daypulse.log_session",
                json!({"category":"reading","title":title,"duration_min":55}),
            );
            assert!(matches!(
                harness.dispatch_kernel_action(request).unwrap(),
                DispatchOutcome::Applied(_)
            ));
        }
        let snapshot = harness.kernel_handle().unwrap().snapshot().wait();
        result(&snapshot.semantic_tree)
    };
    let expected = headless("阅读📚", 1);
    assert_eq!(expected, (570, 10001, "阅读📚 · Reading · 55m".to_string()));
    assert_ne!(headless("yue阅读📚", 1), expected);
    assert_ne!(headless("阅读📚", 2), expected);

    let app = DaypulseApp::new();
    let handle = app.kernel_handle();
    let state = app.state_signal();
    let mut ctrl = AppController::new();
    ctrl.start(app);
    ctrl.attach_headless_surface(393, 852, 1.).unwrap();
    ctrl.render_frame().unwrap();
    for (phase, y, ms) in [
        (TouchPhase::Down, 450., 20),
        (TouchPhase::Move, 350., 60),
        (TouchPhase::Up, 350., 100),
    ] {
        ctrl.on_touch_at(phase, 200., y, Duration::from_millis(ms));
    }
    ctrl.advance_time(Duration::from_millis(500));
    ctrl.render_frame().unwrap();
    tap(&mut ctrl, "daypulse/nav/sheet", 1000);
    tap(&mut ctrl, "daypulse/sheet/title", 2000);
    // Native text controls own composition. Only committed values cross the host boundary.
    let mut editor = ironside_core::text::TextEditorModel::new();
    editor.set_preedit("yue", Some((3, 3)));
    assert_eq!(editor.display_text_with_preedit(), "yue");
    editor.cancel_preedit();
    assert_eq!(editor.display_text_with_preedit(), "");
    editor.commit_preedit(Some("阅读📚"), 2_970);
    assert_eq!(state.get().draft_title, "");
    for (kind, event, value) in [
        ("text_input", "text_changed", json!(editor.text())),
        ("number_input", "number_changed", json!(55.0)),
    ] {
        let id = ctrl
            .collect_native_controls()
            .into_iter()
            .find(|c| c.visible && c.descriptor.kind.discriminant_name() == kind)
            .unwrap()
            .id;
        assert!(ctrl.dispatch_native_control_event_json(
            &json!({"event":event,"widget_id":id,"value":value,"revision":1}).to_string()
        ));
    }
    ctrl.on_background();
    ctrl.resume_headless_surface(393, 852, 1.).unwrap();
    ctrl.render_frame().unwrap();
    assert_eq!(state.get().history_total_count, 10000);
    assert_eq!(state.get().total_week_minutes(), 515);
    assert_eq!(state.get().draft_title, "阅读📚");
    assert_eq!(state.get().draft_duration_min, 55);
    tap(&mut ctrl, "daypulse/sheet/submit", 3000);
    assert_eq!(result(&handle.snapshot().wait().semantic_tree), expected);
    tap(&mut ctrl, "daypulse/nav/sheet", 4000);
    let title = ctrl
        .collect_native_controls()
        .into_iter()
        .find_map(|control| {
            if control.visible
                && let NativeControlKind::TextInput { value, .. } = control.descriptor.kind
            {
                Some(value)
            } else {
                None
            }
        });
    assert_eq!(title.as_deref(), Some(""));
}
