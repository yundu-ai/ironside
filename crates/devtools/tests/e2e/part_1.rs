use super::*;

#[test]
fn terminal_pretty_sink_formats_colored_and_plain_lines() {
    let events = vec![
        DebugEvent::new(
            1,
            1_250,
            DebugLayer::Layout,
            DebugEventKind::LayoutPass,
            "root-flex",
            "computed 12 nodes",
            Some(48),
        )
        .with_frame_id(7)
        .with_severity(DebugSeverity::Warn)
        .with_field("nodes", 12i64),
        DebugEvent::new(
            2,
            2_500,
            DebugLayer::Reactivity,
            DebugEventKind::SignalWrite,
            "counter",
            "0 -> 1",
            None,
        )
        .with_frame_id(7),
    ];

    let mut colored = TerminalPrettySink::new(Vec::<u8>::new())
        .with_ansi_color(true)
        .with_indent(2);
    colored.on_events(&events);
    let colored_out = String::from_utf8(colored.into_inner()).expect("utf8");
    assert!(colored_out.contains("\x1b[33m")); // Layout yellow ANSI
    assert!(colored_out.contains("[frame#7]"));
    assert!(colored_out.contains("[WARN ]"));
    assert!(colored_out.contains("[LAYOUT    ]"));
    assert!(colored_out.contains("root-flex"));
    assert!(colored_out.contains("(48us)"));
    assert!(colored_out.contains("{nodes=12}"));
    assert!(colored_out.starts_with("  "));

    let mut plain = TerminalPrettySink::new(Vec::<u8>::new()).with_ansi_color(false);
    plain.on_events(&events);
    let plain_out = String::from_utf8(plain.into_inner()).expect("utf8");
    assert!(!plain_out.contains("\x1b["));
    assert!(plain_out.contains("#1"));
    assert!(plain_out.contains("+1.250ms"));
    assert!(plain_out.contains("[frame#7]"));
    assert!(plain_out.contains("signal_write"));
    assert!(plain_out.contains("0 -> 1"));
}

#[test]
fn trace_ndjson_roundtrip_summary_and_perfetto_chrome_trace_export() {
    let events = vec![
        DebugEvent::new(
            1,
            1_000,
            DebugLayer::Layout,
            DebugEventKind::HitTest,
            "btn-save",
            "hit (10,20)",
            None,
        )
        .with_frame_id(1)
        .with_trace_id("4bf92f3577b34da6a3ce929d0e0e4736"),
        DebugEvent::new(
            2,
            1_050,
            DebugLayer::Reactivity,
            DebugEventKind::SignalWrite,
            "counter",
            "0 -> 1",
            None,
        )
        .with_frame_id(1),
        DebugEvent::new(
            3,
            1_100,
            DebugLayer::Engine,
            DebugEventKind::WidgetRebuild,
            "ui.runtime.update",
            "reconciled",
            Some(90),
        )
        .with_frame_id(1)
        .with_span_ids(Some(10), None)
        .with_field("widgets.rebuilt", 3i64),
        DebugEvent::new(
            4,
            1_200,
            DebugLayer::Layout,
            DebugEventKind::LayoutPass,
            "root",
            "flex pass",
            Some(120),
        )
        .with_frame_id(1)
        .with_span_ids(Some(11), Some(10))
        .with_severity(DebugSeverity::Info)
        .with_field("nodes", 24i64),
        DebugEvent::new(
            5,
            1_350,
            DebugLayer::Scene,
            DebugEventKind::Counter,
            "scene.draw_calls",
            "18",
            None,
        )
        .with_frame_id(1)
        .with_field("value", 18.0f64),
        DebugEvent::new(
            6,
            1_400,
            DebugLayer::Render,
            DebugEventKind::FrameTiming,
            "gpu-frame",
            "present",
            Some(450),
        )
        .with_frame_id(1)
        .with_span_ids(Some(12), None),
    ];

    let mut recorder = TraceRecorder::new(Vec::<u8>::new());
    recorder.on_events(&events);
    assert_eq!(recorder.written_count(), 6);
    let ndjson = String::from_utf8(recorder.into_inner()).expect("utf8");

    let parsed = read_trace_ndjson(&ndjson).expect("parse ndjson");
    assert_eq!(parsed.len(), 6);
    assert_eq!(parsed[3].layer, "layout");
    assert_eq!(parsed[3].severity, "info");
    assert_eq!(parsed[3].frame_id, 1);
    assert_eq!(parsed[3].span_id, Some(11));
    assert_eq!(parsed[3].parent_span_id, Some(10));
    assert_eq!(
        parsed[0].trace_id.as_deref(),
        Some("4bf92f3577b34da6a3ce929d0e0e4736")
    );

    // Legacy NDJSON without new optional fields still deserializes cleanly.
    let legacy = r#"{"seq":9,"timestamp_us":50,"layer":"layout","kind":"layout_pass","target":"old","detail":"v1"}"#;
    let legacy_parsed = read_trace_ndjson(legacy).expect("legacy parse");
    assert_eq!(legacy_parsed[0].severity, "debug");
    assert_eq!(legacy_parsed[0].frame_id, 0);
    assert!(legacy_parsed[0].fields.is_empty());

    let rewritten = write_trace_ndjson(&parsed).expect("serialize ndjson");
    assert_eq!(read_trace_ndjson(&rewritten).expect("reparse"), parsed);

    let summary = summarize_trace(&parsed);
    let layout_sum = summary.iter().find(|s| s.layer == "layout").unwrap();
    assert_eq!(layout_sum.event_count, 2);
    assert_eq!(layout_sum.timed_count, 1);
    assert_eq!(layout_sum.total_duration_us, 120);

    // Perfetto / Chrome Trace Event Format assertions.
    let chrome_json = export_chrome_trace_json(&parsed);
    let doc: Value = serde_json::from_str(&chrome_json).expect("valid JSON");
    let trace_events = doc["traceEvents"].as_array().expect("traceEvents array");

    // 1. Thread metadata events (`ph: "M"`, `name: "thread_name"`).
    let thread_meta: Vec<&Value> = trace_events
        .iter()
        .filter(|e| e["ph"] == "M" && e["name"] == "thread_name")
        .collect();
    assert!(
        thread_meta.len() >= 11,
        "expected thread_name lanes for all 11 layers"
    );
    assert!(
        thread_meta
            .iter()
            .any(|e| e["args"]["name"] == "ironside.layout")
    );

    // 2. Complete spans (`ph: "X"`) with structured fields, span_id, parent_span_id, severity.
    let layout_span = trace_events
        .iter()
        .find(|e| e["ph"] == "X" && e["name"] == "layout_pass:root")
        .expect("layout_pass complete span");
    assert_eq!(layout_span["ts"], 1_200);
    assert_eq!(layout_span["dur"], 120);
    assert_eq!(layout_span["args"]["severity"], "info");
    assert_eq!(layout_span["args"]["frame_id"], 1);
    assert_eq!(layout_span["args"]["span_id"], 11);
    assert_eq!(layout_span["args"]["parent_span_id"], 10);
    assert_eq!(layout_span["args"]["nodes"], 24);

    // 3. Counter track (`ph: "C"`) for `scene.draw_calls`.
    let counter_ev = trace_events
        .iter()
        .find(|e| e["ph"] == "C" && e["name"] == "scene.draw_calls")
        .expect("counter track event");
    assert_eq!(counter_ev["args"]["scene.draw_calls"], 18.0);

    // 4. Instant event (`ph: "i"`, `s: "t"`).
    let instant_ev = trace_events
        .iter()
        .find(|e| e["ph"] == "i" && e["name"] == "hit_test:btn-save")
        .expect("instant hit_test event");
    assert_eq!(instant_ev["s"], "t");
    assert_eq!(
        instant_ev["args"]["trace_id"],
        "4bf92f3577b34da6a3ce929d0e0e4736"
    );

    // 5. Causal Flow arrows (`ph: "s"` -> `"f"`, `cat: "frame.flow"`, `id: 1`).
    let flow_starts: Vec<&Value> = trace_events
        .iter()
        .filter(|e| e["ph"] == "s" && e["cat"] == "frame.flow" && e["id"] == 1)
        .collect();
    let flow_finishes: Vec<&Value> = trace_events
        .iter()
        .filter(|e| e["ph"] == "f" && e["cat"] == "frame.flow" && e["id"] == 1)
        .collect();
    assert_eq!(flow_starts.len(), 4, "5 non-counter events -> 4 flow hops");
    assert_eq!(flow_finishes.len(), 4);
}

