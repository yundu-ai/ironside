use std::cell::RefCell;
use std::hint::black_box;
use std::rc::Rc;
use std::time::{Duration, Instant};

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Insets, Point, Size};
use ironside_core::style::Style;
use ironside_core::types::WidgetId;
use ironside_engine::layout::{FlexLayout, LayoutMode, LayoutTree, MonospaceTextMeasurer};
use ironside_engine::runtime::{Runtime, WidgetChanges};
use ironside_reactivity::{Signal, signal};

// 1 root Column + 50 Row groups + 949 leaf items (49 * 19 + 1 * 18) = 1,000 exact layout nodes.
const ROW_GROUPS: usize = 50;
const ITEMS_PER_FULL_ROW: usize = 19;
const ITEMS_IN_LAST_ROW: usize = 18;
const TOTAL_NODES: usize =
    1 + ROW_GROUPS + (ROW_GROUPS - 1) * ITEMS_PER_FULL_ROW + ITEMS_IN_LAST_ROW;
const TARGET_ROW: usize = 25;
const TARGET_COL: usize = 9;
const CHAR_WIDTH: f32 = 8.0;
const LINE_HEIGHT: f32 = 14.0;
const CELL_PADDING: f32 = 2.0;
const VIEWPORT: Size<f32> = Size {
    width: 1280.0,
    height: 720.0,
};

struct ReactiveCell {
    label: Signal<String>,
}

impl Component for ReactiveCell {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::text(self.label.get()).with_style(Style {
            padding: Some(Insets::all(CELL_PADDING)),
            ..Style::empty()
        })
    }
}

struct ThousandNodeRoot {
    target_label: Signal<String>,
}

impl Component for ThousandNodeRoot {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let mut rows = Vec::with_capacity(ROW_GROUPS);
        for row_idx in 0..ROW_GROUPS {
            let count = if row_idx + 1 == ROW_GROUPS {
                ITEMS_IN_LAST_ROW
            } else {
                ITEMS_PER_FULL_ROW
            };
            let mut items = Vec::with_capacity(count);
            for col_idx in 0..count {
                if row_idx == TARGET_ROW && col_idx == TARGET_COL {
                    items.push(WidgetNode::component(ReactiveCell {
                        label: self.target_label.clone(),
                    }));
                } else {
                    items.push(
                        WidgetNode::text(format!("r{row_idx}c{col_idx}")).with_style(Style {
                            width: Some(48.0),
                            height: Some(12.0),
                            ..Style::empty()
                        }),
                    );
                }
            }
            rows.push(WidgetNode::container(items).with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    gap: 4.0,
                    ..FlexLayout::row()
                })),
                ..Style::empty()
            }));
        }

        WidgetNode::container(rows).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                gap: 2.0,
                ..FlexLayout::column()
            })),
            padding: Some(Insets::all(4.0)),
            ..Style::empty()
        })
    }
}

struct BenchFixture {
    rt: Runtime,
    label: Signal<String>,
    root_id: WidgetId,
    target_leaf_id: WidgetId,
    measurer: MonospaceTextMeasurer,
}

impl BenchFixture {
    fn new(initial_label: &str) -> Self {
        assert_eq!(TOTAL_NODES, 1_000);
        let label = signal(initial_label.to_string());
        let mut rt = Runtime::new();
        let root_id = rt.mount(ThousandNodeRoot {
            target_label: label.clone(),
        });
        let tree = rt.widget_tree().expect("mounted tree");
        assert_eq!(tree.len(), TOTAL_NODES);

        let target_row_id = tree.get(root_id).expect("root").children()[TARGET_ROW];
        let target_leaf_id = tree.get(target_row_id).expect("target row").children()[TARGET_COL];

        Self {
            rt,
            label,
            root_id,
            target_leaf_id,
            measurer: MonospaceTextMeasurer::fixed(CHAR_WIDTH, LINE_HEIGHT),
        }
    }

    fn build_synced_layout(&self) -> LayoutTree {
        let mut layout = LayoutTree::new();
        layout.sync_widget_tree(self.rt.widget_tree().expect("mounted tree"));
        assert_eq!(layout.len(), TOTAL_NODES);
        layout
    }
}

fn label_for_tick(tick: usize) -> String {
    if tick % 2 == 0 {
        format!("short-{tick}")
    } else {
        format!("longer-label-{tick}")
    }
}

struct Stats {
    samples: usize,
    batch_size: usize,
    mean_ns: f64,
    median_ns: f64,
    p95_ns: f64,
    p99_ns: f64,
    min_ns: f64,
}

impl Stats {
    fn from_per_op_ns(mut per_op_ns: Vec<f64>, batch_size: usize) -> Self {
        per_op_ns.sort_by(f64::total_cmp);
        let samples = per_op_ns.len();
        let mean_ns = per_op_ns.iter().sum::<f64>() / (samples as f64);
        let median_ns = per_op_ns[samples / 2];
        let p95_ns = per_op_ns[(samples * 95) / 100];
        let p99_ns = per_op_ns[(samples * 99) / 100];
        let min_ns = per_op_ns[0];
        Self {
            samples,
            batch_size,
            mean_ns,
            median_ns,
            p95_ns,
            p99_ns,
            min_ns,
        }
    }
}

