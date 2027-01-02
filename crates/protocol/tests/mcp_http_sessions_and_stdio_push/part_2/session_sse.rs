use super::*;

#[tokio::test]
async fn http_mcp_persistent_session_subscribe_sse_push_unsubscribe_and_delete() {
    let calls = Arc::new(AtomicUsize::new(0));
    let kernel =
        AgentKernel::mount_with_config(CountedTaskApp::sample(calls), permissive_kernel_config())
            .unwrap();
    let handle = KernelHandle::spawn(kernel);
    let loopback = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    let server = HttpServerHandle::bind(
        loopback,
        handle.clone(),
        HttpGatewayConfig::new()
            .with_authenticator(mcp_auth())
            .with_sse_keep_alive_interval(Duration::from_secs(10)),
    )
    .await
    .expect("bind server");
    let addr = server.local_addr();

    // 1. POST /mcp resources/subscribe without session header issues a new Mcp-Session-Id.
    let sub_body = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "resources/subscribe",
        "params": { "uri": "ironside://semantic/summary" }
    })
    .to_string();
    let (st, hdrs, body) =
        raw_http(addr, "POST", "/mcp", TOKEN_AGENT_A, &[], Some(&sub_body)).await;
    assert_eq!(st, 200);
    assert_eq!(
        hdrs.get("cache-control").map(String::as_str),
        Some("no-store")
    );
    let session_id = hdrs
        .get(HEADER_MCP_SESSION_ID)
        .expect("expected Mcp-Session-Id header on subscribe")
        .clone();
    assert!(!session_id.is_empty());
    let sub_json: Value = serde_json::from_str(&body).unwrap();
    assert!(sub_json["error"].is_null());

    // 2. Open GET /mcp SSE stream bound to that session.
    let mut sse = McpSseClient::connect(
        addr,
        "/mcp",
        TOKEN_AGENT_A,
        &[(HEADER_MCP_SESSION_ID, &session_id)],
    )
    .await;
    assert_eq!(sse.status, 200);
    assert_eq!(
        sse.headers.get("content-type").map(String::as_str),
        Some("text/event-stream; charset=utf-8")
    );
    assert_eq!(
        sse.headers.get(HEADER_MCP_SESSION_ID).map(String::as_str),
        Some(session_id.as_str())
    );

    // 3. Another actor / stateless POST mutates kernel -> SSE pushes JSON-RPC notification.
    let call_body = json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/call",
        "params": {
            "name": "task.create",
            "arguments": { "title": "Pushed Over SSE" }
        }
    })
    .to_string();
    let (st_call, _, _) =
        raw_http(addr, "POST", "/mcp", TOKEN_AGENT_B, &[], Some(&call_body)).await;
    assert_eq!(st_call, 200);

    let note1 = sse
        .next_json_message(Duration::from_secs(2))
        .await
        .expect("expected SSE resource update notification");
    assert_eq!(note1["jsonrpc"], json!("2.0"));
    assert_eq!(note1["method"], json!("notifications/resources/updated"));
    assert_eq!(note1["params"]["uri"], json!("ironside://semantic/summary"));
    assert_eq!(note1["params"]["_meta"]["revision"], json!(1));

    // 4. Add second subscription dynamically on same Mcp-Session-Id while SSE stays open.
    let sub_tree = json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "resources/subscribe",
        "params": { "uri": "ironside://semantic/tree" }
    })
    .to_string();
    let (st_sub2, hdrs_sub2, _) = raw_http(
        addr,
        "POST",
        "/mcp",
        TOKEN_AGENT_A,
        &[(HEADER_MCP_SESSION_ID, &session_id)],
        Some(&sub_tree),
    )
    .await;
    assert_eq!(st_sub2, 200);
    assert_eq!(
        hdrs_sub2.get(HEADER_MCP_SESSION_ID).map(String::as_str),
        Some(session_id.as_str())
    );

    // Unsubscribe summary so only tree remains subscribed.
    let unsub_summary = json!({
        "jsonrpc": "2.0",
        "id": 4,
        "method": "resources/unsubscribe",
        "params": { "uri": "ironside://semantic/summary" }
    })
    .to_string();
    let (st_unsub, _, _) = raw_http(
        addr,
        "POST",
        "/mcp",
        TOKEN_AGENT_A,
        &[(HEADER_MCP_SESSION_ID, &session_id)],
        Some(&unsub_summary),
    )
    .await;
    assert_eq!(st_unsub, 200);

    // Trigger rev 2 -> only tree notification arrives.
    handle
        .dispatch(ActionRequest::new(
            Actor::human("alice"),
            "task.create",
            json!({ "title": "Tree Only Task" }),
        ))
        .await
        .expect("dispatch ok");

    let note2 = sse
        .next_json_message(Duration::from_secs(2))
        .await
        .expect("expected tree notification");
    assert_eq!(note2["params"]["uri"], json!("ironside://semantic/tree"));
    assert_eq!(note2["params"]["_meta"]["revision"], json!(2));

    // 5. Different actor cannot hijack or delete Agent A's session (403 Forbidden).
    let (st_hijack, _, _) = raw_http(
        addr,
        "DELETE",
        "/mcp",
        TOKEN_AGENT_B,
        &[(HEADER_MCP_SESSION_ID, &session_id)],
        None,
    )
    .await;
    assert_eq!(st_hijack, 403);

    // 6. Owner deletes session -> 204 No Content and active GET /mcp SSE closes promptly.
    let (st_del, _, del_body) = raw_http(
        addr,
        "DELETE",
        "/mcp",
        TOKEN_AGENT_A,
        &[(HEADER_MCP_SESSION_ID, &session_id)],
        None,
    )
    .await;
    assert_eq!(st_del, 204);
    assert!(del_body.is_empty());

    assert!(
        sse.next_json_message(Duration::from_secs(2))
            .await
            .is_none(),
        "active SSE stream must close when session is terminated via DELETE /mcp"
    );

    // 7. Subsequent POST / GET / DELETE with deleted session ID all return 404.
    let ping_body = json!({"jsonrpc":"2.0","id":5,"method":"ping","params":{}}).to_string();
    let (st_post_404, _, _) = raw_http(
        addr,
        "POST",
        "/mcp",
        TOKEN_AGENT_A,
        &[(HEADER_MCP_SESSION_ID, &session_id)],
        Some(&ping_body),
    )
    .await;
    assert_eq!(st_post_404, 404);

    let (st_get_404, _, _) = raw_http(
        addr,
        "GET",
        "/mcp",
        TOKEN_AGENT_A,
        &[(HEADER_MCP_SESSION_ID, &session_id)],
        None,
    )
    .await;
    assert_eq!(st_get_404, 404);

    let (st_del_404, _, _) = raw_http(
        addr,
        "DELETE",
        "/mcp",
        TOKEN_AGENT_A,
        &[(HEADER_MCP_SESSION_ID, &session_id)],
        None,
    )
    .await;
    assert_eq!(st_del_404, 404);

    server.shutdown_async().await.expect("clean shutdown");
}

