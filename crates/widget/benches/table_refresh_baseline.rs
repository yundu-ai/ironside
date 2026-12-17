//! Baseline benchmark: 1,000-row virtualized task table refreshing every row's speed and progress
//! at 1 Hz (issue 38).
//!
//! Run with:
//! `cargo bench -p ironside-widget --bench table_refresh_baseline --locked`

#![allow(clippy::disallowed_methods)]

use std::rc::Rc;
use std::time::Instant;

use ironside_core::component::{BuildContext, WidgetNode};
use ironside_core::geometry::Size;
use ironside_core::style::{Color, FlexDirection, FlexLayout, LayoutMode, Style};
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::runtime::Runtime;
use ironside_reactivity::Signal;
use ironside_widget::{VirtualList, VirtualListSource};

struct RowTelemetry {
    speed_kbps: Signal<u32>,
    progress_pct: Signal<u8>,
}

struct ThousandTaskSource {
    rows: Vec<RowTelemetry>,
}

impl ThousandTaskSource {
    fn new(count: usize) -> Self {
        let mut rows = Vec::with_capacity(count);
        for i in 0..count {
            rows.push(RowTelemetry {
                speed_kbps: Signal::new((i as u32 % 500) + 100),
                progress_pct: Signal::new((i % 100) as u8),
            });
        }
        Self { rows }
    }
}

impl VirtualListSource for ThousandTaskSource {
    fn len(&self) -> usize {
        self.rows.len()
    }

    fn row_key(&self, index: usize) -> String {
        format!("task-{index:04}")
    }

    fn build_row(&self, index: usize, _ctx: &mut BuildContext) -> WidgetNode {
        let speed = self.rows[index].speed_kbps.get();
        let pct = self.rows[index].progress_pct.get();
        WidgetNode::container(vec![
            WidgetNode::text(format!("archive_{index:04}.tar.zst")).with_style(Style {
                width: Some(220.0),
                color: Some(Color::white()),
                ..Style::empty()
            }),
            WidgetNode::text(format!("{speed} KB/s")).with_style(Style {
                width: Some(100.0),
                color: Some(Color::rgb(148, 163, 184)),
                ..Style::empty()
            }),
            WidgetNode::text(format!("{pct}%")).with_style(Style {
                width: Some(60.0),
                color: Some(Color::rgb(59, 130, 246)),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                gap: 8.0,
                ..FlexLayout::default()
            })),
            ..Style::default()
        })
    }
}

fn main() {
    const ROW_COUNT: usize = 1_000;
    const ITERS: usize = 60;

    let source = Rc::new(ThousandTaskSource::new(ROW_COUNT));
    let scroll_y = Signal::new(0.0_f32);
    let mut rt = Runtime::new();
    rt.mount(
        VirtualList::new(Rc::clone(&source), 28.0, 560.0, scroll_y)
            .width(420.0)
            .overscan(2),
    );

    let mut layout = LayoutTree::new();
    let measurer = MonospaceTextMeasurer::default();
    let viewport = Constraints::tight(Size::new(420.0, 560.0));
    layout.sync_widget_tree(rt.widget_tree().expect("mounted tree"));
    layout.compute(viewport, &measurer);

    // Warm up 5 ticks before measuring.
    for tick in 0..5u32 {
        for (i, row) in source.rows.iter().enumerate() {
            row.speed_kbps.set(((i as u32 + tick) % 900) + 100);
            row.progress_pct.set(((i as u32 + tick) % 101) as u8);
        }
        rt.update();
        let tree = rt.widget_tree().expect("tree");
        layout.sync_widget_tree(tree);
        layout.compute(viewport, &measurer);
        let _ = SceneBuilder::build_for_runtime(&rt, &layout);
    }

    let start = Instant::now();
    let mut draw_call_count = 0usize;
    for tick in 0..ITERS as u32 {
        for (i, row) in source.rows.iter().enumerate() {
            row.speed_kbps.set(((i as u32 + tick * 7) % 1200) + 50);
            row.progress_pct.set(((i as u32 + tick) % 101) as u8);
        }
        rt.update();
        let tree = rt.widget_tree().expect("tree");
        layout.sync_widget_tree(tree);
        layout.compute(viewport, &measurer);
        let scene = SceneBuilder::build_for_runtime(&rt, &layout).expect("scene");
        draw_call_count = scene.draw_calls.len();
    }
    let elapsed = start.elapsed();
    let per_tick_us = elapsed.as_secs_f64() * 1_000_000.0 / (ITERS as f64);
    let cpu_pct_at_1hz = (per_tick_us / 1_000_000.0) * 100.0;

    println!(
        "table_refresh_baseline (rows={ROW_COUNT}, iters={ITERS}): avg={per_tick_us:.1} us/tick, \
         cpu_at_1hz={cpu_pct_at_1hz:.4}%, draw_calls={draw_call_count}"
    );
}
