use super::*;

// Local attach clients share a process-wide counter even across distinct sockets.
#[cfg(unix)]
static ATTACH_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(unix)]
fn assert_inspectors_disconnected() {
    // The socket worker observes EOF asynchronously.
    for _ in 0..40 {
        if !ironside_devtools::has_active_inspector() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    assert!(!ironside_devtools::has_active_inspector());
}

#[cfg(unix)]
#[test]
fn live_debug_mode_guard_serves_full_mcp_and_updates_highlighted_widget() {
    let _lock = ATTACH_LOCK.lock().unwrap();
    let dir = unique_temp_dir("live-mcp");
    ironside_debug::clear_sinks();
    let _ = ironside_debug::drain_events();
    set_highlighted_widget(None);

    let mut cfg = DebugModeConfig::new("live-mcp-app");
    cfg.pretty_stderr = false;
    cfg.discovery_dir = Some(dir.clone());
    let guard = DebugModeGuard::start(cfg).expect("start debug guard");

    publish_ui_snapshot(sample_buggy_snapshot());
    let frame = ironside_debug::begin_frame();
    ironside_debug::push_event(
        DebugLayer::Layout,
        DebugEventKind::LayoutPass,
        "root",
        "live pass",
        Some(350),
    );
    ironside_debug::push_counter(DebugLayer::Scene, "scene.draw_calls", 14.0);
    let _ = flush_frame();

    // MCP server/discover & initialize over Unix socket.
    let init = send_raw_jsonrpc_to_endpoint(
        guard.endpoint(),
        r#"{"jsonrpc":"2.0","id":1,"method":"initialize"}"#,
    )
    .expect("live initialize");
    assert_eq!(init["result"]["protocolVersion"], "2026-07-28");
    assert_eq!(init["result"]["resultType"], "complete");

    // MCP resources/read -> ironside://debug/doctor
    let doctor = send_raw_jsonrpc_to_endpoint(
        guard.endpoint(),
        &json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "resources/read",
            "params": { "uri": URI_DEBUG_DOCTOR }
        })
        .to_string(),
    )
    .expect("live doctor resource");
    let doctor_doc: Value =
        serde_json::from_str(doctor["result"]["contents"][0]["text"].as_str().unwrap()).unwrap();
    assert!(doctor_doc["finding_count"].as_u64().unwrap() >= 6);

    // MCP tools/call -> debug.highlight_widget updates process-wide highlighted_widget().
    let _ = send_raw_jsonrpc_to_endpoint(
        guard.endpoint(),
        r#"{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"debug.highlight_widget","arguments":{"widget_id":77}}}"#,
    )
    .expect("live highlight");
    assert_eq!(highlighted_widget(), Some(77));

    // Direct JSON-RPC shorthand with params -> debug/explain_frame.
    let explained = query_live_endpoint_with_params(
        guard.endpoint(),
        "debug/explain_frame",
        json!({ "frame_id": frame }),
    )
    .expect("live explain_frame");
    assert_eq!(explained["frame_id"], frame);
    assert!(explained["steps"].as_array().unwrap().len() >= 2);

    // Clear highlight via direct shorthand.
    let _ = query_live_endpoint_with_params(
        guard.endpoint(),
        "debug/highlight",
        json!({ "widget_id": null }),
    )
    .expect("clear highlight");
    assert_eq!(highlighted_widget(), None);

    drop(guard);
    assert_inspectors_disconnected();
    ironside_debug::clear_sinks();
    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn discovery_registry_register_list_and_stale_cleanup() {
    let dir = unique_temp_dir("discovery");
    let registry = DiscoveryRegistry::new(&dir);

    let live_pid = std::process::id();
    let live_entry = DiscoveryEntry::for_current_process("todo-desktop", &dir);
    let stale_pid = 999_999_991u32;
    let stale_entry = DiscoveryEntry::new(
        stale_pid,
        "crashed-app",
        DiscoveryEntry::default_endpoint(&dir, stale_pid),
    );

    registry.register(&live_entry).expect("register live");
    registry.register(&stale_entry).expect("register stale");

    let listed = registry.list().expect("list entries");
    assert_eq!(listed.len(), 2);
    assert_eq!(
        registry.read(live_pid).expect("read live").as_ref(),
        Some(&live_entry)
    );

    let pruned = registry
        .prune_stale_with(|pid| pid == live_pid)
        .expect("prune stale");
    assert_eq!(pruned, vec![stale_pid]);

    let remaining = registry.list().expect("list remaining");
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].pid, live_pid);
    assert_eq!(remaining[0].app_name, "todo-desktop");

    assert!(registry.unregister(live_pid).expect("unregister"));
    assert!(registry.list().expect("list empty").is_empty());

    let _ = fs::remove_dir_all(&dir);
}

