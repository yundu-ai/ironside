use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Insets, Size};
use ironside_core::style::{Overflow, Style};
use ironside_core::widget::WidgetChanges;
use ironside_engine::layout::{Constraints, LayoutTree, SceneBuilder};
use ironside_engine::runtime::Runtime;
use ironside_reactivity::{Signal, signal};
use ironside_widget::controls::data::VariableHeightIndex;
use ironside_widget::{col, text};

use crate::support::{new_cosmic_measurer, percentile_us};

const TEN_K_ROWS: usize = 10_000;
const LIST_VIEWPORT_W: f32 = 400.0;
const LIST_VIEWPORT_H: f32 = 640.0;
const LIST_SCROLL_STEPS: usize = 40;

fn build_variable_height_index() -> Rc<VariableHeightIndex> {
    let mut idx = VariableHeightIndex::new(TEN_K_ROWS, 36.0);
    for i in (0..TEN_K_ROWS).step_by(3) {
        idx.set_measured_height(i, 68.0);
    }
    Rc::new(idx)
}

struct VariableHeightRow {
    index: usize,
    height: f32,
}

impl Component for VariableHeightRow {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let label = if self.height > 50.0 {
            format!("Row #{:05} [68px] expanded item", self.index)
        } else {
            format!("Row #{:05} [36px] item", self.index)
        };
        WidgetNode::container(vec![text(label).with_style(Style {
            font_family: Some("Tuffy".to_string()),
            ..Style::empty()
        })])
        .with_style(Style {
            width: Some(LIST_VIEWPORT_W),
            height: Some(self.height),
            padding: Some(Insets::new(4.0, 10.0, 4.0, 10.0)),
            ..Style::default()
        })
    }
}

struct VariableHeightTenKList {
    index: Rc<VariableHeightIndex>,
    scroll_y: Signal<f32>,
    viewport_height: f32,
    overscan: usize,
}

impl Component for VariableHeightTenKList {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let max_scroll = self.index.max_scroll_offset(self.viewport_height);
        let scroll_y = self.scroll_y.get().clamp(0.0, max_scroll);
        let range = self
            .index
            .visible_range(scroll_y, self.viewport_height, self.overscan);

        let top_spacer_h = self.index.offset_of(range.start);
        let visible_end_y = self.index.offset_of(range.end);
        let bottom_spacer_h = (self.index.total_height() - visible_end_y).max(0.0);

        let mut children = Vec::with_capacity(range.len() + 2);
        children.push(WidgetNode::container(vec![]).with_style(Style {
            width: Some(LIST_VIEWPORT_W),
            height: Some(top_spacer_h),
            ..Style::default()
        }));

        for row_idx in range {
            let row_height = self.index.height_of(row_idx);
            children.push(WidgetNode::keyed_component(
                format!("var-row-{row_idx}"),
                VariableHeightRow {
                    index: row_idx,
                    height: row_height,
                },
            ));
        }

        children.push(WidgetNode::container(vec![]).with_style(Style {
            width: Some(LIST_VIEWPORT_W),
            height: Some(bottom_spacer_h),
            ..Style::default()
        }));

        WidgetNode::container(children).with_style(Style {
            width: Some(LIST_VIEWPORT_W),
            height: Some(self.viewport_height),
            overflow: Some(Overflow::Clip),
            ..Style::default()
        })
    }
}

struct LeafNode(Signal<u64>);

impl Component for LeafNode {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        text(format!("leaf-{}", self.0.get()))
    }
}

struct ThousandNodeTree {
    target_sig: Signal<u64>,
}

impl Component for ThousandNodeTree {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let mut children = Vec::with_capacity(1_000);
        for i in 0..999 {
            children.push(text(format!("static-{i}")));
        }
        children.push(WidgetNode::component(LeafNode(self.target_sig)));
        col(children)
    }
}

