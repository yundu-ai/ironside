//! Active WHATWG Console conformance tests backed by shipped `ironside_debug` and
//! `ironside_devtools` production APIs.

use std::sync::{Arc, Mutex};

use ironside_debug::{
    DebugEvent, DebugEventKind, DebugLayer, DebugRingBuffer, DebugSeverity, DebugSink, DebugValue,
    LayerMask, begin_frame, buffered_count, clear_sinks, current_frame_id, current_trace_id,
    drain_events, dropped_count, enter_span, flush_to_sinks, is_layer_enabled, layer_mask,
    monotonic_micros, parse_filter, push_counter, push_debug_event, push_event,
    push_event_with_fields, register_sink, reset_dropped_count, set_layer_mask, set_ring_capacity,
    set_trace_id,
};
use ironside_devtools::{
    ConsoleLogDto, ConsolePanelDto, DEVTOOLS_PANELS, TerminalPrettySink, TraceRecord,
    TraceRecorder, collect_live_devtools_snapshot, debug_value_to_json, format_debug_event,
    read_trace_ndjson, write_trace_ndjson,
};

/// `DebugSeverity` ordering (`Trace < Debug < Info < Warn < Error`), canonical labels,
/// and case-insensitive parsing (including `"warning"` alias).
#[test]
fn console_debug_severity_levels_and_parsing() {
    let ordered = [
        (DebugSeverity::Trace, "trace"),
        (DebugSeverity::Debug, "debug"),
        (DebugSeverity::Info, "info"),
        (DebugSeverity::Warn, "warn"),
        (DebugSeverity::Error, "error"),
    ];
    for window in ordered.windows(2) {
        assert!(window[0].0 < window[1].0);
    }
    for (sev, label) in ordered {
        assert_eq!(sev.as_str(), label);
        assert_eq!(sev.to_string(), label);
        assert_eq!(DebugSeverity::parse_name(label), Some(sev));
        assert_eq!(DebugSeverity::parse_name(&label.to_uppercase()), Some(sev));
    }
    assert_eq!(
        DebugSeverity::parse_name("  WARNING  "),
        Some(DebugSeverity::Warn)
    );
    assert_eq!(DebugSeverity::parse_name("fatal"), None);
    assert_eq!(DebugSeverity::default(), DebugSeverity::Debug);
}

/// `DebugLayer` 11-layer bitmask algebra and `parse_filter` WPT-style table tests.
#[test]
fn console_debug_layer_masks_and_filter_parsing() {
    assert_eq!(DebugLayer::ALL.len(), 11);
    let mut union_all = LayerMask::NONE;
    for layer in DebugLayer::ALL {
        assert_eq!(DebugLayer::parse_name(layer.as_str()), Some(layer));
        assert!(LayerMask::ALL.contains(layer));
        assert!(!LayerMask::NONE.contains(layer));
        let single = LayerMask::from_layer(layer);
        assert!(!single.is_empty());
        assert!(single.contains(layer));
        union_all |= single;
    }
    assert_eq!(union_all, LayerMask::ALL);
    assert_eq!(DebugLayer::parse_name("plugins"), Some(DebugLayer::Plugin));
    assert_eq!(DebugLayer::parse_name("unknown"), None);

    let filter_cases: &[(&str, LayerMask)] = &[
        ("", LayerMask::NONE),
        ("0", LayerMask::NONE),
        ("false", LayerMask::NONE),
        ("off", LayerMask::NONE),
        ("none", LayerMask::NONE),
        ("1", LayerMask::ALL),
        ("true", LayerMask::ALL),
        ("on", LayerMask::ALL),
        ("all", LayerMask::ALL),
        ("*", LayerMask::ALL),
        (
            "layout,render",
            LayerMask::from_layer(DebugLayer::Layout) | LayerMask::from_layer(DebugLayer::Render),
        ),
        (
            " kernel ; widget \t plugins , invalid_token ",
            LayerMask::from_layer(DebugLayer::Kernel)
                .with(DebugLayer::Widget)
                .with(DebugLayer::Plugin),
        ),
        ("layout,*", LayerMask::ALL),
    ];
    for &(spec, expected) in filter_cases {
        assert_eq!(parse_filter(spec), expected, "parse_filter({spec:?})");
    }
}