#[tokio::test]
async fn http_mcp_anonymous_get_sse_streams_updates_and_closes_on_shutdown() {
    let calls = Arc::new(AtomicUsize::new(0));
    let kernel =
        AgentKernel::mount_with_config(CountedTaskApp::sample(calls), permissive_kernel_config())
            .unwrap();
    let handle = KernelHandle::spawn(kernel);
    let loopback = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    let server = HttpServerHandle::bind(
        loopback,
        handle.clone(),
        HttpGatewayConfig::new()
            .with_authenticator(mcp_auth())
            .with_sse_keep_alive_interval(Duration::from_secs(10)),
    )
    .await
    .expect("bind server");
    let addr = server.local_addr();

    // Invalid query parameter on anonymous GET /mcp returns 400 Bad Request.
    let (st_bad_q, _, _) = raw_http(addr, "GET", "/mcp?bad=1", TOKEN_AGENT_A, &[], None).await;
    assert_eq!(st_bad_q, 400);

    // Connect GET /mcp without Mcp-Session-Id (anonymous stream).
    let mut sse = McpSseClient::connect(addr, "/mcp", TOKEN_AGENT_A, &[]).await;
    assert_eq!(sse.status, 200);
    assert_eq!(
        sse.headers.get("content-type").map(String::as_str),
        Some("text/event-stream; charset=utf-8")
    );

    handle
        .dispatch(ActionRequest::new(
            Actor::human("alice"),
            "task.create",
            json!({ "title": "Anonymous Stream Update" }),
        ))
        .await
        .expect("dispatch ok");

    let note = sse
        .next_json_message(Duration::from_secs(2))
        .await
        .expect("expected update on anonymous GET /mcp SSE stream");
    assert_eq!(note["method"], json!("notifications/resources/updated"));
    assert_eq!(note["params"]["uri"], json!("ironside://semantic/summary"));

    server.shutdown_async().await.expect("clean shutdown");
    assert!(
        sse.next_json_message(Duration::from_secs(2))
            .await
            .is_none(),
        "anonymous SSE stream closes on server shutdown"
    );
}
