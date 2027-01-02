use super::*;

#[tokio::test]
async fn sse_live_patches_approval_update_last_event_id_catch_up_resync_heartbeat_and_shutdown() {
    let loopback = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    let kernel =
        AgentKernel::mount_with_config(CounterBoardApp::sample(), sse_kernel_config(16)).unwrap();
    let handle = KernelHandle::spawn(kernel);

    let server = HttpServerHandle::bind(
        loopback,
        handle.clone(),
        HttpGatewayConfig::new()
            .with_authenticator(test_auth())
            .with_sse_keep_alive_interval(Duration::from_millis(60))
            .with_sse_retry_ms(2500),
    )
    .await
    .expect("bind loopback SSE server");
    let addr = server.local_addr();

    // Baseline SemanticTree from HTTP before connecting SSE
    let (st, tree_val) = http_json(addr, "GET", "/v1/semantic/tree", AGENT_TOKEN, None).await;
    assert_eq!(st, 200);
    let mut local_tree: SemanticTree =
        serde_json::from_value(tree_val).expect("parse baseline tree");

    // 1. Connect SSE stream & check WHATWG headers + initial connected frame
    let mut client = AsyncSseClient::connect(addr, "/v1/events", AGENT_TOKEN, &[]).await;
    assert_eq!(
        client.headers.get("content-type").map(String::as_str),
        Some("text/event-stream; charset=utf-8")
    );
    assert_eq!(
        client.headers.get("cache-control").map(String::as_str),
        Some("no-cache, no-transform")
    );
    assert_eq!(
        client.headers.get("x-accel-buffering").map(String::as_str),
        Some("no")
    );

    let connected = client.next_event_frame().await.expect("connected frame");
    assert_eq!(connected.event.as_deref(), Some("connected"));
    assert_eq!(connected.id.as_deref(), Some("0"));
    assert_eq!(connected.retry, Some(2500));

    // 2. Dispatch 2 mutations and verify RFC 6902 patch application equals kernel snapshot byte-for-byte
    let patch_schema = export_core_schema(CoreSchemaName::RevisionPatch);
    for (idx, title) in [(1_u64, "First SSE Task"), (2_u64, "Second SSE Task")] {
        let body = json!({ "params": { "title": title } }).to_string();
        let (st, _) = http_json(
            addr,
            "POST",
            "/v1/actions/item.add",
            AGENT_TOKEN,
            Some(&body),
        )
        .await;
        assert_eq!(st, 200);

        let frame = client.next_event_frame().await.expect("patch frame");
        assert_eq!(frame.event.as_deref(), Some("patch"));
        assert_eq!(frame.id.as_deref(), Some(idx.to_string().as_str()));
        let patch_json = frame.data_json();
        validate_instance(&patch_schema, &patch_json).expect("RevisionPatch valid Draft 2020-12");
        let patch: RevisionPatch = serde_json::from_value(patch_json).unwrap();
        local_tree = apply_rfc6902_patch(&local_tree, &patch).expect("apply RFC 6902 patch");
        assert_eq!(local_tree, handle.snapshot().await.semantic_tree);
    }

    // 3. Destructive action triggers approval_update WITHOUT `id:` line (preserves Last-Event-ID = 2)
    let (st, _) = http_json(
        addr,
        "POST",
        "/v1/actions/item.delete",
        AGENT_TOKEN,
        Some(r#"{"params":{"id":1}}"#),
    )
    .await;
    assert_eq!(st, 202);
    let app_frame = client
        .next_event_frame()
        .await
        .expect("approval_update frame");
    assert_eq!(app_frame.event.as_deref(), Some("approval_update"));
    assert!(
        app_frame.id.is_none(),
        "approval_update must omit `id:` line to keep Last-Event-ID anchored to last patch revision"
    );
    assert_eq!(app_frame.data_json()["pending_approvals"], json!(1));

    // 4. Verify `: keep-alive` heartbeat comment arrives within short interval
    let mut saw_keep_alive = false;
    for _ in 0..5 {
        if let Some(frame) = client.next_frame().await
            && frame.comments.iter().any(|c| c.contains("keep-alive"))
        {
            saw_keep_alive = true;
            break;
        }
    }
    assert!(saw_keep_alive, "expected `: keep-alive` SSE comment frame");

    // 5. Disconnect, perform 2 more mutations offline, reconnect with `Last-Event-ID: 2`
    drop(client);
    for title in ["Offline Task 3", "Offline Task 4"] {
        let body = json!({ "params": { "title": title } }).to_string();
        let (st, _) = http_json(
            addr,
            "POST",
            "/v1/actions/item.add",
            AGENT_TOKEN,
            Some(&body),
        )
        .await;
        assert_eq!(st, 200);
    }

    let mut reconnected =
        AsyncSseClient::connect(addr, "/v1/events", AGENT_TOKEN, &[("Last-Event-ID", "2")]).await;
    for expected_rev in [3_u64, 4_u64] {
        let frame = reconnected
            .next_event_frame()
            .await
            .expect("catch-up patch");
        assert_eq!(frame.event.as_deref(), Some("patch"));
        assert_eq!(frame.id.as_deref(), Some(expected_rev.to_string().as_str()));
        let patch: RevisionPatch = serde_json::from_value(frame.data_json()).unwrap();
        local_tree = apply_rfc6902_patch(&local_tree, &patch).expect("apply catch-up patch");
    }
    assert_eq!(local_tree, handle.snapshot().await.semantic_tree);
    drop(reconnected);

    // 6. Reconnect via `?last_revision=3` fallback query parameter
    let mut query_client =
        AsyncSseClient::connect(addr, "/v1/events?last_revision=3", AGENT_TOKEN, &[]).await;
    let catchup4 = query_client
        .next_event_frame()
        .await
        .expect("query catch-up patch 4");
    assert_eq!(catchup4.event.as_deref(), Some("patch"));
    assert_eq!(catchup4.id.as_deref(), Some("4"));

    // 7. Graceful shutdown terminates active SSE stream promptly without hanging
    let shutdown_res = tokio::time::timeout(Duration::from_secs(3), server.shutdown_async())
        .await
        .expect("server shutdown completed promptly");
    shutdown_res.expect("clean server shutdown");
    assert!(
        query_client.next_event_frame().await.is_none(),
        "SSE stream closed on graceful shutdown"
    );
}

#[tokio::test]
async fn sse_window_overflow_emits_resync_then_resumes_live_patches() {
    let loopback = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    // Tiny action_log_capacity = 2 to force window eviction
    let kernel =
        AgentKernel::mount_with_config(CounterBoardApp::sample(), sse_kernel_config(2)).unwrap();
    let handle = KernelHandle::spawn(kernel);

    let server = HttpServerHandle::bind(
        loopback,
        handle.clone(),
        HttpGatewayConfig::new()
            .with_authenticator(test_auth())
            .with_sse_keep_alive_interval(Duration::from_secs(10)),
    )
    .await
    .expect("bind small-window server");
    let addr = server.local_addr();

    // Advance 4 revisions -> window holds only revisions 3..=4, evicting 1..=2
    for i in 1..=4 {
        let body = json!({ "params": { "title": format!("Overflow {i}") } }).to_string();
        let (st, _) = http_json(
            addr,
            "POST",
            "/v1/actions/item.add",
            AGENT_TOKEN,
            Some(&body),
        )
        .await;
        assert_eq!(st, 200);
    }

    let mut client =
        AsyncSseClient::connect(addr, "/v1/events", AGENT_TOKEN, &[("Last-Event-ID", "0")]).await;
    let resync = client.next_event_frame().await.expect("resync frame");
    assert_eq!(resync.event.as_deref(), Some("resync"));
    assert_eq!(resync.id.as_deref(), Some("4"));
    let resync_data = resync.data_json();
    assert_eq!(resync_data["reason"], json!("window_exceeded"));
    assert_eq!(resync_data["current_revision"], json!(4));
    validate_instance(
        &export_core_schema(CoreSchemaName::SemanticSummary),
        &resync_data["summary"],
    )
    .expect("resync summary matches Draft 2020-12");

    // Fetch fresh baseline tree at rev 4, then verify live rev 5 patch applies seamlessly
    let (_, tree_val) = http_json(addr, "GET", "/v1/semantic/tree", AGENT_TOKEN, None).await;
    let mut tree: SemanticTree = serde_json::from_value(tree_val).unwrap();
    assert_eq!(handle.snapshot().await.revision, Revision::new(4));

    let (st, _) = http_json(
        addr,
        "POST",
        "/v1/actions/item.add",
        AGENT_TOKEN,
        Some(r#"{"params":{"title":"After Resync"}}"#),
    )
    .await;
    assert_eq!(st, 200);

    let patch5_frame = client.next_event_frame().await.expect("live patch 5");
    assert_eq!(patch5_frame.event.as_deref(), Some("patch"));
    assert_eq!(patch5_frame.id.as_deref(), Some("5"));
    let patch5: RevisionPatch = serde_json::from_value(patch5_frame.data_json()).unwrap();
    tree = apply_rfc6902_patch(&tree, &patch5).expect("apply patch after resync");
    assert_eq!(tree, handle.snapshot().await.semantic_tree);

    drop(client);
    server.shutdown_async().await.expect("clean shutdown");
}

#[cfg(feature = "otel")]
#[tokio::test]
async fn sse_otel_bridge_records_connected_and_disconnected_events() {
    use ironside_protocol::otel::semconv::{EVENT_HTTP_SSE_CONNECTED, EVENT_HTTP_SSE_DISCONNECTED};
    use ironside_protocol::otel::{OtelResourceConfig, OtelTelemetryBundle};

    let harness = OtelTelemetryBundle::in_memory(OtelResourceConfig::new("sse-otel-test"));
    let loopback = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    let kernel =
        AgentKernel::mount_with_config(CounterBoardApp::sample(), sse_kernel_config(8)).unwrap();
    let handle = KernelHandle::spawn(kernel);

    let server = HttpServerHandle::bind(
        loopback,
        handle,
        HttpGatewayConfig::new()
            .with_authenticator(test_auth())
            .with_otel_bridge(harness.http_bridge()),
    )
    .await
    .expect("bind otel SSE server");
    let addr = server.local_addr();

    let mut client = AsyncSseClient::connect(addr, "/v1/events", AGENT_TOKEN, &[]).await;
    let connected = client.next_event_frame().await.expect("connected");
    assert_eq!(connected.event.as_deref(), Some("connected"));
    drop(client);

    server.shutdown_async().await.expect("shutdown");
    harness.flush().expect("flush");
    let spans = harness.finished_spans();
    let sse_span = spans
        .iter()
        .find(|s| s.name == "GET /v1/events")
        .expect("GET /v1/events span recorded");
    assert!(
        sse_span
            .events
            .iter()
            .any(|e| e.name == EVENT_HTTP_SSE_CONNECTED)
    );
    assert!(
        sse_span
            .events
            .iter()
            .any(|e| e.name == EVENT_HTTP_SSE_DISCONNECTED)
    );
    harness.shutdown().expect("shutdown otel");
}