#[test]
fn tree_doctor_detects_all_six_ui_bug_classes_and_captures_live_runtime() {
    let snap = sample_buggy_snapshot();
    let findings = TreeDoctor::diagnose(&snap);
    let codes: HashSet<&str> = findings.iter().map(|f| f.code.as_str()).collect();

    assert!(codes.contains("ZERO_SIZE_VISIBLE"), "{findings:?}");
    assert!(codes.contains("CLIPPED_OUT_OF_VIEWPORT"), "{findings:?}");
    assert!(codes.contains("INTERACTIVE_NOT_FOCUSABLE"), "{findings:?}");
    assert!(codes.contains("MISSING_A11Y_LABEL"), "{findings:?}");
    assert!(codes.contains("DUPLICATE_SEMANTIC_KEY"), "{findings:?}");
    assert!(codes.contains("STALE_FOCUS_TARGET"), "{findings:?}");

    // Component and Empty zero-size nodes must NOT trigger ZERO_SIZE_VISIBLE.
    assert!(
        !findings
            .iter()
            .any(|f| f.code == "ZERO_SIZE_VISIBLE" && matches!(f.widget_id, Some(5 | 6)))
    );

    let stale = findings
        .iter()
        .find(|f| f.code == "STALE_FOCUS_TARGET")
        .unwrap();
    assert_eq!(stale.severity, DoctorSeverity::Error);
    assert_eq!(stale.widget_id, Some(999));

    // Also test real Runtime + LayoutTree snapshot capture.
    let mut runtime = Runtime::new();
    runtime.mount(SampleUiApp);
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(runtime.widget_tree().expect("mounted tree"));
    let viewport = Size::new(400.0, 240.0);
    layout.compute(viewport, &MonospaceTextMeasurer::default());

    let captured = capture_ui_snapshot(&runtime, &layout, viewport);
    assert_eq!(captured.viewport, [400.0, 240.0]);
    assert!(captured.widget_count >= 3);
    assert!(captured.nodes.iter().any(|n| n.bounds.is_some()));
}
