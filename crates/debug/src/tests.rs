use std::cell::RefCell;
use std::rc::Rc;

use crate::{
    DEFAULT_CAPACITY, DebugEvent, DebugEventKind, DebugLayer, DebugRingBuffer, DebugSeverity,
    DebugSink, DebugValue, LayerMask, begin_frame, buffered_count, clear_sinks, current_frame_id,
    current_trace_id, debug_counter, debug_event, debug_span, debug_span_record, drain_events,
    dropped_count, enter_span, flush_to_sinks, parse_filter, push_counter, push_debug_event,
    push_event, register_sink, reset_dropped_count, set_layer_mask, set_ring_capacity,
    set_trace_id,
};

struct RecordingSink {
    collected: Rc<RefCell<Vec<DebugEvent>>>,
}

impl DebugSink for RecordingSink {
    fn on_events(&mut self, events: &[DebugEvent]) {
        self.collected.borrow_mut().extend_from_slice(events);
    }
}

fn reset_thread_state() {
    clear_sinks();
    let _ = drain_events();
    set_ring_capacity(DEFAULT_CAPACITY);
    set_layer_mask(LayerMask::ALL);
    reset_dropped_count();
    crate::pipeline::ring::reset_context_for_tests();
}

#[test]
fn parse_filter_handles_boolean_all_and_layer_lists() {
    assert_eq!(parse_filter(""), LayerMask::NONE);
    assert_eq!(parse_filter("0"), LayerMask::NONE);
    assert_eq!(parse_filter("false"), LayerMask::NONE);
    assert_eq!(parse_filter("off"), LayerMask::NONE);
    assert_eq!(parse_filter("none"), LayerMask::NONE);

    assert_eq!(parse_filter("1"), LayerMask::ALL);
    assert_eq!(parse_filter("true"), LayerMask::ALL);
    assert_eq!(parse_filter("all"), LayerMask::ALL);
    assert_eq!(parse_filter("*"), LayerMask::ALL);

    let layout_render = parse_filter("layout,render");
    assert!(layout_render.contains(DebugLayer::Layout));
    assert!(layout_render.contains(DebugLayer::Render));
    assert!(!layout_render.contains(DebugLayer::Reactivity));
    assert!(!layout_render.contains(DebugLayer::Kernel));

    let mixed = parse_filter("  Kernel ; WIDGET  unknown_layer  plugins ");
    assert!(mixed.contains(DebugLayer::Kernel));
    assert!(mixed.contains(DebugLayer::Widget));
    assert!(mixed.contains(DebugLayer::Plugin));
    assert!(!mixed.contains(DebugLayer::Layout));
}

#[test]
fn ring_buffer_drops_oldest_and_counts_overflows() {
    let mut ring = DebugRingBuffer::with_capacity(3);
    assert_eq!(ring.capacity(), 3);
    assert!(ring.is_empty());

    for i in 1..=5u64 {
        ring.push(DebugEvent::new(
            0,
            i * 10,
            DebugLayer::Layout,
            DebugEventKind::LayoutPass,
            format!("node-{i}"),
            "pass",
            Some(i),
        ));
    }

    assert_eq!(ring.len(), 3);
    assert_eq!(ring.dropped_count(), 2);

    let drained = ring.drain();
    assert!(ring.is_empty());
    assert_eq!(drained.len(), 3);
    let seqs: Vec<u64> = drained.iter().map(|e| e.seq).collect();
    assert_eq!(seqs, vec![3, 4, 5]);
    let targets: Vec<&str> = drained.iter().map(|e| e.target.as_str()).collect();
    assert_eq!(targets, vec!["node-3", "node-4", "node-5"]);
}

