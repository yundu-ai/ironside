//! WHATWG HTML §8.1.7 Event loops, §8.6 Timers, and §6.11 Drag-and-Drop
//! exercised against `ironside_reactivity` (`Signal`/`Memo`/`Effect`/`batch`/`Scope`/`untrack`),
//! `ironside_engine::runtime::{Runtime, UiProxy, ui_channel}`, and `LayoutTree`.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use ironside_core::component::{
    BuildContext, Component, DragEventKind, DragPayload, DropEffect, Event, EventPropagation,
    WidgetNode,
};
use ironside_core::geometry::Size;
use ironside_core::style::{FlexDirection, FlexLayout, LayoutMode, Style};
use ironside_engine::layout::{LayoutTree, MonospaceTextMeasurer};
use ironside_engine::runtime::{Runtime, ui_channel};
use ironside_reactivity::{Effect, Memo, Scope, Signal, batch, on_cleanup, signal, untrack};

/// WHATWG HTML §8.1.7 Event loops (microtask/reactive checkpoint):
/// `batch` coalesces multiple signal writes (including nested batches) into a single
/// glitch-free effect flush and diamond `Memo` evaluation.
#[test]
fn html_event_loop_reactive_batch_diamond_memo_and_untrack() {
    let base = signal(2_i32);
    let left = Memo::new(move || base.get() * 10);
    let right = Memo::new(move || base.get() + 1);
    let combined_evals = Rc::new(RefCell::new(Vec::<(i32, i32)>::new()));

    let log = combined_evals.clone();
    let _effect = Effect::new(move || {
        log.borrow_mut().push((left.get(), right.get()));
    });
    assert_eq!(*combined_evals.borrow(), vec![(20, 3)]);

    // Nested batch must defer effect flush until outermost batch exits; no intermediate glitch.
    batch(|| {
        base.set(5);
        batch(|| {
            base.set(7);
            base.set(10);
        });
        assert_eq!(combined_evals.borrow().len(), 1);
    });
    assert_eq!(*combined_evals.borrow(), vec![(20, 3), (100, 11)]);

    // `untrack` reads without registering a reactive dependency.
    let extra = signal(1_i32);
    let runs = Rc::new(RefCell::new(0usize));
    let r = runs.clone();
    let _eff2 = Effect::new(move || {
        let _ = base.get();
        let _ = untrack(|| extra.get());
        *r.borrow_mut() += 1;
    });
    assert_eq!(*runs.borrow(), 1);
    extra.set(99);
    assert_eq!(*runs.borrow(), 1, "untracked write must not re-run effect");
    base.set(11);
    assert_eq!(*runs.borrow(), 2);
}

/// WHATWG HTML §8.1.7 / cleanup lifecycle:
/// `Scope::dispose` runs registered `on_cleanup` callbacks and stops scoped effects.
#[test]
fn html_reactive_scope_disposal_runs_cleanups_and_detaches_effects() {
    let count = signal(0_i32);
    let events = Rc::new(RefCell::new(Vec::<String>::new()));

    let scope = Scope::new();
    let ev_eff = events.clone();
    let ev_c1 = events.clone();
    let ev_c2 = events.clone();
    scope.run(|| {
        on_cleanup(move || ev_c1.borrow_mut().push("cleanup-1".into()));
        on_cleanup(move || ev_c2.borrow_mut().push("cleanup-2".into()));
        let _eff = Effect::new(move || {
            ev_eff.borrow_mut().push(format!("eff:{}", count.get()));
        });
    });

    count.set(1);
    assert_eq!(*events.borrow(), vec!["eff:0", "eff:1"]);

    scope.dispose();
    // Subsequent signal writes must not invoke the disposed effect.
    count.set(2);
    let log = events.borrow();
    assert!(log.iter().any(|e| e == "cleanup-1"));
    assert!(log.iter().any(|e| e == "cleanup-2"));
    assert!(!log.iter().any(|e| e == "eff:2"));
}

struct CounterApp {
    value: Signal<i32>,
    builds: Rc<RefCell<usize>>,
}

impl Component for CounterApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        *self.builds.borrow_mut() += 1;
        WidgetNode::text(format!("val={}", self.value.get()))
    }
}