#[test]
fn budget_1_ten_thousand_row_virtual_list_scroll_stays_constant_visible_window() {
    let var_idx = build_variable_height_index();
    let total_height = var_idx.total_height();
    // 3,334 tall rows (68px) + 6,666 std rows (36px) = 466,688px.
    assert!(
        (total_height - 466_688.0).abs() < 1.0,
        "unexpected variable-height total: {total_height}"
    );
    let max_scroll = var_idx.max_scroll_offset(LIST_VIEWPORT_H);

    let scroll = signal(0.0_f32);
    let mut rt = Runtime::new();
    let last_changes = Rc::new(RefCell::new(WidgetChanges::default()));
    let changes_sink = Rc::clone(&last_changes);
    let _sub = rt.subscribe_changes(move |changes| {
        *changes_sink.borrow_mut() = changes.clone();
    });
    rt.mount(VariableHeightTenKList {
        index: Rc::clone(&var_idx),
        scroll_y: scroll,
        viewport_height: LIST_VIEWPORT_H,
        overscan: 3,
    });

    let mut layout = LayoutTree::new();
    let measurer = new_cosmic_measurer();
    let constraints = Constraints::tight(Size::new(LIST_VIEWPORT_W, LIST_VIEWPORT_H));
    layout.sync_widget_tree(rt.widget_tree().expect("mounted widget tree"));
    layout.compute(constraints, &measurer);

    let mut frame_us = Vec::with_capacity(LIST_SCROLL_STEPS);
    let mut max_mounted_nodes = 0usize;
    let mut max_row_reached = 0usize;

    // 40 scroll steps spanning head (0%), middle (~50%), and tail (100%) of all 10,000 rows:
    // exercises both O(log N) full-list teleports and incremental keyed-row scrolling.
    let mut targets = Vec::with_capacity(LIST_SCROLL_STEPS);
    for i in 0..13 {
        targets.push((i as f32) * 220.0);
    }
    let mid_base = (max_scroll * 0.5).max(0.0);
    for i in 0..13 {
        targets.push((mid_base + (i as f32) * 220.0).min(max_scroll));
    }
    let tail_base = (max_scroll - 13.0 * 220.0).max(0.0);
    for i in 0..14 {
        let y = if i == 13 {
            max_scroll
        } else {
            (tail_base + (i as f32) * 220.0).min(max_scroll)
        };
        targets.push(y);
    }
    assert_eq!(targets.len(), LIST_SCROLL_STEPS);

    for (step, target_y) in targets.into_iter().enumerate() {
        let expected_range = var_idx.visible_range(target_y, LIST_VIEWPORT_H, 3);
        max_row_reached = max_row_reached.max(expected_range.end);

        scroll.set(target_y);
        *last_changes.borrow_mut() = WidgetChanges::default();
        let t0 = Instant::now();
        rt.update();
        let changes = std::mem::take(&mut *last_changes.borrow_mut());
        let tree = rt.widget_tree().expect("mounted widget tree");
        let mounted = tree.len();
        max_mounted_nodes = max_mounted_nodes.max(mounted);
        assert!(
            mounted < 90,
            "variable-height 10k virtual list mounted {mounted} nodes at step {step} (y={target_y:.1})"
        );
        layout.sync_changes(tree, &changes);
        layout.compute(constraints, &measurer);
        let scene = SceneBuilder::build(tree, &layout);
        assert!(!scene.draw_calls.is_empty());
        frame_us.push(t0.elapsed().as_micros());
    }
    assert_eq!(
        max_row_reached, TEN_K_ROWS,
        "40-step scroll trajectory must reach the tail of all 10,000 rows"
    );

    frame_us.sort_unstable();
    let median_us = frame_us[frame_us.len() / 2];
    let p99_us = percentile_us(&frame_us, 99);
    let ceiling_us: u128 = if cfg!(debug_assertions) {
        40_000
    } else {
        4_000
    };
    println!(
        "IRONSIDE_BUDGET_METRIC id=budget_1_virtual_list_10k p99_us={p99_us} median_us={median_us} ceiling_us={ceiling_us} max_mounted_nodes={max_mounted_nodes} scroll_steps={LIST_SCROLL_STEPS}"
    );
    assert!(
        p99_us <= ceiling_us,
        "10k variable-height virtual list p99 frame time {p99_us}us exceeded budget {ceiling_us}us (median={median_us}us)"
    );
}