#[test]
fn thread_local_overflow_filtering_and_sink_flushing() {
    reset_thread_state();
    set_ring_capacity(2);
    set_layer_mask(parse_filter("layout,render"));

    // Filtered-out layer is ignored.
    push_event(
        DebugLayer::Reactivity,
        DebugEventKind::SignalWrite,
        "sig-1",
        "ignored",
        None,
    );
    assert_eq!(buffered_count(), 0);

    // Push 3 enabled events into capacity-2 ring -> 1 dropped.
    push_event(
        DebugLayer::Layout,
        DebugEventKind::LayoutPass,
        "box-1",
        "first",
        Some(10),
    );
    push_event(
        DebugLayer::Render,
        DebugEventKind::FrameTiming,
        "frame-1",
        "second",
        Some(20),
    );
    push_event(
        DebugLayer::Layout,
        DebugEventKind::HitTest,
        "btn-ok",
        "third",
        None,
    );

    assert_eq!(buffered_count(), 2);
    assert_eq!(dropped_count(), 1);

    let captured = Rc::new(RefCell::new(Vec::new()));
    register_sink(Box::new(RecordingSink {
        collected: Rc::clone(&captured),
    }));

    let flushed = flush_to_sinks();
    assert_eq!(flushed, 2);
    assert_eq!(buffered_count(), 0);
    assert_eq!(flush_to_sinks(), 0);

    let events = captured.borrow();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].target, "frame-1");
    assert_eq!(events[0].duration_us, Some(20));
    assert_eq!(events[1].target, "btn-ok");
    assert_eq!(events[1].duration_us, None);

    reset_thread_state();
}

#[test]
fn sink_reentrant_push_does_not_panic() {
    struct ReentrantSink;
    impl DebugSink for ReentrantSink {
        fn on_events(&mut self, _events: &[DebugEvent]) {
            push_event(
                DebugLayer::Core,
                DebugEventKind::Custom,
                "reentrant",
                "pushed during flush",
                None,
            );
        }
    }

    reset_thread_state();
    register_sink(Box::new(ReentrantSink));
    push_event(
        DebugLayer::Core,
        DebugEventKind::Custom,
        "initial",
        "trigger",
        None,
    );

    assert_eq!(flush_to_sinks(), 1);
    let follow_up = drain_events();
    assert_eq!(follow_up.len(), 1);
    assert_eq!(follow_up[0].target, "reentrant");

    reset_thread_state();
}

#[cfg(not(all(feature = "debug", debug_assertions)))]
#[test]
fn macro_does_not_evaluate_arguments_when_disabled() {
    let evaluated = std::cell::Cell::new(false);
    let _fail = || -> &str {
        evaluated.set(true);
        panic!("debug macro argument MUST NOT be evaluated when disabled")
    };

    debug_event!(
        DebugLayer::Reactivity,
        DebugEventKind::SignalWrite,
        _fail(),
        "never"
    );
    debug_event!(
        DebugLayer::Render,
        DebugEventKind::FrameTiming,
        _fail(),
        "never",
        123u64
    );
    debug_event!(DebugLayer::Layout, DebugEventKind::HitTest, "t", "d"; "x" => _fail());
    let span = debug_span!(DebugLayer::Engine, DebugEventKind::Span, _fail(), "d"; "k" => 1usize);
    assert!(span.is_none());
    debug_span_record!(span; "k" => _fail());
    debug_counter!(DebugLayer::Scene, _fail(), 1.0);

    assert!(!evaluated.get());
}