/// WHATWG HTML §8.1.7.3 Processing model (task queue -> batch flush -> single render):
/// `UiProxy::post` / `post_message` wakes the host and `UiTaskQueue::drain_into` executes
/// all queued tasks inside a single `batch` followed by a single `runtime.update()`.
#[test]
fn html_event_loop_ui_proxy_task_queue_wakes_and_single_update() {
    let value = signal(0_i32);
    let builds = Rc::new(RefCell::new(0usize));
    let mut rt = Runtime::new();
    rt.mount(CounterApp {
        value,
        builds: builds.clone(),
    });
    assert_eq!(*builds.borrow(), 1);

    let (proxy, queue) = ui_channel();
    let wakes = Arc::new(AtomicUsize::new(0));
    let w = Arc::clone(&wakes);
    proxy.set_wakeup(move || {
        w.fetch_add(1, Ordering::SeqCst);
    });

    assert!(!proxy.has_pending());
    assert!(!queue.has_pending());

    let shared = Arc::new(AtomicUsize::new(0));
    let s1 = Arc::clone(&shared);
    proxy.post(move |_rt| {
        s1.fetch_add(1, Ordering::SeqCst);
    });
    let s2 = Arc::clone(&shared);
    proxy.post_message(41_usize, move |msg, _rt| {
        s2.fetch_add(msg, Ordering::SeqCst);
    });

    assert!(proxy.has_pending());
    assert_eq!(wakes.load(Ordering::SeqCst), 2);

    // Mutate signal inside same turn, then drain queue: single update pass observes final state.
    let executed = queue.drain_into(&mut rt);
    assert_eq!(executed, 2);
    assert_eq!(shared.load(Ordering::SeqCst), 42);
    assert!(!queue.has_pending());

    // Clearing wakeup stops further notifications on subsequent posts.
    proxy.clear_wakeup();
    proxy.post(|_| {});
    assert_eq!(wakes.load(Ordering::SeqCst), 2);
    assert_eq!(queue.drain_into(&mut rt), 1);

    // Multiple signal updates inside batch trigger exactly one widget rebuild.
    batch(|| {
        value.set(10);
        value.set(20);
        value.set(30);
    });
    rt.update();
    assert_eq!(*builds.borrow(), 2);
}

/// WHATWG HTML §8.6 Timers:
/// Sans-I/O monotonic timer scheduling, FIFO ordering for identical deadlines,
/// cancellation before deadline, and monotonicity against backward clock values.
#[test]
fn html_timers_monotonic_fifo_cancellation_and_deadlines() {
    let mut rt = Runtime::new();
    let fired = Rc::new(RefCell::new(Vec::<&'static str>::new()));

    let f1 = fired.clone();
    rt.schedule_timer(Duration::from_millis(50), move || {
        f1.borrow_mut().push("t50-a");
    });
    let f2 = fired.clone();
    let cancelled = rt.schedule_timer(Duration::from_millis(50), move || {
        f2.borrow_mut().push("t50-cancelled");
    });
    let f3 = fired.clone();
    rt.schedule_timer(Duration::from_millis(50), move || {
        f3.borrow_mut().push("t50-b");
    });
    let f4 = fired.clone();
    rt.schedule_timer_at(Duration::from_millis(120), move || {
        f4.borrow_mut().push("t120");
    });

    assert!(rt.cancel_timer(cancelled));
    // Double cancel is a clean no-op returning false.
    assert!(!rt.cancel_timer(cancelled));

    assert_eq!(rt.advance_time(Duration::from_millis(49)), 0);
    assert!(fired.borrow().is_empty());

    assert_eq!(rt.advance_time(Duration::from_millis(50)), 2);
    assert_eq!(*fired.borrow(), vec!["t50-a", "t50-b"]);

    // Backward clock advance is ignored (monotonic clock invariant).
    let prev_ns = rt.now_ns();
    assert_eq!(rt.advance_to_ns(10_000_000), 0);
    assert_eq!(rt.now_ns(), prev_ns);

    assert_eq!(rt.advance_time(Duration::from_millis(150)), 1);
    assert_eq!(*fired.borrow(), vec!["t50-a", "t50-b", "t120"]);
}

struct DragBox {
    name: &'static str,
    accept_over: bool,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for DragBox {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let name = self.name;
        let accept_over = self.accept_over;
        let log = self.log.clone();
        ctx.on_event(move |ev| {
            if let Event::Drag(de) = ev {
                let tag = match &de.kind {
                    DragEventKind::Start { payload, .. } => {
                        format!("{name}:start:{}", payload.data)
                    }
                    DragEventKind::Enter { .. } => format!("{name}:enter"),
                    DragEventKind::Over { .. } => format!("{name}:over"),
                    DragEventKind::Leave => format!("{name}:leave"),
                    DragEventKind::Drop { payload, .. } => format!("{name}:drop:{}", payload.data),
                    DragEventKind::End { dropped } => format!("{name}:end:{dropped}"),
                };
                log.borrow_mut().push(tag);
                if matches!(de.kind, DragEventKind::Over { .. }) && accept_over {
                    return EventPropagation::PreventDefault;
                }
            }
            EventPropagation::Continue
        });
        WidgetNode::container(vec![]).with_style(Style {
            width: Some(100.0),
            height: Some(100.0),
            ..Style::empty()
        })
    }
}

struct DragBoard {
    accept_target: bool,
    log: Rc<RefCell<Vec<String>>>,
}

impl Component for DragBoard {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::component(DragBox {
                name: "src",
                accept_over: false,
                log: self.log.clone(),
            }),
            WidgetNode::component(DragBox {
                name: "dst",
                accept_over: self.accept_target,
                log: self.log.clone(),
            }),
        ])
        .with_style(Style {
            width: Some(200.0),
            height: Some(100.0),
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                ..FlexLayout::default()
            })),
            ..Style::empty()
        })
    }
}