/// `DebugEventKind`, `DebugValue` typed fields, and `DebugEvent` builder metadata preservation.
#[test]
fn console_debug_event_kind_values_and_builder() {
    let kinds = [
        (DebugEventKind::SignalWrite, "signal_write"),
        (DebugEventKind::EffectRun, "effect_run"),
        (DebugEventKind::WidgetRebuild, "widget_rebuild"),
        (DebugEventKind::LayoutPass, "layout_pass"),
        (DebugEventKind::HitTest, "hit_test"),
        (DebugEventKind::FrameTiming, "frame_timing"),
        (DebugEventKind::KernelAction, "kernel_action"),
        (DebugEventKind::Custom, "custom"),
        (DebugEventKind::Span, "span"),
        (DebugEventKind::Counter, "counter"),
        (DebugEventKind::Anomaly, "anomaly"),
    ];
    for (kind, name) in kinds {
        assert_eq!(kind.as_str(), name);
        assert_eq!(kind.to_string(), name);
        assert_eq!(DebugEventKind::parse_name(name), Some(kind));
    }

    let event = DebugEvent::new(
        7,
        12_345,
        DebugLayer::Widget,
        DebugEventKind::Custom,
        "console.test",
        "structured payload",
        Some(42),
    )
    .with_severity(DebugSeverity::Warn)
    .with_frame_id(99)
    .with_trace_id("4bf92f3577b34da6a3ce929d0e0e4736")
    .with_span_ids(Some(10), Some(5))
    .with_field("ok", true)
    .with_field("count", 42_i32)
    .with_field("ratio", 0.5_f64)
    .with_field("tag", "alpha");

    assert_eq!(event.severity, DebugSeverity::Warn);
    assert_eq!(event.frame_id, 99);
    assert_eq!(event.span_id, Some(10));
    assert_eq!(event.parent_span_id, Some(5));
    assert_eq!(
        event.trace_id.as_deref(),
        Some("4bf92f3577b34da6a3ce929d0e0e4736")
    );
    assert_eq!(event.fields.len(), 4);
    assert_eq!(event.fields[0].1.to_string(), "true");
    assert_eq!(event.fields[1].1.to_string(), "42");
    assert_eq!(event.fields[3].1.to_string(), "alpha");

    // Non-finite floats serialize safely to JSON null via `debug_value_to_json`.
    assert_eq!(
        debug_value_to_json(&DebugValue::Float(f64::NAN)),
        serde_json::Value::Null
    );
    assert_eq!(
        debug_value_to_json(&DebugValue::Bool(true)),
        serde_json::Value::Bool(true)
    );
}

/// `DebugRingBuffer` bounded FIFO drop-oldest overflow, capacity clamping (`0 -> 1`),
/// dynamic shrink eviction, and monotonic sequence assignment.
#[test]
fn console_ring_buffer_bounded_fifo_and_drop_accounting() {
    let clamped = DebugRingBuffer::with_capacity(0);
    assert_eq!(clamped.capacity(), 1);
    assert!(clamped.is_empty());

    let mut ring = DebugRingBuffer::with_capacity(3);
    for i in 0..5 {
        ring.push(DebugEvent::new(
            0,
            (i + 1) * 100,
            DebugLayer::Core,
            DebugEventKind::Custom,
            "ring.test",
            format!("msg-{i}"),
            None,
        ));
    }
    assert_eq!(ring.len(), 3);
    assert_eq!(ring.dropped_count(), 2);

    // Shrinking capacity evicts oldest buffered events and increments dropped_count.
    ring.set_capacity(2);
    assert_eq!(ring.len(), 2);
    assert_eq!(ring.dropped_count(), 3);

    let drained = ring.drain();
    assert!(ring.is_empty());
    let seqs: Vec<u64> = drained.iter().map(|e| e.seq).collect();
    let details: Vec<&str> = drained.iter().map(|e| e.detail.as_str()).collect();
    assert_eq!(seqs, vec![4, 5]);
    assert_eq!(details, vec!["msg-3", "msg-4"]);

    ring.reset_dropped_count();
    assert_eq!(ring.dropped_count(), 0);
}

