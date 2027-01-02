use super::*;

#[tokio::test]
async fn http_mcp_stateless_requests_reuse_shared_compiled_schema_cache() {
    let calls = Arc::new(AtomicUsize::new(0));
    let kernel = AgentKernel::mount_with_config(
        CountedTaskApp::sample(Arc::clone(&calls)),
        permissive_kernel_config(),
    )
    .unwrap();
    let handle = KernelHandle::spawn(kernel);
    let loopback = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    let server = HttpServerHandle::bind(
        loopback,
        handle,
        HttpGatewayConfig::new().with_authenticator(mcp_auth()),
    )
    .await
    .expect("bind server");
    let addr = server.local_addr();

    // Stateless server/discover without session ID stays cacheable and issues no session header.
    let discover = json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "server/discover",
        "params": {}
    })
    .to_string();
    let (st, hdrs, _) = raw_http(addr, "POST", "/mcp", TOKEN_AGENT_A, &[], Some(&discover)).await;
    assert_eq!(st, 200);
    assert_eq!(
        hdrs.get("cache-control").map(String::as_str),
        Some("public, max-age=3600")
    );
    assert!(!hdrs.contains_key(HEADER_MCP_SESSION_ID));

    let baseline_after_mount = calls.load(Ordering::SeqCst);

    // 1. Multiple schema-rejected stateless tools/call requests across different actors:
    // validation fails before kernel.dispatch(), so kernel.actions() is queried ONLY ONCE
    // to populate the shared compiled McpActionCache and 0 times thereafter.
    for idx in 1..=4 {
        let token = if idx % 2 == 0 {
            TOKEN_AGENT_B
        } else {
            TOKEN_AGENT_A
        };
        let bad = json!({
            "jsonrpc": "2.0",
            "id": idx,
            "method": "tools/call",
            "params": {
                "name": "task.create",
                "arguments": { "title": "" }
            }
        })
        .to_string();
        let (st_bad, hdrs_bad, raw_bad) =
            raw_http(addr, "POST", "/mcp", token, &[], Some(&bad)).await;
        assert_eq!(st_bad, 200);
        assert!(!hdrs_bad.contains_key(HEADER_MCP_SESSION_ID));
        let resp_bad: Value = serde_json::from_str(&raw_bad).unwrap();
        assert_eq!(resp_bad["error"]["code"], json!(-32006));
    }
    assert_eq!(
        calls.load(Ordering::SeqCst) - baseline_after_mount,
        1,
        "shared MCP schema cache should compile actions once across 4 stateless calls"
    );

    // 2. Valid stateless tools/call requests succeed without handshake and without reloading MCP cache.
    let before_valid_calls = calls.load(Ordering::SeqCst);
    for idx in 1..=3 {
        let token = if idx % 2 == 0 {
            TOKEN_AGENT_B
        } else {
            TOKEN_AGENT_A
        };
        let body = json!({
            "jsonrpc": "2.0",
            "id": idx + 10,
            "method": "tools/call",
            "params": {
                "name": "task.create",
                "arguments": { "title": format!("Stateless #{idx}") }
            }
        })
        .to_string();
        let (st, hdrs, raw_body) = raw_http(addr, "POST", "/mcp", token, &[], Some(&body)).await;
        assert_eq!(st, 200);
        assert!(!hdrs.contains_key(HEADER_MCP_SESSION_ID));
        let resp: Value = serde_json::from_str(&raw_body).unwrap();
        assert_eq!(
            resp["result"]["structuredContent"]["state"],
            json!("applied")
        );
    }
    // Each applied dispatch queries app.actions() once inside AgentKernel::dispatch;
    // the MCP layer adds zero extra action fetches or schema compilations.
    assert_eq!(
        calls.load(Ordering::SeqCst) - before_valid_calls,
        3,
        "stateless tools/call should hit cached validator without extra kernel.actions() reloads"
    );

    // 3. A newly created stateful session reuses the exact same shared action schema cache.
    let init = json!({"jsonrpc":"2.0","id":100,"method":"initialize","params":{}}).to_string();
    let (_, init_hdrs, _) = raw_http(addr, "POST", "/mcp", TOKEN_AGENT_A, &[], Some(&init)).await;
    let sid = init_hdrs.get(HEADER_MCP_SESSION_ID).unwrap().clone();
    let before_stateful_validation = calls.load(Ordering::SeqCst);
    let stateful_bad = json!({
        "jsonrpc": "2.0",
        "id": 101,
        "method": "tools/call",
        "params": { "name": "task.create", "arguments": { "title": "" } }
    })
    .to_string();
    let (st_sc, _, raw_sc) = raw_http(
        addr,
        "POST",
        "/mcp",
        TOKEN_AGENT_A,
        &[(HEADER_MCP_SESSION_ID, &sid)],
        Some(&stateful_bad),
    )
    .await;
    assert_eq!(st_sc, 200);
    assert_eq!(
        serde_json::from_str::<Value>(&raw_sc).unwrap()["error"]["code"],
        json!(-32006)
    );
    assert_eq!(
        calls.load(Ordering::SeqCst) - before_stateful_validation,
        0,
        "stateful session should reuse the gateway's shared compiled action schema cache"
    );

    // 4. DELETE /mcp without Mcp-Session-Id returns 400 Bad Request; notification with session returns 202.
    let (st_missing_sid, _, _) = raw_http(addr, "DELETE", "/mcp", TOKEN_AGENT_A, &[], None).await;
    assert_eq!(st_missing_sid, 400);

    let notify_body =
        json!({"jsonrpc":"2.0","method":"notifications/initialized","params":{}}).to_string();
    let (st_notify, hdrs_notify, _) = raw_http(
        addr,
        "POST",
        "/mcp",
        TOKEN_AGENT_A,
        &[(HEADER_MCP_SESSION_ID, &sid)],
        Some(&notify_body),
    )
    .await;
    assert_eq!(st_notify, 202);
    assert_eq!(
        hdrs_notify.get(HEADER_MCP_SESSION_ID).map(String::as_str),
        Some(sid.as_str())
    );

    server.shutdown_async().await.expect("clean shutdown");
}

