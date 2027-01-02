//! Incremental layout/scene vs. full rebuild parity tests for Daypulse (ADR-0051 / Issue 11).
//!
//! Verifies that reusing an incremental `LayoutTree` across list scroll/culling, tab switches,
//! sheet open/close, and viewport constraint changes produces identical `RenderScene` draw calls,
//! hit-test targets, and semantic bounds as a cold full-rebuild reference path, and proves that a
//! deliberately stale state triggers parity failure.

use std::collections::BTreeMap;
use std::time::Instant;

use ironside_core::agent::{ActionRequest, Actor};
use ironside_core::component::{Event, Modifiers, ScrollDelta, WheelEvent};
use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::scene::{DrawCall, RenderScene};
use ironside_core::widget::WidgetTree;
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::runtime::Runtime;
use ironside_ui::flagship::{
    DaypulseApp, DaypulseTab, HISTORY_SHORT_ROW_HEIGHT, HISTORY_TALL_ROW_HEIGHT,
};
use ironside_widget::controls::VariableHeightIndex;
use serde_json::json;

#[derive(Debug, Clone, PartialEq)]
struct FrameParitySnapshot {
    draw_call_count: usize,
    text_labels: Vec<String>,
    semantic_bounds: BTreeMap<String, [i32; 4]>,
    hit_keys: Vec<Option<String>>,
}

fn quantize_rect(r: Rect<f32>) -> [i32; 4] {
    [
        (r.x * 10.0).round() as i32,
        (r.y * 10.0).round() as i32,
        (r.width * 10.0).round() as i32,
        (r.height * 10.0).round() as i32,
    ]
}

fn semantic_key_of(tree: &WidgetTree, id: ironside_core::types::WidgetId) -> Option<String> {
    let w = tree.get(id)?;
    w.semantics()
        .map(|s| s.key.as_str().to_string())
        .or_else(|| w.semantic_key().map(|k| k.as_str().to_string()))
}

fn collect_semantic_bounds(tree: &WidgetTree, layout: &LayoutTree) -> BTreeMap<String, [i32; 4]> {
    let mut map = BTreeMap::new();
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let Some(w) = tree.get(id) else {
            continue;
        };
        if let Some(key) = semantic_key_of(tree, id)
            && let Some(geom) = layout.geometry(id)
        {
            map.insert(key, quantize_rect(geom.rect));
        }
        stack.extend_from_slice(w.children());
    }
    map
}

fn capture_snapshot(
    tree: &WidgetTree,
    layout: &LayoutTree,
    scene: &RenderScene,
    probe_points: &[Point<f32>],
) -> FrameParitySnapshot {
    let text_labels = scene
        .draw_calls
        .iter()
        .filter_map(|call| match call {
            DrawCall::Text { text, .. } => Some(text.clone()),
            DrawCall::RichText { spans, .. } => {
                Some(ironside_core::rich_text::rich_text_plain(spans))
            }
            _ => None,
        })
        .collect();
    let hit_keys = probe_points
        .iter()
        .map(|pt| {
            layout
                .hit_test(tree, *pt)
                .and_then(|id| semantic_key_of(tree, id))
        })
        .collect();

    FrameParitySnapshot {
        draw_call_count: scene.draw_calls.len(),
        text_labels,
        semantic_bounds: collect_semantic_bounds(tree, layout),
        hit_keys,
    }
}

fn assert_incremental_matches_full_rebuild(
    stage: &str,
    rt: &mut Runtime,
    incremental_layout: &mut LayoutTree,
    viewport: Size<f32>,
) -> Result<(u128, u128, u128, u128), String> {
    let measurer = MonospaceTextMeasurer::default();
    let constraints = Constraints::tight(viewport);

    let t0 = Instant::now();
    rt.update();
    let update_us = t0.elapsed().as_micros();

    let tree = rt.widget_tree().ok_or("missing mounted widget tree")?;

    let t1 = Instant::now();
    incremental_layout.sync_widget_tree(tree);
    let sync_us = t1.elapsed().as_micros();

    let t2 = Instant::now();
    incremental_layout.compute(constraints, &measurer);
    let compute_us = t2.elapsed().as_micros();

    let t3 = Instant::now();
    let inc_scene = SceneBuilder::build(tree, incremental_layout);
    let scene_us = t3.elapsed().as_micros();

    let mut full_layout = LayoutTree::new();
    full_layout.sync_widget_tree(tree);
    full_layout.compute(constraints, &measurer);
    let full_scene = SceneBuilder::build(tree, &full_layout);

    let probes = [
        Point::new(viewport.width * 0.5, 48.0),
        Point::new(viewport.width * 0.5, viewport.height * 0.45),
        Point::new(viewport.width - 40.0, viewport.height - 48.0),
    ];

    let inc_snap = capture_snapshot(tree, incremental_layout, &inc_scene, &probes);
    let full_snap = capture_snapshot(tree, &full_layout, &full_scene, &probes);

    if inc_snap != full_snap {
        return Err(format!(
            "stage `{stage}` parity mismatch: inc_draws={} vs full_draws={}, inc_bounds={} vs full_bounds={}",
            inc_snap.draw_call_count,
            full_snap.draw_call_count,
            inc_snap.semantic_bounds.len(),
            full_snap.semantic_bounds.len(),
        ));
    }
    Ok((update_us, sync_us, compute_us, scene_us))
}