#[test]
fn severity_value_conversions_kinds_and_event_builders() {
    assert_eq!(DebugSeverity::default(), DebugSeverity::Debug);
    for (sev, name) in [
        (DebugSeverity::Trace, "trace"),
        (DebugSeverity::Debug, "debug"),
        (DebugSeverity::Info, "info"),
        (DebugSeverity::Warn, "warn"),
        (DebugSeverity::Error, "error"),
    ] {
        assert_eq!(sev.as_str(), name);
        assert_eq!(DebugSeverity::parse_name(name), Some(sev));
    }

    for (kind, name) in [
        (DebugEventKind::Span, "span"),
        (DebugEventKind::Counter, "counter"),
        (DebugEventKind::Anomaly, "anomaly"),
    ] {
        assert_eq!(kind.as_str(), name);
        assert_eq!(DebugEventKind::parse_name(name), Some(kind));
    }

    assert_eq!(DebugValue::from(true), DebugValue::Bool(true));
    assert_eq!(DebugValue::from(-42i64), DebugValue::Int(-42));
    assert_eq!(DebugValue::from(-7i32), DebugValue::Int(-7));
    assert_eq!(DebugValue::from(99u64), DebugValue::Int(99));
    assert_eq!(DebugValue::from(12u32), DebugValue::Int(12));
    assert_eq!(DebugValue::from(8usize), DebugValue::Int(8));
    assert_eq!(DebugValue::from(3.5f64), DebugValue::Float(3.5));
    assert_eq!(DebugValue::from(2.5f32), DebugValue::Float(2.5));
    assert_eq!(DebugValue::from("abc"), DebugValue::Text("abc".into()));
    assert_eq!(
        DebugValue::from(String::from("xyz")),
        DebugValue::Text("xyz".into())
    );

    let ev = DebugEvent::new(
        7,
        100,
        DebugLayer::Kernel,
        DebugEventKind::Anomaly,
        "k",
        "slow",
        Some(900),
    )
    .with_severity(DebugSeverity::Warn)
    .with_frame_id(5)
    .with_span_ids(Some(11), Some(3))
    .with_trace_id("4bf92f3577b34da6a3ce929d0e0e4736")
    .with_field("latency_ms", 12.5f64);

    assert_eq!(ev.severity, DebugSeverity::Warn);
    assert_eq!(ev.frame_id, 5);
    assert_eq!(ev.span_id, Some(11));
    assert_eq!(ev.parent_span_id, Some(3));
    assert_eq!(
        ev.trace_id.as_deref(),
        Some("4bf92f3577b34da6a3ce929d0e0e4736")
    );
    assert_eq!(
        ev.fields,
        vec![("latency_ms".into(), DebugValue::Float(12.5))]
    );
}

#[test]
fn nested_raii_spans_frame_tagging_trace_correlation_and_counters() {
    reset_thread_state();
    assert_eq!(current_frame_id(), 0);
    assert_eq!(begin_frame(), 1);
    assert_eq!(current_frame_id(), 1);

    let trace_id = "4bf92f3577b34da6a3ce929d0e0e4736";
    set_trace_id(Some(trace_id.into()));
    assert_eq!(current_trace_id().as_deref(), Some(trace_id));

    let (outer_id, inner_id);
    {
        let outer = enter_span(
            DebugLayer::Engine,
            DebugEventKind::Span,
            "ui.runtime.update",
            "outer",
            vec![("pass".into(), DebugValue::from(1usize))],
        )
        .expect("outer span");
        outer_id = outer.span_id();
        assert_eq!(outer.parent_span_id(), None);

        {
            let inner = enter_span(
                DebugLayer::Layout,
                DebugEventKind::LayoutPass,
                "ui.layout.compute",
                "inner",
                vec![("layout.nodes".into(), DebugValue::from(42usize))],
            )
            .expect("inner span");
            inner_id = inner.span_id();
            assert_ne!(inner_id, outer_id);
            assert_eq!(inner.parent_span_id(), Some(outer_id));

            push_event(
                DebugLayer::Layout,
                DebugEventKind::HitTest,
                "ui.layout.hit_test",
                "leaf",
                None,
            );
            push_counter(DebugLayer::Layout, "ui.layout.nodes", 42.0);
            inner.record_field("layout.nodes", 64usize);
        }

        set_layer_mask(parse_filter("engine,layout"));
        assert!(
            enter_span(
                DebugLayer::Render,
                DebugEventKind::FrameTiming,
                "skip",
                "masked",
                Vec::new()
            )
            .is_none()
        );
        set_layer_mask(LayerMask::ALL);
    }

    push_debug_event(
        DebugEvent::new(
            0,
            0,
            DebugLayer::Kernel,
            DebugEventKind::KernelAction,
            "explicit",
            "ov",
            None,
        )
        .with_frame_id(99)
        .with_trace_id("custom-trace"),
    );

    let events = drain_events();
    assert_eq!(events.len(), 5);
    assert_eq!(
        (
            events[0].frame_id,
            events[0].span_id,
            events[0].parent_span_id
        ),
        (1, None, Some(inner_id))
    );
    assert_eq!(events[0].trace_id.as_deref(), Some(trace_id));

    assert_eq!(events[1].kind, DebugEventKind::Counter);
    assert_eq!(events[1].parent_span_id, Some(inner_id));
    assert_eq!(
        events[1].fields,
        vec![("value".into(), DebugValue::Float(42.0))]
    );

    assert_eq!(
        (
            events[2].span_id,
            events[2].parent_span_id,
            events[2].frame_id
        ),
        (Some(inner_id), Some(outer_id), 1)
    );
    assert!(events[2].duration_us.is_some());
    assert_eq!(events[2].trace_id.as_deref(), Some(trace_id));
    assert_eq!(
        events[2].fields,
        vec![("layout.nodes".into(), DebugValue::Int(64))]
    );

    assert_eq!(
        (events[3].span_id, events[3].parent_span_id),
        (Some(outer_id), None)
    );
    assert!(events[3].duration_us.is_some());

    assert_eq!((events[4].parent_span_id, events[4].frame_id), (None, 99));
    assert_eq!(events[4].trace_id.as_deref(), Some("custom-trace"));

    reset_thread_state();
}

