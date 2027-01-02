//! Regression tests for Daypulse History touch scrolling on mobile (ADR-0032):
//! touch drags inside the 10k virtualized archive must drive `daypulse.scroll_history`, not the
//! outer page scroll container, and clipped virtual tracks must not inflate ancestor scroll bounds.

use std::time::Duration;

use ironside_core::types::WidgetId;
use ironside_core::widget::WidgetTree;
use ironside_engine::runtime::max_scroll_bounds;
use ironside_ui::flagship::{DaypulseApp, DaypulseTab};
use ironside_ui::{AppController, SafeAreaInsets, TouchPhase};

const SCALE: f32 = 3.0;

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

fn find_scrollable_ids(tree: &WidgetTree) -> Vec<WidgetId> {
    let mut out = Vec::new();
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let Some(w) = tree.get(id) else {
            continue;
        };
        if let Some(style) = w.style()
            && style.effective_overflow_y().is_scrollable()
        {
            out.push(id);
        }
        stack.extend_from_slice(w.children());
    }
    out
}

fn row_keys(tree: &WidgetTree) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let Some(w) = tree.get(id) else {
            continue;
        };
        if let Some(sem) = w.semantics()
            && sem.key.as_str().starts_with("daypulse/history/row/")
        {
            out.push(sem.key.as_str().to_string());
        }
        stack.extend_from_slice(w.children());
    }
    out.sort();
    out
}

#[test]
fn history_touch_drag_scrolls_virtual_list_not_outer_page() {
    let app = DaypulseApp::new();
    let shared = app.shared_state();
    let state_sig = app.state_signal();
    let mut ctrl = AppController::new();
    ctrl.start(app);
    ctrl.attach_headless_surface(1179, 2556, SCALE)
        .expect("attach headless");
    ctrl.set_safe_area_insets(SafeAreaInsets::new(59.0, 0.0, 34.0, 0.0));
    state_sig.update(|s| s.switch_tab(DaypulseTab::History));
    let _ = ctrl.render_frame();
    let _ = ctrl.advance_time(Duration::from_millis(16));

    let app_ref = ctrl.app().expect("app");
    let tree = app_ref.runtime().widget_tree().expect("tree");
    let vp_id = find_by_semantic_key(tree, "daypulse/history/viewport").expect("viewport");
    let rect = app_ref.layout().geometry(vp_id).expect("vp geom").rect;
    let offset = app_ref.runtime().viewport_offset();
    let cx = (rect.x + rect.width * 0.5) * SCALE;
    let cy = (rect.y + rect.height * 0.5 + offset.1) * SCALE;

    let outer_scrollables = find_scrollable_ids(tree);
    assert!(
        !outer_scrollables.is_empty(),
        "expected scrollable main page"
    );
    let before_rows = row_keys(tree);
    assert_eq!(
        before_rows.first().map(String::as_str),
        Some("daypulse/history/row/0")
    );
    assert!(before_rows.len() < 35, "expected O(visible) rows");

    let mut t = Duration::from_millis(20);
    let _ = ctrl.on_touch_at(TouchPhase::Down, cx, cy, t);
    for step in 1..=6 {
        t += Duration::from_millis(16);
        let _ = ctrl.on_touch_at(TouchPhase::Move, cx, cy - step as f32 * 60.0, t);
    }
    t += Duration::from_millis(16);
    let _ = ctrl.on_touch_at(TouchPhase::Up, cx, cy - 360.0, t);
    for tick in 1..=60 {
        let _ = ctrl.advance_time(t + Duration::from_millis(tick * 8));
    }
    let _ = ctrl.render_frame();

    let scroll_y = shared.read().unwrap().history_scroll_y;
    assert!(
        scroll_y > 100.0,
        "touch drag on History must scroll virtualized archive, got scroll_y={scroll_y}"
    );
    let app_ref = ctrl.app().expect("app");
    for id in outer_scrollables {
        let off = app_ref.runtime().scroll_offset(id);
        assert!(
            off.y.abs() < 0.01,
            "outer page scroll must stay put while History consumes touch drag, got {off:?}"
        );
    }
    let after_rows = row_keys(app_ref.runtime().widget_tree().unwrap());
    assert!(
        after_rows.len() < 35,
        "scrolled virtual window must stay O(visible), got {}",
        after_rows.len()
    );
    assert!(
        !after_rows.contains(&"daypulse/history/row/0".to_string()),
        "scrolled window should advance past the top rows, got {after_rows:?}"
    );
    let top_spacer = find_by_semantic_key(
        app_ref.runtime().widget_tree().unwrap(),
        "daypulse/history/top_spacer",
    )
    .expect("top spacer");
    let spacer_h = app_ref
        .layout()
        .geometry(top_spacer)
        .expect("spacer geom")
        .rect
        .height;
    assert!(
        spacer_h > 100.0,
        "top spacer must track scroll offset, got {spacer_h}"
    );
}

#[test]
fn history_page_scroll_bounds_exclude_clipped_virtual_track() {
    let app = DaypulseApp::new();
    let state_sig = app.state_signal();
    let mut ctrl = AppController::new();
    ctrl.start(app);
    ctrl.attach_headless_surface(1179, 2556, SCALE)
        .expect("attach headless");
    ctrl.set_safe_area_insets(SafeAreaInsets::new(59.0, 0.0, 34.0, 0.0));
    state_sig.update(|s| s.switch_tab(DaypulseTab::History));
    let _ = ctrl.render_frame();

    let app_ref = ctrl.app().expect("app");
    let tree = app_ref.runtime().widget_tree().unwrap();
    for id in find_scrollable_ids(tree) {
        let bounds = max_scroll_bounds(tree, app_ref.layout(), id).expect("bounds");
        assert!(
            bounds.1 < 120.0,
            "clipped History virtual track must not inflate outer scroll bounds, got {bounds:?}"
        );
    }

    // Dragging on the History header/search (outside the virtual viewport) must not leave the
    // page scrolled into a large blank area.
    let header_id = find_by_semantic_key(tree, "daypulse/history/search").expect("search");
    let rect = app_ref
        .layout()
        .geometry(header_id)
        .expect("search geom")
        .rect;
    let offset = app_ref.runtime().viewport_offset();
    let cx = (rect.x + rect.width * 0.5) * SCALE;
    let cy = (rect.y + rect.height * 0.5 + offset.1) * SCALE;
    let mut t = Duration::from_millis(20);
    let _ = ctrl.on_touch_at(TouchPhase::Down, cx, cy, t);
    for step in 1..=5 {
        t += Duration::from_millis(16);
        let _ = ctrl.on_touch_at(TouchPhase::Move, cx, cy - step as f32 * 50.0, t);
    }
    t += Duration::from_millis(16);
    let _ = ctrl.on_touch_at(TouchPhase::Up, cx, cy - 250.0, t);
    for tick in 1..=60 {
        let _ = ctrl.advance_time(t + Duration::from_millis(tick * 8));
    }
    let _ = ctrl.render_frame();

    let app_ref = ctrl.app().expect("app");
    for id in find_scrollable_ids(app_ref.runtime().widget_tree().unwrap()) {
        let off = app_ref.runtime().scroll_offset(id);
        assert!(
            off.y.abs() < 0.01,
            "History page fits viewport after clip-aware bounds; outer offset must settle at 0, got {off:?}"
        );
    }
    let (vx, vy) = app_ref.runtime().viewport_offset();
    assert!(
        vx.abs() < 0.01 && (vy - 59.0).abs() < 0.01,
        "viewport offset must settle to safe-area top, got ({vx}, {vy})"
    );
}