#[test]
fn budget_2_single_signal_in_thousand_node_tree_rebuilds_only_one_leaf() {
    let target = signal(1u64);
    let mut rt = Runtime::new();
    let last_changes = Rc::new(RefCell::new(WidgetChanges::default()));
    let changes_sink = Rc::clone(&last_changes);
    let _sub = rt.subscribe_changes(move |changes| {
        *changes_sink.borrow_mut() = changes.clone();
    });
    rt.mount(ThousandNodeTree { target_sig: target });

    let mut layout = LayoutTree::new();
    let measurer = new_cosmic_measurer();
    let constraints = Constraints::tight(Size::new(600.0, 24_000.0));
    layout.sync_widget_tree(rt.widget_tree().expect("mounted widget tree"));
    layout.compute(constraints, &measurer);

    let mut samples_us = Vec::with_capacity(50);
    let mut max_touched_nodes = 0usize;
    let mut scene_draw_calls = 0usize;

    for n in 2..=51 {
        target.set(n);
        *last_changes.borrow_mut() = WidgetChanges::default();
        let t0 = Instant::now();
        rt.update();
        let changes = std::mem::take(&mut *last_changes.borrow_mut());
        let tree = rt.widget_tree().expect("mounted widget tree");
        layout.sync_changes(tree, &changes);
        layout.compute(constraints, &measurer);
        let scene = SceneBuilder::build(tree, &layout);
        samples_us.push(t0.elapsed().as_micros());

        let touched = changes.rebuilt.len() + changes.added.len() + changes.removed.len();
        max_touched_nodes = max_touched_nodes.max(touched);
        scene_draw_calls = scene.draw_calls.len();
        assert!(
            touched > 0 && touched <= 3,
            "single signal change rebuilt {touched} nodes instead of localized leaf"
        );
        assert!(
            scene_draw_calls >= 1_000,
            "full 1,000-node scene must be built, got {scene_draw_calls} draw calls"
        );
    }

    samples_us.sort_unstable();
    let median_us = samples_us[samples_us.len() / 2];
    let p99_us = percentile_us(&samples_us, 99);
    let ceiling_us: u128 = if cfg!(debug_assertions) {
        15_000
    } else {
        1_500
    };
    println!(
        "IRONSIDE_BUDGET_METRIC id=budget_2_thousand_node_signal median_us={median_us} p99_us={p99_us} ceiling_us={ceiling_us} max_touched_nodes={max_touched_nodes} scene_draw_calls={scene_draw_calls}"
    );
    assert!(
        median_us <= ceiling_us,
        "single-signal full pipeline median {median_us}us exceeded budget {ceiling_us}us (p99={p99_us}us)"
    );
}

#[test]
fn budget_3_static_idle_ui_submits_zero_frames_over_five_seconds() {
    let mut rt = Runtime::new();
    rt.mount(ThousandNodeTree {
        target_sig: signal(0),
    });
    assert_eq!(rt.next_deadline_ns(), None);

    let mut fired_total = 0usize;
    for sec in 1..=5 {
        fired_total += rt.advance_time(Duration::from_secs(sec));
        assert_eq!(rt.next_deadline_ns(), None);
    }
    println!(
        "IRONSIDE_BUDGET_METRIC id=budget_3_idle_zero_frames fired_frames={fired_total} duration_secs=5"
    );
    assert_eq!(
        fired_total, 0,
        "idle UI must submit strictly 0 frames over 5 seconds"
    );
}