#[tokio::test]
async fn http_mcp_session_store_enforces_max_sessions_and_idle_ttl_eviction() {
    let calls = Arc::new(AtomicUsize::new(0));
    let kernel =
        AgentKernel::mount_with_config(CountedTaskApp::sample(calls), permissive_kernel_config())
            .unwrap();
    let handle = KernelHandle::spawn(kernel);
    let loopback = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 0);
    let server = HttpServerHandle::bind(
        loopback,
        handle,
        HttpGatewayConfig::new()
            .with_authenticator(mcp_auth())
            .with_mcp_max_sessions(2)
            .with_mcp_session_idle_ttl(Duration::from_millis(80)),
    )
    .await
    .expect("bind server");
    let addr = server.local_addr();

    let init = json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}).to_string();
    let ping = json!({"jsonrpc":"2.0","id":2,"method":"ping","params":{}}).to_string();

    // Create session 1 and session 2 (fills max_sessions = 2).
    let (_, h1, _) = raw_http(addr, "POST", "/mcp", TOKEN_AGENT_A, &[], Some(&init)).await;
    let s1 = h1.get(HEADER_MCP_SESSION_ID).unwrap().clone();
    tokio::time::sleep(Duration::from_millis(10)).await;
    let (_, h2, _) = raw_http(addr, "POST", "/mcp", TOKEN_AGENT_A, &[], Some(&init)).await;
    let s2 = h2.get(HEADER_MCP_SESSION_ID).unwrap().clone();
    assert_ne!(s1, s2);

    // Creating session 3 evicts the least-recently-used session (s1).
    tokio::time::sleep(Duration::from_millis(10)).await;
    let (_, h3, _) = raw_http(addr, "POST", "/mcp", TOKEN_AGENT_A, &[], Some(&init)).await;
    let s3 = h3.get(HEADER_MCP_SESSION_ID).unwrap().clone();

    let (st_s1, _, _) = raw_http(
        addr,
        "POST",
        "/mcp",
        TOKEN_AGENT_A,
        &[(HEADER_MCP_SESSION_ID, &s1)],
        Some(&ping),
    )
    .await;
    assert_eq!(
        st_s1, 404,
        "LRU session s1 should be evicted at max_sessions=2"
    );

    let (st_s2, _, _) = raw_http(
        addr,
        "POST",
        "/mcp",
        TOKEN_AGENT_A,
        &[(HEADER_MCP_SESSION_ID, &s2)],
        Some(&ping),
    )
    .await;
    assert_eq!(st_s2, 200);

    let (st_s3, _, _) = raw_http(
        addr,
        "POST",
        "/mcp",
        TOKEN_AGENT_A,
        &[(HEADER_MCP_SESSION_ID, &s3)],
        Some(&ping),
    )
    .await;
    assert_eq!(st_s3, 200);

    // Wait past idle TTL (80ms) -> both s2 and s3 expire and return 404.
    tokio::time::sleep(Duration::from_millis(110)).await;
    let (st_s2_expired, _, _) = raw_http(
        addr,
        "POST",
        "/mcp",
        TOKEN_AGENT_A,
        &[(HEADER_MCP_SESSION_ID, &s2)],
        Some(&ping),
    )
    .await;
    assert_eq!(
        st_s2_expired, 404,
        "idle session s2 should expire after TTL"
    );

    let (st_s3_expired, _, _) = raw_http(
        addr,
        "DELETE",
        "/mcp",
        TOKEN_AGENT_A,
        &[(HEADER_MCP_SESSION_ID, &s3)],
        None,
    )
    .await;
    assert_eq!(
        st_s3_expired, 404,
        "idle session s3 should expire after TTL"
    );

    server.shutdown_async().await.expect("clean shutdown");
}
