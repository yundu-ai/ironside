use ironside_core::agent::{ActionRequest, Actor};
use ironside_core::component::{Event, Modifiers, ScrollDelta, WheelEvent};
use ironside_engine::layout::{LayoutTree, SceneBuilder};
use ironside_engine::runtime::Runtime;
use ironside_ui::flagship::{
    DaypulseApp, DaypulseTab, HISTORY_SHORT_ROW_HEIGHT, HISTORY_TALL_ROW_HEIGHT,
    HISTORY_VIEWPORT_HEIGHT,
};
use serde_json::json;

use super::{
    click_semantic_key, find_all_with_key_prefix, find_by_semantic_key, scene_texts, sync_layout,
};

#[test]
fn history_tab_virtualizes_10k_variable_height_rows_with_wheel_scroll_and_live_search() {
    let app = DaypulseApp::new();
    let handle = app.kernel_handle();
    let shared = app.shared_state();

    let mut rt = Runtime::new();
    let mut layout = LayoutTree::new();
    rt.mount(app.clone());
    sync_layout(&mut rt, &mut layout);

    // Switch to History tab via real human click on the floating `10k` button.
    click_semantic_key(&mut rt, &mut layout, "daypulse/nav/history");
    assert_eq!(shared.read().unwrap().active_tab, DaypulseTab::History);
    assert!(shared.read().unwrap().history_total_count >= 10_000);

    // Verify O(visible) virtualization + real variable heights (84px and 58px).
    let initial_rows = find_all_with_key_prefix(rt.widget_tree().unwrap(), "daypulse/history/row/");
    assert!(
        !initial_rows.is_empty() && initial_rows.len() < 35,
        "expected constant O(visible) mounted rows (<35), got {}",
        initial_rows.len()
    );
    let heights: Vec<f32> = initial_rows
        .iter()
        .filter_map(|&id| layout.geometry(id).map(|g| g.rect.height))
        .collect();
    assert!(
        heights
            .iter()
            .any(|&h| (h - HISTORY_TALL_ROW_HEIGHT).abs() < 1.0),
        "expected 84px tall rows in virtualized window, got {heights:?}"
    );
    assert!(
        heights
            .iter()
            .any(|&h| (h - HISTORY_SHORT_ROW_HEIGHT).abs() < 1.0),
        "expected 58px short rows in virtualized window, got {heights:?}"
    );

    let initial_texts = scene_texts(&rt, &layout);
    assert!(
        initial_texts.iter().any(|t| t == "Piranesi"),
        "top of 10k archive should start with live sessions"
    );

    // Dispatch real Event::Wheel downward on the virtualized viewport.
    let viewport_id = find_by_semantic_key(rt.widget_tree().unwrap(), "daypulse/history/viewport")
        .expect("history viewport");
    let vp_rect = layout.geometry(viewport_id).expect("viewport geom").rect;
    let _ = rt.dispatch_event(Event::Wheel(WheelEvent {
        widget_id: viewport_id,
        delta: ScrollDelta::Pixels(0.0, 2_400.0),
        position: (
            vp_rect.x + vp_rect.width * 0.5,
            vp_rect.y + vp_rect.height * 0.5,
        ),
        modifiers: Modifiers::default(),
    }));
    sync_layout(&mut rt, &mut layout);

    let win_after_wheel = shared
        .read()
        .unwrap()
        .history_window_semantics(HISTORY_VIEWPORT_HEIGHT);
    assert!(
        win_after_wheel.visible_start >= 25,
        "wheel scroll should advance visible_start significantly, got {}",
        win_after_wheel.visible_start
    );

    let scrolled_rows =
        find_all_with_key_prefix(rt.widget_tree().unwrap(), "daypulse/history/row/");
    assert!(
        !scrolled_rows.is_empty() && scrolled_rows.len() < 35,
        "scrolled mounted row count must stay O(visible) (<35), got {}",
        scrolled_rows.len()
    );

    let top_spacer_id =
        find_by_semantic_key(rt.widget_tree().unwrap(), "daypulse/history/top_spacer")
            .expect("top spacer");
    let top_spacer_h = layout
        .geometry(top_spacer_id)
        .expect("top spacer geometry")
        .rect
        .height;
    assert!(
        top_spacer_h > 1_500.0,
        "expected non-zero variable-height top_spacer > 1500px after wheel scroll, got {top_spacer_h}"
    );

    let scrolled_texts = scene_texts(&rt, &layout);
    assert!(
        !scrolled_texts.iter().any(|t| t == "Piranesi"),
        "scrolled window should no longer mount top item Piranesi"
    );
    let expected_mid_prefix = format!("#{} ·", win_after_wheel.visible_start + 3);
    assert!(
        scrolled_texts
            .iter()
            .any(|t| t.starts_with(&expected_mid_prefix)),
        "expected rendered archive row starting with `{expected_mid_prefix}`, got {scrolled_texts:?}"
    );

    // Click Movies filter pill -> triggers daypulse.search_history("Movies") through AgentKernel.
    click_semantic_key(&mut rt, &mut layout, "daypulse/history/filter/movies");
    let filtered_win = shared
        .read()
        .unwrap()
        .history_window_semantics(HISTORY_VIEWPORT_HEIGHT);
    assert!(
        filtered_win.total_count > 1_500 && filtered_win.total_count < 3_000,
        "Movies filter should match ~2,000 archive rows, got {}",
        filtered_win.total_count
    );
    let movie_texts = scene_texts(&rt, &layout);
    assert!(
        movie_texts.iter().any(|t| t == "Past Lives"),
        "Movies filter should display live movie session `Past Lives`: {movie_texts:?}"
    );
    assert!(
        !movie_texts.iter().any(|t| t == "Piranesi"),
        "Movies filter must exclude Reading session `Piranesi`"
    );

    // Log a unique session and filter directly by its title via AgentKernel search_history.
    let _ = handle
        .dispatch(ActionRequest::new(
            Actor::agent("indexer"),
            "daypulse.log_session",
            json!({
                "category": "photos",
                "title": "Nebula Darkroom Print",
                "notes": "Silver gelatin test strip",
                "duration_min": 50
            }),
        ))
        .wait()
        .expect("log unique session");
    let _ = handle
        .dispatch(ActionRequest::new(
            Actor::human("daypulse-ui"),
            "daypulse.search_history",
            json!({ "query": "Nebula Darkroom" }),
        ))
        .wait()
        .expect("search unique title");
    app.sync_from_kernel();
    sync_layout(&mut rt, &mut layout);

    let unique_rows = find_all_with_key_prefix(rt.widget_tree().unwrap(), "daypulse/history/row/");
    assert_eq!(unique_rows.len(), 1, "unique search should match 1 row");
    let unique_texts = scene_texts(&rt, &layout);
    assert!(unique_texts.iter().any(|t| t == "Nebula Darkroom Print"));
}

