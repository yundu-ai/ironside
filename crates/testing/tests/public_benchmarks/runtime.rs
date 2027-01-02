use std::cell::RefCell;
use std::hint::black_box;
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

use crate::support::{new_cosmic_measurer, summarize_ns};

const TEN_K_ROWS: usize = 10_000;
const LIST_VIEWPORT_W: f32 = 400.0;
const LIST_VIEWPORT_H: f32 = 640.0;

// ---------------------------------------------------------------------------
// 1. 10,000-row variable-height virtual list scroll
// ---------------------------------------------------------------------------

struct VarRow {
    index: usize,
    height: f32,
}

impl Component for VarRow {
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

struct TenKVirtualList {
    index: Rc<VariableHeightIndex>,
    scroll_y: Signal<f32>,
    viewport_h: f32,
    overscan: usize,
}

impl Component for TenKVirtualList {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let max_scroll = self.index.max_scroll_offset(self.viewport_h);
        let scroll_y = self.scroll_y.get().clamp(0.0, max_scroll);
        let range = self
            .index
            .visible_range(scroll_y, self.viewport_h, self.overscan);
        let top_h = self.index.offset_of(range.start);
        let end_y = self.index.offset_of(range.end);
        let bottom_h = (self.index.total_height() - end_y).max(0.0);

        let mut children = Vec::with_capacity(range.len() + 2);
        children.push(WidgetNode::container(vec![]).with_style(Style {
            width: Some(LIST_VIEWPORT_W),
            height: Some(top_h),
            ..Style::default()
        }));
        for idx in range {
            children.push(WidgetNode::keyed_component(
                format!("row-{idx}"),
                VarRow {
                    index: idx,
                    height: self.index.height_of(idx),
                },
            ));
        }
        children.push(WidgetNode::container(vec![]).with_style(Style {
            width: Some(LIST_VIEWPORT_W),
            height: Some(bottom_h),
            ..Style::default()
        }));

        WidgetNode::container(children).with_style(Style {
            width: Some(LIST_VIEWPORT_W),
            height: Some(self.viewport_h),
            overflow: Some(Overflow::Clip),
            ..Style::default()
        })
    }
}

#[test]
fn bench_1_ten_thousand_row_variable_height_virtual_list_scroll() {
    let mut raw_idx = VariableHeightIndex::new(TEN_K_ROWS, 36.0);
    for i in (0..TEN_K_ROWS).step_by(3) {
        raw_idx.set_measured_height(i, 68.0);
    }
    let var_idx = Rc::new(raw_idx);
    let max_scroll = var_idx.max_scroll_offset(LIST_VIEWPORT_H);

    let scroll = signal(0.0_f32);
    let mut rt = Runtime::new();
    let last_changes = Rc::new(RefCell::new(WidgetChanges::default()));
    let sink = Rc::clone(&last_changes);
    let _sub = rt.subscribe_changes(move |c| *sink.borrow_mut() = c.clone());
    rt.mount(TenKVirtualList {
        index: Rc::clone(&var_idx),
        scroll_y: scroll,
        viewport_h: LIST_VIEWPORT_H,
        overscan: 3,
    });

    let mut layout = LayoutTree::new();
    let measurer = new_cosmic_measurer();
    let constraints = Constraints::tight(Size::new(LIST_VIEWPORT_W, LIST_VIEWPORT_H));
    layout.sync_widget_tree(rt.widget_tree().expect("mounted tree"));
    layout.compute(constraints, &measurer);

    // 5 warmup steps
    for step in 1..=5 {
        scroll.set((step as f32) * 180.0);
        *last_changes.borrow_mut() = WidgetChanges::default();
        rt.update();
        let changes = std::mem::take(&mut *last_changes.borrow_mut());
        let tree = rt.widget_tree().expect("tree");
        layout.sync_changes(tree, &changes);
        layout.compute(constraints, &measurer);
        let _ = black_box(SceneBuilder::build(tree, &layout));
    }

    // 60 measured steps spanning head (0%), middle (50%), and tail (100%) of all 10,000 rows.
    let mut targets = Vec::with_capacity(60);
    for i in 0..20 {
        targets.push((i as f32) * 220.0);
    }
    let mid_base = (max_scroll * 0.5).max(0.0);
    for i in 0..20 {
        targets.push((mid_base + (i as f32) * 220.0).min(max_scroll));
    }
    let tail_base = (max_scroll - 19.0 * 220.0).max(0.0);
    for i in 0..20 {
        let y = if i == 19 {
            max_scroll
        } else {
            (tail_base + (i as f32) * 220.0).min(max_scroll)
        };
        targets.push(y);
    }

    let mut samples_ns = Vec::with_capacity(targets.len());
    let mut max_mounted_nodes = 0usize;
    let mut max_row_reached = 0usize;

    for target_y in targets {
        let expected = var_idx.visible_range(target_y, LIST_VIEWPORT_H, 3);
        max_row_reached = max_row_reached.max(expected.end);

        scroll.set(target_y);
        *last_changes.borrow_mut() = WidgetChanges::default();
        let t0 = Instant::now();
        rt.update();
        let changes = std::mem::take(&mut *last_changes.borrow_mut());
        let tree = rt.widget_tree().expect("tree");
        max_mounted_nodes = max_mounted_nodes.max(tree.len());
        layout.sync_changes(tree, &changes);
        layout.compute(constraints, &measurer);
        let scene = SceneBuilder::build(tree, &layout);
        black_box(&scene);
        samples_ns.push(t0.elapsed().as_nanos());
        assert!(!scene.draw_calls.is_empty());
    }

    assert_eq!(max_row_reached, TEN_K_ROWS);
    assert!(max_mounted_nodes < 90);
    let stats = summarize_ns(samples_ns);
    println!(
        "IRONSIDE_PUBLIC_BENCH id=virtual_list_10k_scroll rows={TEN_K_ROWS} samples={} p50_us={:.2} p95_us={:.2} p99_us={:.2} mean_us={:.2} peak_mounted_nodes={max_mounted_nodes}",
        stats.samples, stats.p50_us, stats.p95_us, stats.p99_us, stats.mean_us
    );
}