/// WHATWG HTML §6.11 Drag-and-Drop:
/// Verifies `start_drag` -> `update_drag` (`Enter`/`Over`/`Leave`) -> `set_drag_drop_effect` ->
/// `finish_drag` (`Drop` + `End { dropped: true }`), `DropEffect::None` rejection, and `cancel_drag`.
#[test]
fn html_drag_and_drop_lifecycle_drop_effect_and_cancel() {
    let log = Rc::new(RefCell::new(Vec::<String>::new()));
    let mut rt = Runtime::new();
    rt.mount(DragBoard {
        accept_target: true,
        log: log.clone(),
    });
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(200.0, 100.0), &MonospaceTextMeasurer::new());

    let children = rt.widget_tree().unwrap().root().children().to_vec();
    let (src_id, dst_id) = (children[0], children[1]);

    // 1. Accepted drag-and-drop with DropEffect::Move.
    rt.start_drag(src_id, DragPayload::text("item-1"), (20.0, 20.0))
        .unwrap();
    assert_eq!(rt.drag_drop_effect(), DropEffect::Copy);
    rt.set_drag_drop_effect(DropEffect::Move);
    assert_eq!(rt.drag_drop_effect(), DropEffect::Move);

    assert_eq!(
        rt.update_drag(&layout, (150.0, 50.0)).unwrap(),
        Some(dst_id)
    );
    assert!(rt.finish_drag(&layout, (150.0, 50.0)).unwrap());
    assert!(rt.active_drag().is_none());
    assert_eq!(
        *log.borrow(),
        vec![
            "src:start:item-1",
            "dst:enter",
            "dst:over",
            "dst:drop:item-1",
            "src:end:true",
        ]
    );

    // 2. DropEffect::None rejects drop and dispatches Leave + End { dropped: false }.
    log.borrow_mut().clear();
    rt.start_drag(src_id, DragPayload::text("item-2"), (20.0, 20.0))
        .unwrap();
    rt.update_drag(&layout, (150.0, 50.0)).unwrap();
    rt.set_drag_drop_effect(DropEffect::None);
    assert!(!rt.finish_drag(&layout, (150.0, 50.0)).unwrap());
    assert_eq!(
        *log.borrow(),
        vec![
            "src:start:item-2",
            "dst:enter",
            "dst:over",
            "dst:leave",
            "src:end:false",
        ]
    );

    // 3. Explicit cancel_drag dispatches Leave to hovered target and End { dropped: false }.
    log.borrow_mut().clear();
    rt.start_drag(src_id, DragPayload::text("item-3"), (20.0, 20.0))
        .unwrap();
    rt.update_drag(&layout, (150.0, 50.0)).unwrap();
    rt.cancel_drag().unwrap();
    assert_eq!(rt.drag_drop_effect(), DropEffect::None);
    assert_eq!(
        *log.borrow(),
        vec![
            "src:start:item-3",
            "dst:enter",
            "dst:over",
            "dst:leave",
            "src:end:false",
        ]
    );
}