struct CollectingSink {
    batches: Arc<Mutex<Vec<Vec<DebugEvent>>>>,
}

impl DebugSink for CollectingSink {
    fn on_events(&mut self, events: &[DebugEvent]) {
        self.batches.lock().expect("lock").push(events.to_vec());
    }
}

/// Thread-local `ironside_debug` pipeline (isolated on a fresh OS thread):
/// layer filtering, frame/trace/span hierarchy correlation, counter emission, and `DebugSink` flush.
#[test]
fn console_thread_local_debug_pipeline_spans_trace_and_sinks() {
    let handle = std::thread::spawn(|| {
        set_ring_capacity(16);
        reset_dropped_count();
        set_layer_mask(LayerMask::from_layer(DebugLayer::Widget).with(DebugLayer::Kernel));
        assert_eq!(
            layer_mask(),
            LayerMask::from_layer(DebugLayer::Widget).with(DebugLayer::Kernel)
        );
        assert!(is_layer_enabled(DebugLayer::Widget));
        assert!(!is_layer_enabled(DebugLayer::Render));

        let f1 = begin_frame();
        assert_eq!(current_frame_id(), f1);
        set_trace_id(Some("trace-whatwg-console-01".to_string()));
        assert_eq!(
            current_trace_id().as_deref(),
            Some("trace-whatwg-console-01")
        );

        // Filtered-out layer produces zero events and zero spans.
        push_event(
            DebugLayer::Render,
            DebugEventKind::Custom,
            "skip",
            "dropped",
            None,
        );
        assert!(enter_span(DebugLayer::Render, DebugEventKind::Span, "skip", "", vec![]).is_none());
        assert_eq!(buffered_count(), 0);

        // Nested parent -> child spans correlate span_id/parent_span_id, frame_id, and trace_id.
        let t0 = monotonic_micros();
        {
            let parent = enter_span(
                DebugLayer::Widget,
                DebugEventKind::Span,
                "outer",
                "init",
                vec![("step".into(), DebugValue::Int(1))],
            )
            .expect("widget layer enabled");
            parent.record_field("step", 2_i64);
            parent.set_detail("completed");
            let parent_id = parent.span_id();
            assert_eq!(parent.parent_span_id(), None);

            {
                let child = enter_span(
                    DebugLayer::Kernel,
                    DebugEventKind::KernelAction,
                    "inner",
                    "dispatch",
                    vec![],
                )
                .expect("kernel layer enabled");
                assert_eq!(child.parent_span_id(), Some(parent_id));

                push_event_with_fields(
                    DebugLayer::Widget,
                    DebugEventKind::Custom,
                    "console.log",
                    "inside child span",
                    None,
                    vec![("level".into(), DebugValue::Text("info".into()))],
                );
            }
        }
        assert!(monotonic_micros() >= t0);

        push_counter(DebugLayer::Widget, "fps", 60.0);
        push_debug_event(
            DebugEvent::new(
                0,
                0,
                DebugLayer::Widget,
                DebugEventKind::Anomaly,
                "console.error",
                "layout overflow",
                None,
            )
            .with_severity(DebugSeverity::Error),
        );

        let batches: Arc<Mutex<Vec<Vec<DebugEvent>>>> = Arc::new(Mutex::new(Vec::new()));
        register_sink(CollectingSink {
            batches: Arc::clone(&batches),
        });
        let flushed = flush_to_sinks();
        assert_eq!(flushed, 5);
        assert_eq!(buffered_count(), 0);
        assert_eq!(dropped_count(), 0);

        let recorded = batches.lock().expect("lock");
        assert_eq!(recorded.len(), 1);
        let events = &recorded[0];
        assert_eq!(events.len(), 5);
        for ev in events {
            assert_eq!(ev.frame_id, f1);
            assert_eq!(ev.trace_id.as_deref(), Some("trace-whatwg-console-01"));
        }
        // Event 0 = inner log (parent = child span), Event 1 = child span, Event 2 = parent span.
        let child_span_id = events[1].span_id.expect("child span id");
        let parent_span_id = events[2].span_id.expect("parent span id");
        assert_eq!(events[0].parent_span_id, Some(child_span_id));
        assert_eq!(events[1].parent_span_id, Some(parent_span_id));
        assert_eq!(events[2].detail, "completed");
        assert_eq!(events[4].severity, DebugSeverity::Error);

        clear_sinks();
        assert!(drain_events().is_empty());
    });
    handle.join().expect("isolated debug thread succeeded");
}