#[test]
fn time_travel_replayer_steps_through_revisions_zero_to_three() {
    let mut live_kernel =
        AgentKernel::mount_with_config(CounterApp::default(), permissive_config())
            .expect("mount live kernel");
    let human = Actor::human("alice");

    for (delta, label) in [(10, "step-1"), (5, "step-2"), (-3, "step-3")] {
        live_kernel
            .dispatch(ActionRequest::new(
                human.clone(),
                "counter.add",
                json!({ "delta": delta, "label": label }),
            ))
            .expect("dispatch action");
    }
    assert_eq!(live_kernel.revision(), Revision::new(3));
    assert_eq!(live_kernel.app().count, 12);

    let entries = live_kernel.action_log().expect("read action log");
    assert_eq!(entries.len(), 3);

    let replayer = TimeTravelReplayer::from_slice(&entries);
    assert_eq!(replayer.max_revision(), Revision::new(3));
    assert_eq!(
        replayer.available_revisions(),
        vec![
            Revision::new(0),
            Revision::new(1),
            Revision::new(2),
            Revision::new(3),
        ]
    );

    let expected = [
        (0u64, "0", ""),
        (1u64, "10", "step-1"),
        (2u64, "15", "step-2"),
        (3u64, "12", "step-3"),
    ];
    for (rev, expected_val, expected_label) in expected {
        let replayed = replayer
            .replay_to(
                CounterApp::default(),
                permissive_config(),
                Revision::new(rev),
            )
            .expect("replay to revision");
        assert_eq!(replayed.revision(), Revision::new(rev));
        let val_node = replayed
            .semantic_tree()
            .get_by_key(&SemanticKey::new("counter/value").unwrap())
            .expect("counter/value node");
        assert_eq!(val_node.value.as_deref(), Some(expected_val));
        assert_eq!(val_node.label.as_deref(), Some(expected_label));
    }

    assert_eq!(live_kernel.revision(), Revision::new(3));
    assert_eq!(live_kernel.app().count, 12);

    assert!(
        replayer
            .replay_to(CounterApp::default(), permissive_config(), Revision::new(4))
            .is_err()
    );
}

#[test]
fn inspector_tui_headless_render_displays_tabs_and_data_table() {
    let data = InspectorViewData {
        apps: vec![DiscoveryEntry::new(
            4242,
            "workspace-pilot",
            "/tmp/ironside-4242.sock",
        )],
        trace_records: vec![TraceRecord::from(DebugEvent::new(
            1,
            500,
            DebugLayer::Layout,
            DebugEventKind::LayoutPass,
            "root",
            "flex",
            Some(42),
        ))],
        action_entries: Vec::new(),
    };

    let frame = render_inspector_headless(data, "elements", 180, 70);
    assert!(
        frame.contains("Ironside Inspector"),
        "missing title: {frame}"
    );
    assert!(frame.contains("Elements"), "missing Elements tab: {frame}");
    assert!(frame.contains("Console"), "missing Console tab: {frame}");
    assert!(
        frame.contains("Performance"),
        "missing Performance tab: {frame}"
    );
    assert!(frame.contains("Actions"), "missing Actions tab: {frame}");
    assert!(
        frame.contains("workspace-pilot"),
        "missing discovered app row: {frame}"
    );
}

#[test]
fn mcp_capture_frame_is_read_only_and_returns_base64_rgba() {
    use ironside_devtools::{clear_captured_frame, publish_captured_frame};

    clear_captured_frame();
    let state = InspectorRpcState::new(Vec::new(), None);

    let tools =
        handle_inspector_jsonrpc(&state, r#"{"jsonrpc":"2.0","id":1,"method":"tools/list"}"#);
    let capture_tool = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["name"] == "debug.capture_frame")
        .expect("debug.capture_frame must be listed");
    assert_eq!(capture_tool["annotations"]["readOnlyHint"], true);
    assert_eq!(capture_tool["annotations"]["destructiveHint"], false);

    let rgba: [u8; 8] = [255, 0, 128, 255, 10, 20, 30, 255];
    publish_captured_frame(2, 1, &rgba);

    let resp = handle_inspector_jsonrpc(
        &state,
        r#"{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"debug.capture_frame","arguments":{}}}"#,
    );
    let structured = &resp["result"]["structuredContent"];
    assert_eq!(structured["available"], true);
    assert_eq!(structured["width"], 2);
    assert_eq!(structured["height"], 1);
    assert_eq!(structured["format"], "rgba8");
    assert_eq!(structured["byte_len"], 8);
    assert_eq!(structured["read_only"], true);
    assert_eq!(structured["data_base64"], "/wCA/woUHv8=");

    let direct = handle_inspector_jsonrpc(
        &state,
        r#"{"jsonrpc":"2.0","id":3,"method":"debug/capture_frame"}"#,
    );
    assert_eq!(direct["result"]["data_base64"], "/wCA/woUHv8=");
    clear_captured_frame();
}

#[cfg(unix)]
#[test]
fn persistent_local_attach_session_serves_multiple_requests_and_tracks_active_inspector() {
    use ironside_devtools::{LocalAttachSession, has_active_inspector};

    let _lock = ATTACH_LOCK.lock().unwrap();
    let dir = unique_temp_dir("persistent-attach");
    let mut cfg = DebugModeConfig::new("persistent-demo");
    cfg.pretty_stderr = false;
    cfg.discovery_dir = Some(dir.clone());
    let guard = DebugModeGuard::start(cfg).expect("start debug mode");

    assert!(!has_active_inspector());
    let mut session = LocalAttachSession::connect(guard.endpoint()).expect("connect persistent");

    let r1 = session.query("ping", json!({})).expect("first ping");
    assert_eq!(r1["ok"], true);
    assert!(has_active_inspector());

    let r2 = session
        .query("server/discover", json!({}))
        .expect("second discover on same socket");
    assert_eq!(r2["resultType"], "complete");

    let r3 = session
        .query("debug/summary", json!({}))
        .expect("third summary on same socket");
    assert!(r3.is_object());

    drop(session);
    assert_inspectors_disconnected();

    drop(guard);
    let _ = fs::remove_dir_all(&dir);
}