// ---------------------------------------------------------------------------
// 2. 1,000-node tree single-Signal localized update (full pipeline)
// ---------------------------------------------------------------------------

struct ReactiveLeaf(Signal<u64>);

impl Component for ReactiveLeaf {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        text(format!("leaf-{}", self.0.get()))
    }
}

struct ThousandNodeTree {
    target: Signal<u64>,
}

impl Component for ThousandNodeTree {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let mut children = Vec::with_capacity(1_000);
        for i in 0..999 {
            children.push(text(format!("static-node-{i}")));
        }
        children.push(WidgetNode::component(ReactiveLeaf(self.target)));
        col(children)
    }
}

#[test]
fn bench_2_thousand_node_tree_single_signal_local_update() {
    let target = signal(0u64);
    let mut rt = Runtime::new();
    let last_changes = Rc::new(RefCell::new(WidgetChanges::default()));
    let sink = Rc::clone(&last_changes);
    let _sub = rt.subscribe_changes(move |c| *sink.borrow_mut() = c.clone());
    rt.mount(ThousandNodeTree { target });

    let mut layout = LayoutTree::new();
    let measurer = new_cosmic_measurer();
    let constraints = Constraints::tight(Size::new(600.0, 24_000.0));
    layout.sync_widget_tree(rt.widget_tree().expect("tree"));
    layout.compute(constraints, &measurer);

    // 5 warmup iterations + 100 measured iterations.
    let mut samples_ns = Vec::with_capacity(100);
    let mut max_dirty_nodes = 0usize;
    let mut draw_calls = 0usize;

    for i in 1..=105u64 {
        target.set(i);
        *last_changes.borrow_mut() = WidgetChanges::default();
        let t0 = Instant::now();
        rt.update();
        let changes = std::mem::take(&mut *last_changes.borrow_mut());
        let tree = rt.widget_tree().expect("tree");
        layout.sync_changes(tree, &changes);
        layout.compute(constraints, &measurer);
        let scene = SceneBuilder::build(tree, &layout);
        black_box(&scene);
        let elapsed_ns = t0.elapsed().as_nanos();

        let touched = changes.rebuilt.len() + changes.added.len() + changes.removed.len();
        assert!(
            touched > 0 && touched <= 3,
            "expected localized leaf rebuild, got {touched}"
        );
        assert!(scene.draw_calls.len() >= 1_000);
        if i > 5 {
            max_dirty_nodes = max_dirty_nodes.max(touched);
            draw_calls = scene.draw_calls.len();
            samples_ns.push(elapsed_ns);
        }
    }

    let stats = summarize_ns(samples_ns);
    println!(
        "IRONSIDE_PUBLIC_BENCH id=thousand_node_single_signal nodes=1000 samples={} p50_us={:.2} p95_us={:.2} p99_us={:.2} mean_us={:.2} dirty_nodes={max_dirty_nodes} draw_calls={draw_calls}",
        stats.samples, stats.p50_us, stats.p95_us, stats.p99_us, stats.mean_us
    );
}

// ---------------------------------------------------------------------------
// 6. Static idle 5 seconds => strictly 0 frames
// ---------------------------------------------------------------------------

#[test]
fn bench_6_static_idle_five_seconds_zero_frames() {
    let mut rt = Runtime::new();
    rt.mount(ThousandNodeTree { target: signal(0) });
    assert_eq!(rt.next_deadline_ns(), None);

    let mut fired_frames = 0usize;
    for tick in 1..=50u64 {
        fired_frames += rt.advance_time(Duration::from_millis(tick * 100));
        assert_eq!(rt.next_deadline_ns(), None);
    }

    assert_eq!(
        fired_frames, 0,
        "idle static UI must submit 0 frames over 5s"
    );
    println!(
        "IRONSIDE_PUBLIC_BENCH id=idle_5s_zero_frames duration_secs=5 ticks=50 fired_frames={fired_frames}"
    );
}
