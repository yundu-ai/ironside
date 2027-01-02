use super::*;

#[test]
fn frame_analyzer_flags_jank_and_signal_storm_and_explains_causal_chain() {
    let mut records = vec![
        // Frame 1: smooth 120fps frame
        TraceRecord::from(
            DebugEvent::new(
                1,
                100,
                DebugLayer::Layout,
                DebugEventKind::LayoutPass,
                "root",
                "ok",
                Some(1_200),
            )
            .with_frame_id(1),
        ),
        TraceRecord::from(
            DebugEvent::new(
                2,
                1_400,
                DebugLayer::Scene,
                DebugEventKind::Counter,
                "scene.draw_calls",
                "12",
                None,
            )
            .with_frame_id(1)
            .with_field("value", 12.0f64),
        ),
        // Frame 2: jank_60fps (> 16_667us) + signal_storm (> 32 writes) + nested spans + Warn anomaly
        TraceRecord::from(
            DebugEvent::new(
                3,
                20_000,
                DebugLayer::Engine,
                DebugEventKind::WidgetRebuild,
                "ui.runtime.update",
                "heavy rebuild",
                Some(5_000),
            )
            .with_frame_id(2)
            .with_span_ids(Some(100), None),
        ),
        TraceRecord::from(
            DebugEvent::new(
                4,
                25_100,
                DebugLayer::Layout,
                DebugEventKind::LayoutPass,
                "taffy.compute",
                "deep tree",
                Some(8_000),
            )
            .with_frame_id(2)
            .with_span_ids(Some(101), Some(100)),
        ),
        TraceRecord::from(
            DebugEvent::new(
                5,
                33_200,
                DebugLayer::Render,
                DebugEventKind::FrameTiming,
                "gpu.present",
                "slow upload",
                Some(6_000),
            )
            .with_frame_id(2)
            .with_severity(DebugSeverity::Warn)
            .with_span_ids(Some(102), None),
        ),
    ];

    for i in 0..35u64 {
        records.push(TraceRecord::from(
            DebugEvent::new(
                100 + i,
                20_010 + i,
                DebugLayer::Reactivity,
                DebugEventKind::SignalWrite,
                "scroll_y",
                format!("{i}"),
                None,
            )
            .with_frame_id(2),
        ));
    }

    let reports = FrameAnalyzer::analyze(&records);
    assert_eq!(reports.len(), 2);

    assert_eq!(reports[0].frame_id, 1);
    assert!(!reports[0].jank_60fps);
    assert!(!reports[0].jank_120fps);
    assert!(!reports[0].signal_storm);
    assert_eq!(reports[0].draw_calls, 12);

    assert_eq!(reports[1].frame_id, 2);
    assert_eq!(reports[1].total_us, 19_000);
    assert!(reports[1].jank_60fps);
    assert!(reports[1].jank_120fps);
    assert!(reports[1].signal_storm);
    assert_eq!(reports[1].signal_writes, 35);
    assert_eq!(reports[1].rebuilds, 1);

    let chain = explain_frame(&records, 2);
    assert_eq!(chain.frame_id, 2);
    assert!(chain.summary.contains("jank_60fps"));
    assert!(chain.summary.contains("signal_storm"));
    assert!(
        chain
            .steps
            .iter()
            .any(|s| s.target == "taffy.compute" && s.depth == 1),
        "child span should be indented at depth 1: {:?}",
        chain.steps
    );
    assert!(
        chain.anomalies.len() >= 3,
        "anomalies: {:?}",
        chain.anomalies
    );
    assert!(chain.narrative.contains("taffy.compute"));

    // Offline `cmd_doctor` works on both UiDebugSnapshot JSON and .ironside-trace NDJSON files.
    let dir = unique_temp_dir("doctor-cli");
    let snap_file = dir.join("snapshot.json");
    let trace_file = dir.join("session.ironside-trace");
    fs::write(
        &snap_file,
        serde_json::to_string(&sample_buggy_snapshot()).unwrap(),
    )
    .unwrap();
    fs::write(&trace_file, write_trace_ndjson(&records).unwrap()).unwrap();
    cmd_doctor(&snap_file, true).expect("doctor on snapshot");
    cmd_doctor(&trace_file, true).expect("doctor on trace");
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn mcp_inspector_in_process_protocol_and_stdio_loop() {
    let records = vec![
        TraceRecord::from(
            DebugEvent::new(
                1,
                500,
                DebugLayer::Layout,
                DebugEventKind::LayoutPass,
                "root",
                "flex",
                Some(2_000),
            )
            .with_frame_id(3),
        ),
        TraceRecord::from(
            DebugEvent::new(
                2,
                2_600,
                DebugLayer::Scene,
                DebugEventKind::Counter,
                "scene.draw_calls",
                "9",
                None,
            )
            .with_frame_id(3)
            .with_field("value", 9.0f64),
        ),
    ];
    let state = InspectorRpcState::new(records, Some(sample_buggy_snapshot()));

    // 1. server/discover (MCP 2026-07-28) + legacy initialize + -32022 version rejection
    let discover = handle_inspector_jsonrpc(
        &state,
        r#"{"jsonrpc":"2.0","id":100,"method":"server/discover","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}}}"#,
    );
    assert_eq!(discover["result"]["resultType"], "complete");
    assert!(
        discover["result"]["supportedVersions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "2026-07-28")
    );
    assert_eq!(
        discover["result"]["_meta"]["io.modelcontextprotocol/serverInfo"]["name"],
        "ironside-inspector"
    );
    let bad_ver = handle_inspector_jsonrpc(
        &state,
        r#"{"jsonrpc":"2.0","id":101,"method":"resources/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"1999-01-01"}}}"#,
    );
    assert_eq!(bad_ver["error"]["code"], -32022);
    assert_eq!(bad_ver["error"]["data"]["requested"], "1999-01-01");

    let init = handle_inspector_jsonrpc(
        &state,
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
    );
    assert_eq!(init["result"]["protocolVersion"], "2026-07-28");
    assert_eq!(init["result"]["resultType"], "complete");
    assert_eq!(init["result"]["serverInfo"]["name"], "ironside-inspector");

    // 2. resources/list
    let res_list = handle_inspector_jsonrpc(
        &state,
        r#"{"jsonrpc":"2.0","id":2,"method":"resources/list"}"#,
    );
    let uris: HashSet<&str> = res_list["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|r| r["uri"].as_str())
        .collect();
    for expected_uri in [
        URI_DEBUG_SUMMARY,
        URI_DEBUG_TREE,
        URI_DEBUG_DOCTOR,
        URI_DEBUG_FRAMES,
        URI_DEBUG_EVENTS,
    ] {
        assert!(
            uris.contains(expected_uri),
            "missing resource {expected_uri}"
        );
        let read_req = json!({
            "jsonrpc": "2.0",
            "id": 10,
            "method": "resources/read",
            "params": { "uri": expected_uri }
        });
        let read_resp = handle_inspector_jsonrpc(&state, &read_req.to_string());
        let text = read_resp["result"]["contents"][0]["text"]
            .as_str()
            .expect("resource text");
        let parsed: Value = serde_json::from_str(text).expect("valid resource JSON");
        assert!(parsed.is_object());
    }

    // 3. tools/list
    let tools_list =
        handle_inspector_jsonrpc(&state, r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#);
    let tool_names: HashSet<&str> = tools_list["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|t| t["name"].as_str())
        .collect();
    for expected_tool in [
        "debug.diagnose_tree",
        "debug.query_events",
        "debug.explain_frame",
        "debug.export_perfetto",
        "debug.highlight_widget",
    ] {
        assert!(
            tool_names.contains(expected_tool),
            "missing tool {expected_tool}"
        );
    }

    // 4. tools/call -> debug.diagnose_tree
    let diag_resp = handle_inspector_jsonrpc(
        &state,
        r#"{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"debug.diagnose_tree","arguments":{}}}"#,
    );
    let diag_json: Value =
        serde_json::from_str(diag_resp["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(diag_json["finding_count"].as_u64().unwrap() >= 6);

    // 5. tools/call -> debug.explain_frame
    let explain_resp = handle_inspector_jsonrpc(
        &state,
        r#"{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"debug.explain_frame","arguments":{"frame_id":3}}}"#,
    );
    let explain_json: Value = serde_json::from_str(
        explain_resp["result"]["content"][0]["text"]
            .as_str()
            .unwrap(),
    )
    .unwrap();
    assert_eq!(explain_json["frame_id"], 3);
    assert_eq!(explain_json["steps"].as_array().unwrap().len(), 2);

    // 6. tools/call -> debug.highlight_widget
    let hl_resp = handle_inspector_jsonrpc(
        &state,
        r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"debug.highlight_widget","arguments":{"widget_id":42}}}"#,
    );
    assert_eq!(state.highlighted_widget(), Some(42));
    assert!(
        hl_resp["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("42")
    );

    // 7. tools/call -> debug.export_perfetto
    let perf_resp = handle_inspector_jsonrpc(
        &state,
        r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"debug.export_perfetto","arguments":{}}}"#,
    );
    let perf_doc: Value =
        serde_json::from_str(perf_resp["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert!(
        perf_doc["traceEvents"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["ph"] == "C" && e["name"] == "scene.draw_calls")
    );

    // 8. mcp-stdio framing loop skips notifications without `id` and responds to requests.
    let input = concat!(
        "{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\"}\n",
        "{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
        "{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"debug/frames\"}\n"
    );
    let mut output = Vec::new();
    run_mcp_stdio_io(Cursor::new(input), &mut output, None, &state).expect("stdio loop");
    let lines: Vec<&str> = std::str::from_utf8(&output).unwrap().lines().collect();
    assert_eq!(lines.len(), 2, "notification must not emit a response");
    let resp1: Value = serde_json::from_str(lines[0]).unwrap();
    let resp2: Value = serde_json::from_str(lines[1]).unwrap();
    assert_eq!(resp1["result"]["protocolVersion"], "2026-07-28");
    assert_eq!(resp2["result"]["frames"][0]["frame_id"], 3);
}