#[cfg(all(feature = "debug", debug_assertions))]
#[test]
fn macro_records_events_spans_fields_and_counters_when_enabled() {
    reset_thread_state();
    set_layer_mask(parse_filter("layout,scene"));
    assert_eq!(begin_frame(), 1);

    let mut skipped_eval = false;
    debug_event!(
        DebugLayer::Render,
        DebugEventKind::FrameTiming,
        {
            skipped_eval = true;
            "s"
        },
        "m",
        50u64
    );
    assert!(
        debug_span!(
            DebugLayer::Render,
            DebugEventKind::Span,
            {
                skipped_eval = true;
                "s"
            },
            "m"
        )
        .is_none()
    );
    debug_counter!(
        DebugLayer::Render,
        {
            skipped_eval = true;
            "s"
        },
        1.0
    );
    assert!(!skipped_eval);

    {
        let span = debug_span!(
            DebugLayer::Scene,
            DebugEventKind::FrameTiming,
            "ui.scene.build",
            "build";
            "scene.draw_calls" => 0usize,
            "scene.overlays" => 1usize,
        );
        debug_event!(
            DebugLayer::Layout,
            DebugEventKind::HitTest,
            "ui.layout.hit_test",
            "hit";
            "pointer.x" => 12.5f32,
            "hit.widget_id" => 7u64,
        );
        debug_span_record!(span; "scene.draw_calls" => 9usize);
        debug_counter!(DebugLayer::Scene, "scene.draw_calls", 9.0);
    }

    let events = drain_events();
    assert_eq!(events.len(), 3);
    assert_eq!(
        events[0].fields,
        vec![
            ("pointer.x".into(), DebugValue::Float(12.5)),
            ("hit.widget_id".into(), DebugValue::Int(7))
        ]
    );
    assert_eq!(events[1].kind, DebugEventKind::Counter);
    assert_eq!(
        events[1].fields,
        vec![("value".into(), DebugValue::Float(9.0))]
    );

    let scene_span = &events[2];
    assert_eq!(scene_span.target, "ui.scene.build");
    assert!(scene_span.span_id.is_some() && scene_span.duration_us.is_some());
    assert_eq!(events[0].parent_span_id, scene_span.span_id);
    assert_eq!(events[1].parent_span_id, scene_span.span_id);
    assert_eq!(
        scene_span.fields,
        vec![
            ("scene.draw_calls".into(), DebugValue::Int(9)),
            ("scene.overlays".into(), DebugValue::Int(1))
        ]
    );

    reset_thread_state();
}
