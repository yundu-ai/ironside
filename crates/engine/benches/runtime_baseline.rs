use std::cell::Cell;
use std::hint::black_box;
use std::rc::Rc;
use std::time::{Duration, Instant};

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::widget::WidgetKind;
use ironside_engine::runtime::{Event, EventPropagation, PointerButton, PointerEvent, Runtime};
use ironside_reactivity::{Signal, signal};

const LEAF_COUNT: usize = 99;
const TOTAL_WIDGETS: usize = LEAF_COUNT + 1;
const TARGET_INDEX: usize = 49;
const BUBBLE_DEPTH: usize = 5;

struct ReactiveLeaf {
    index: usize,
    value: Signal<usize>,
}

impl Component for ReactiveLeaf {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::text(format!("leaf-{}:{}", self.index, self.value.get()))
    }
}

struct HundredWidgetRoot {
    signals: Vec<Signal<usize>>,
}

impl Component for HundredWidgetRoot {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        // 1 root Container + 99 reactive child Component widgets = 100 widgets.
        let children = self
            .signals
            .iter()
            .enumerate()
            .map(|(index, sig)| {
                WidgetNode::keyed_component(
                    format!("item-{index}"),
                    ReactiveLeaf {
                        index,
                        value: sig.clone(),
                    },
                )
            })
            .collect();
        WidgetNode::container(children)
    }
}

struct EventBubbleNode {
    depth_remaining: usize,
    hits: Rc<Cell<usize>>,
    extra_leaves: usize,
}

impl Component for EventBubbleNode {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let hits = Rc::clone(&self.hits);
        ctx.on_event(move |_event| {
            hits.set(hits.get() + 1);
            EventPropagation::Continue
        });

        if self.depth_remaining == 0 {
            WidgetNode::text("event-target")
        } else {
            let mut children = Vec::with_capacity(self.extra_leaves + 1);
            for i in 0..self.extra_leaves {
                children.push(WidgetNode::text(format!("sibling-{i}")));
            }
            children.push(WidgetNode::component(EventBubbleNode {
                depth_remaining: self.depth_remaining - 1,
                hits: Rc::clone(&self.hits),
                extra_leaves: 0,
            }));
            WidgetNode::container(children)
        }
    }
}

struct Stats {
    samples: usize,
    batch_size: usize,
    mean_ns: f64,
    median_ns: f64,
    p95_ns: f64,
    min_ns: f64,
}

impl Stats {
    fn from_per_op_ns(mut per_op_ns: Vec<f64>, batch_size: usize) -> Self {
        per_op_ns.sort_by(f64::total_cmp);
        let samples = per_op_ns.len();
        let mean_ns = per_op_ns.iter().sum::<f64>() / (samples as f64);
        let median_ns = per_op_ns[samples / 2];
        let p95_ns = per_op_ns[(samples * 95) / 100];
        let min_ns = per_op_ns[0];
        Self {
            samples,
            batch_size,
            mean_ns,
            median_ns,
            p95_ns,
            min_ns,
        }
    }
}

fn measure_with_setup<S, O>(
    warmup: usize,
    iterations: usize,
    mut setup: impl FnMut() -> S,
    mut op: impl FnMut(S) -> O,
    mut verify: impl FnMut(&O),
) -> Stats {
    for _ in 0..warmup {
        let input = setup();
        let out = op(input);
        verify(&out);
        black_box(out);
    }

    let mut per_op_ns = Vec::with_capacity(iterations);
    for _ in 0..iterations {
        let input = setup();
        let start = Instant::now();
        let out = op(input);
        let elapsed = start.elapsed();
        verify(&out);
        black_box(out);
        per_op_ns.push(elapsed.as_secs_f64() * 1_000_000_000.0);
    }

    Stats::from_per_op_ns(per_op_ns, 1)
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
        "{name:<36} | samples={:<4}x{:<4} | median={:>10} | p95={:>10} | mean={:>10} | min={:>10} | target={target}",
        stats.samples,
        stats.batch_size,
        format_us(stats.median_ns),
        format_us(stats.p95_ns),
        format_us(stats.mean_ns),
        format_us(stats.min_ns),
    );
}

fn bench_mount_100_widgets() -> Stats {
    let signals: Vec<Signal<usize>> = (0..LEAF_COUNT).map(signal).collect();
    measure_with_setup(
        50,
        1_000,
        || {
            (
                Runtime::new(),
                HundredWidgetRoot {
                    signals: signals.clone(),
                },
            )
        },
        |(mut rt, root)| {
            let root_id = rt.mount(root);
            (rt, root_id)
        },
        |(rt, _root_id)| {
            assert_eq!(rt.widget_tree().expect("mounted tree").len(), TOTAL_WIDGETS);
        },
    )
}

fn bench_single_signal_update_100_widgets() -> Stats {
    let signals: Vec<Signal<usize>> = (0..LEAF_COUNT).map(signal).collect();
    let mut rt = Runtime::new();
    let root_id = rt.mount(HundredWidgetRoot {
        signals: signals.clone(),
    });
    assert_eq!(rt.widget_tree().unwrap().len(), TOTAL_WIDGETS);

    let target_child_id = rt.get_widget(root_id).unwrap().children()[TARGET_INDEX];
    let target_signal = signals[TARGET_INDEX].clone();
    let mut tick = 1usize;

    let stats = measure_batched(10, 100, 500, || {
        tick += 1;
        target_signal.set(tick);
        rt.update();
        black_box(rt.get_widget(target_child_id));
    });

    assert_eq!(
        rt.get_widget(target_child_id).unwrap().kind(),
        &WidgetKind::Text(format!("leaf-{TARGET_INDEX}:{tick}"))
    );
    stats
}

fn bench_single_event_bubbling_dispatch() -> Stats {
    let hits = Rc::new(Cell::new(0));
    let mut rt = Runtime::new();
    // 5-level ancestor chain (root -> d3 -> d2 -> d1 -> leaf) embedded in a 100-widget tree.
    let root_id = rt.mount(EventBubbleNode {
        depth_remaining: BUBBLE_DEPTH - 1,
        hits: Rc::clone(&hits),
        extra_leaves: TOTAL_WIDGETS - BUBBLE_DEPTH,
    });
    assert_eq!(rt.widget_tree().unwrap().len(), TOTAL_WIDGETS);

    let mut target_id = root_id;
    while let Some(&last_child) = rt.get_widget(target_id).unwrap().children().last() {
        target_id = last_child;
    }

    let event = Event::Pointer(PointerEvent {
        widget_id: target_id,
        position: (12.0, 24.0),
        button: PointerButton::Left,
    });

    let warmup_batches = 10;
    let batches = 100;
    let batch_size = 2_000;
    let stats = measure_batched(warmup_batches, batches, batch_size, || {
        let res = rt.dispatch_event(black_box(event.clone()));
        assert!(res.is_ok());
        let _ = black_box(res);
    });

    assert_eq!(
        hits.get(),
        (warmup_batches + batches) * batch_size * BUBBLE_DEPTH
    );
    stats
}

fn main() {
    println!("=== Ironside POC-1 Runtime Performance Baselines ===");
    let mount_stats = bench_mount_100_widgets();
    print_stats("mount_100_widgets", &mount_stats, "< 1000 us");

    let update_stats = bench_single_signal_update_100_widgets();
    print_stats(
        "single_signal_update_100_widgets",
        &update_stats,
        "< 1000 us",
    );

    let dispatch_stats = bench_single_event_bubbling_dispatch();
    print_stats(
        "single_event_bubbling_dispatch",
        &dispatch_stats,
        "< 100 us",
    );
}