fn measure_batched(
    warmup_batches: usize,
    batches: usize,
    batch_size: usize,
    mut op: impl FnMut(),
) -> Stats {
    for _ in 0..warmup_batches {
        for _ in 0..batch_size {
            op();
        }
    }

    let mut per_op_ns = Vec::with_capacity(batches);
    for _ in 0..batches {
        let start = Instant::now();
        for _ in 0..batch_size {
            op();
        }
        let elapsed: Duration = start.elapsed();
        per_op_ns.push((elapsed.as_secs_f64() * 1_000_000_000.0) / (batch_size as f64));
    }

    Stats::from_per_op_ns(per_op_ns, batch_size)
}

fn format_us(ns: f64) -> String {
    format!("{:.3} us", ns / 1_000.0)
}

fn print_stats(name: &str, stats: &Stats, target: &str) {
    println!(
        "{name:<40} | samples={:<4}x{:<4} | median={:>10} | p95={:>10} | p99={:>10} | mean={:>10} | min={:>10} | target={target}",
        stats.samples,
        stats.batch_size,
        format_us(stats.median_ns),
        format_us(stats.p95_ns),
        format_us(stats.p99_ns),
        format_us(stats.mean_ns),
        format_us(stats.min_ns),
    );
}

fn bench_full_layout_1000_nodes() -> Stats {
    let fixture = BenchFixture::new("item-0");
    let warmup = 20;
    let iterations = 500;

    for _ in 0..warmup {
        let mut layout = fixture.build_synced_layout();
        layout.compute(VIEWPORT, &fixture.measurer);
        black_box(layout);
    }

    let mut per_op_ns = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let mut layout = fixture.build_synced_layout();
        let start = Instant::now();
        layout.compute(VIEWPORT, &fixture.measurer);
        let elapsed = start.elapsed();

        let root_rect = layout
            .geometry(fixture.root_id)
            .expect("root geometry")
            .rect;
        let leaf_rect = layout
            .geometry(fixture.target_leaf_id)
            .expect("target leaf geometry")
            .rect;
        assert_eq!(root_rect.width, VIEWPORT.width);
        assert_eq!(root_rect.height, VIEWPORT.height);
        assert!(leaf_rect.x > 0.0 && leaf_rect.y > 0.0);
        assert!(leaf_rect.width > 0.0 && leaf_rect.height > 0.0);

        black_box(layout);
        per_op_ns.push(elapsed.as_secs_f64() * 1_000_000_000.0);
    }

    Stats::from_per_op_ns(per_op_ns, 1)
}

fn bench_incremental_single_node_update_1000_nodes() -> Stats {
    let mut fixture = BenchFixture::new("item-0");
    let latest_changes = Rc::new(RefCell::new(WidgetChanges::default()));
    let sink = Rc::clone(&latest_changes);
    let _sub = fixture.rt.subscribe_changes(move |c| {
        *sink.borrow_mut() = c.clone();
    });

    let mut layout = fixture.build_synced_layout();
    layout.compute(VIEWPORT, &fixture.measurer);

    let mut tick = 0usize;
    let stats = measure_batched(5, 100, 20, || {
        tick += 1;
        fixture.label.set(label_for_tick(tick));
        fixture.rt.update();
        let changes = latest_changes.borrow().clone();
        let tree = fixture.rt.widget_tree().expect("mounted tree");
        layout.sync_changes(tree, &changes);
        layout.compute(VIEWPORT, &fixture.measurer);
        black_box(layout.geometry(fixture.target_leaf_id));
    });

    let expected_chars = label_for_tick(tick).chars().count() as f32;
    let expected_width = expected_chars * CHAR_WIDTH + CELL_PADDING * 2.0;
    let actual_width = layout
        .geometry(fixture.target_leaf_id)
        .expect("target leaf geometry")
        .rect
        .width;
    assert!((actual_width - expected_width).abs() < 1e-3);
    stats
}

fn bench_hit_test_1000_nodes() -> Stats {
    let fixture = BenchFixture::new("target");
    let tree = fixture.rt.widget_tree().expect("mounted tree");
    let mut layout = fixture.build_synced_layout();
    layout.compute(VIEWPORT, &fixture.measurer);

    let target_rect = layout
        .geometry(fixture.target_leaf_id)
        .expect("target leaf geometry")
        .rect;
    let hit_point = Point::new(
        target_rect.x + target_rect.width * 0.5,
        target_rect.y + target_rect.height * 0.5,
    );
    assert_eq!(
        layout.hit_test(tree, hit_point),
        Some(fixture.target_leaf_id)
    );

    let stats = measure_batched(10, 100, 500, || {
        black_box(layout.hit_test(tree, black_box(hit_point)));
    });
    assert_eq!(
        layout.hit_test(tree, hit_point),
        Some(fixture.target_leaf_id)
    );
    stats
}

fn main() {
    println!("=== Ironside POC-2 Layout Performance Baselines (1,000 Nodes) ===");
    let full_stats = bench_full_layout_1000_nodes();
    print_stats("full_layout_1000_nodes", &full_stats, "P99 < 1000 us");

    let inc_stats = bench_incremental_single_node_update_1000_nodes();
    print_stats(
        "incremental_single_update_1000_nodes",
        &inc_stats,
        "< 1000 us",
    );

    let hit_stats = bench_hit_test_1000_nodes();
    print_stats("hit_test_1000_nodes", &hit_stats, "< 100 us");
}