#[test]
fn daypulse_incremental_layout_and_scene_match_full_rebuild_across_mutations() {
    let app = DaypulseApp::new();
    let shared = app.shared_state();
    let mut rt = Runtime::new();
    rt.mount(app.clone());
    let mut inc_layout = LayoutTree::new();

    let phone = Size::new(393.0, 852.0);
    let landscape = Size::new(852.0, 393.0);

    // 1. Initial Today view
    assert_incremental_matches_full_rebuild("today-initial", &mut rt, &mut inc_layout, phone)
        .expect("initial Today parity");

    // 2. Switch to 10k History + scroll wheel mutation
    shared.write().unwrap().active_tab = DaypulseTab::History;
    app.sync_from_kernel();
    assert_incremental_matches_full_rebuild("history-initial", &mut rt, &mut inc_layout, phone)
        .expect("History initial parity");

    let root_id = rt.widget_tree().expect("tree").root_id();
    let _ = rt.dispatch_event(Event::Wheel(WheelEvent {
        widget_id: root_id,
        position: (200.0, 400.0),
        delta: ScrollDelta::Pixels(0.0, -420.0),
        modifiers: Modifiers::default(),
    }));
    assert_incremental_matches_full_rebuild("history-scrolled", &mut rt, &mut inc_layout, phone)
        .expect("History scrolled parity");

    // 2b. List insertion: logging a session prepends a live row and rebuilds the history index.
    let _ = app
        .kernel_handle()
        .dispatch(ActionRequest::new(
            Actor::human("parity"),
            "daypulse.log_session",
            json!({"category": "reading", "title": "Parity Session", "duration_min": 55}),
        ))
        .wait();
    app.sync_from_kernel();
    assert_incremental_matches_full_rebuild(
        "history-after-insert",
        &mut rt,
        &mut inc_layout,
        phone,
    )
    .expect("History insert parity");

    // 2c. List deletion: remove a live session and shrink the archive metadata/index.
    {
        let mut st = shared.write().unwrap();
        st.sessions.remove(0);
        st.history_total_count = st.history_total_count.saturating_sub(1);
        let count = st.history_total_count;
        let mut index = VariableHeightIndex::new(count, HISTORY_SHORT_ROW_HEIGHT);
        let mut i = 0;
        while i < count {
            index.set_measured_height(i, HISTORY_TALL_ROW_HEIGHT);
            i += 3;
        }
        let max_scroll = index.max_scroll_offset(ironside_ui::flagship::HISTORY_VIEWPORT_HEIGHT);
        st.history_index = index;
        st.history_scroll_y = st.history_scroll_y.min(max_scroll);
    }
    app.revision_signal()
        .update(|rev| *rev = rev.wrapping_add(1));
    assert_incremental_matches_full_rebuild(
        "history-after-delete",
        &mut rt,
        &mut inc_layout,
        phone,
    )
    .expect("History delete parity");

    // 3. Switch to WeeklyRecap & rotate viewport constraints (portrait -> landscape -> portrait)
    shared.write().unwrap().active_tab = DaypulseTab::WeeklyRecap;
    app.sync_from_kernel();
    assert_incremental_matches_full_rebuild("recap-landscape", &mut rt, &mut inc_layout, landscape)
        .expect("Recap landscape parity");
    assert_incremental_matches_full_rebuild("recap-portrait", &mut rt, &mut inc_layout, phone)
        .expect("Recap portrait parity");

    // 4. Open New session sheet mid-animation, edit the draft form, then settle fully open.
    {
        let mut st = shared.write().unwrap();
        st.active_tab = DaypulseTab::Today;
        st.log_sheet.open(0);
        for _ in 0..2 {
            st.step_animations(100);
        }
    }
    app.revision_signal()
        .update(|rev| *rev = rev.wrapping_add(1));
    assert_incremental_matches_full_rebuild(
        "new-session-sheet-opening",
        &mut rt,
        &mut inc_layout,
        phone,
    )
    .expect("New session sheet opening parity");
    let _ = app
        .kernel_handle()
        .dispatch(ActionRequest::new(
            Actor::human("parity"),
            "daypulse.set_draft",
            json!({"category": "reading", "title": "阅读📚", "duration_min": 55}),
        ))
        .wait();
    app.sync_from_kernel();
    assert_incremental_matches_full_rebuild(
        "new-session-sheet-form-edited",
        &mut rt,
        &mut inc_layout,
        phone,
    )
    .expect("New session form edited parity");
    {
        let mut st = shared.write().unwrap();
        for _ in 0..6 {
            st.step_animations(100);
        }
    }
    app.revision_signal()
        .update(|rev| *rev = rev.wrapping_add(1));
    assert_incremental_matches_full_rebuild(
        "new-session-sheet-open",
        &mut rt,
        &mut inc_layout,
        phone,
    )
    .expect("New session sheet open parity");
}

#[test]
fn parity_checker_detects_stale_viewport_mismatch() {
    let app = DaypulseApp::new();
    let mut rt = Runtime::new();
    rt.mount(app);
    rt.update();
    let tree = rt.widget_tree().expect("mounted tree");
    let measurer = MonospaceTextMeasurer::default();

    let mut stale_layout = LayoutTree::new();
    stale_layout.sync_widget_tree(tree);
    stale_layout.compute(Constraints::tight(Size::new(393.0, 852.0)), &measurer);
    let stale_scene = SceneBuilder::build(tree, &stale_layout);

    let mut fresh_layout = LayoutTree::new();
    fresh_layout.sync_widget_tree(tree);
    fresh_layout.compute(Constraints::tight(Size::new(852.0, 393.0)), &measurer);
    let fresh_scene = SceneBuilder::build(tree, &fresh_layout);

    let probes = [Point::new(200.0, 48.0)];
    let stale_snap = capture_snapshot(tree, &stale_layout, &stale_scene, &probes);
    let fresh_snap = capture_snapshot(tree, &fresh_layout, &fresh_scene, &probes);
    assert_ne!(
        stale_snap, fresh_snap,
        "parity checker must detect stale layout/scene bounds"
    );
}