#[test]
fn weekly_recap_consumes_animated_reorder_state_flip_transforms_until_settled() {
    let app = DaypulseApp::new();
    let handle = app.kernel_handle();
    let shared = app.shared_state();

    let mut rt = Runtime::new();
    let mut layout = LayoutTree::new();
    rt.mount(app.clone());
    sync_layout(&mut rt, &mut layout);

    // Navigate to Weekly Recap via human click on `Recap ↗`.
    click_semantic_key(&mut rt, &mut layout, "daypulse/today/recap");
    assert_eq!(shared.read().unwrap().active_tab, DaypulseTab::WeeklyRecap);

    // Initial settled recap has zero FLIP vertical translation transforms.
    let initial_scene = SceneBuilder::build_for_runtime(&rt, &layout).expect("initial scene");
    assert!(
        initial_scene
            .iter_draw_transforms()
            .all(|(_, t)| t.f.abs() < 1e-3),
        "settled recap should have zero vertical FLIP offset, got {:?}",
        initial_scene.iter_draw_transforms().collect::<Vec<_>>()
    );

    // Inject a 300m Music session so Music jumps from rank #5 (60m) to rank #1 (360m),
    // triggering `sync_recap_reorder`.
    let _ = handle
        .dispatch(ActionRequest::new(
            Actor::agent("coach"),
            "daypulse.log_session",
            json!({
                "category": "music",
                "title": "All-Day Modular Synth Patch",
                "notes": "FLIP rank jump",
                "duration_min": 300
            }),
        ))
        .wait()
        .expect("log 300m music session");
    app.sync_from_kernel();

    // Advance spring slightly (32ms -> mid-flight, NOT yet settled).
    app.state_signal().update(|s| {
        s.step_animations(32);
    });
    assert!(
        shared.read().unwrap().recap_reorder.is_animating(),
        "recap FLIP springs must still be animating at 32ms"
    );
    sync_layout(&mut rt, &mut layout);

    let mid_scene = SceneBuilder::build_for_runtime(&rt, &layout).expect("mid-flight scene");
    let max_abs_dy = mid_scene
        .iter_draw_transforms()
        .map(|(_, t)| t.f.abs())
        .fold(0.0_f32, f32::max);
    assert!(
        max_abs_dy > 10.0,
        "expected non-zero vertical FLIP Transform::translate(0, dy) in RenderScene draw_transforms while reordering, max_abs_dy={max_abs_dy}"
    );

    // Advance until all springs settle -> FLIP offsets smoothly converge back to 0.0.
    app.state_signal().update(|s| {
        for _ in 0..120 {
            s.step_animations(16);
            if !s.recap_reorder.is_animating() {
                break;
            }
        }
    });
    assert!(
        !shared.read().unwrap().recap_reorder.is_animating(),
        "recap FLIP springs should settle within 2s"
    );
    sync_layout(&mut rt, &mut layout);

    let settled_scene = SceneBuilder::build_for_runtime(&rt, &layout).expect("settled scene");
    assert!(
        settled_scene
            .iter_draw_transforms()
            .all(|(_, t)| t.f.abs() < 1e-3),
        "settled recap FLIP transforms must converge to 0.0, got {:?}",
        settled_scene.iter_draw_transforms().collect::<Vec<_>>()
    );
}