/// `ironside_devtools` Console projection (`ConsolePanelDto`, `ConsoleLogDto`), dual-track
/// ActionLog split, 250-entry tail window, `TraceRecorder` NDJSON roundtrip, and `TerminalPrettySink`.
#[test]
fn console_devtools_projection_ndjson_and_pretty_sink() {
    assert!(DEVTOOLS_PANELS.contains(&"console"));

    let mut events = Vec::new();
    for i in 1..=260_u64 {
        let (kind, sev) = match i % 4 {
            0 => (DebugEventKind::KernelAction, DebugSeverity::Info),
            1 => (DebugEventKind::SignalWrite, DebugSeverity::Debug),
            2 => (DebugEventKind::Custom, DebugSeverity::Warn),
            _ => (DebugEventKind::Anomaly, DebugSeverity::Error),
        };
        events.push(
            DebugEvent::new(
                i,
                i * 1_000,
                DebugLayer::Widget,
                kind,
                format!("target.{i}"),
                format!("log-entry-{i}"),
                Some(15),
            )
            .with_severity(sev)
            .with_frame_id(i),
        );
    }

    // Stream through TraceRecorder (DebugSink) -> NDJSON -> read_trace_ndjson roundtrip.
    let mut recorder = TraceRecorder::new(Vec::<u8>::new());
    recorder.on_events(&events);
    assert_eq!(recorder.written_count(), 260);
    let ndjson = String::from_utf8(recorder.into_inner()).expect("valid utf-8 ndjson");
    let parsed: Vec<TraceRecord> = read_trace_ndjson(&ndjson).expect("valid trace ndjson");
    assert_eq!(parsed.len(), 260);
    assert_eq!(write_trace_ndjson(&parsed).expect("reserialize"), ndjson);

    // Project into DevToolsSnapshot -> ConsolePanelDto (capped at last 250 records).
    let snap = collect_live_devtools_snapshot(&parsed, None);
    let console: &ConsolePanelDto = &snap.console;
    assert_eq!(console.logs.len(), 250);
    let first: &ConsoleLogDto = &console.logs[0];
    let last: &ConsoleLogDto = &console.logs[249];
    assert_eq!(first.seq, 11);
    assert_eq!(last.seq, 260);
    assert_eq!(last.severity, "info");
    assert_eq!(last.layer, "widget");
    assert_eq!(last.message, "log-entry-260");

    // Dual-track ActionLog only captures KernelAction / SignalWrite / EffectRun within the 250 window.
    assert!(!console.actions.is_empty());
    assert!(console.actions.len() < console.logs.len());
    for action in &console.actions {
        assert!(matches!(
            action.kind.as_str(),
            "kernel_action" | "signal_write" | "effect_run"
        ));
    }

    // TerminalPrettySink and format_debug_event produce plain and ANSI-formatted output.
    let sample = &events[0];
    let plain = format_debug_event(sample, false, 2);
    assert!(plain.starts_with("  #1"));
    assert!(plain.contains("log-entry-1"));
    assert!(!plain.contains('\x1b'));

    let ansi = format_debug_event(sample, true, 0);
    assert!(ansi.contains('\x1b'));

    let mut pretty = TerminalPrettySink::new(Vec::<u8>::new())
        .with_ansi_color(false)
        .with_indent(0);
    pretty.on_events(&events[..3]);
    let rendered = String::from_utf8(pretty.into_inner()).expect("utf8");
    assert_eq!(rendered.lines().count(), 3);
}
