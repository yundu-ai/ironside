use super::*;

#[test]
fn shared_action_cache_and_stateless_handler_reuse_validators_on_all_targets() {
    let calls = Arc::new(AtomicUsize::new(0));
    let kernel = AgentKernel::mount_with_config(
        CountedTaskApp::sample(Arc::clone(&calls)),
        permissive_kernel_config(),
    )
    .expect("mount");
    let handle = KernelHandle::local(kernel);
    let cache = Arc::new(McpActionCache::new());

    let stateless = McpServerAdapter::with_shared_cache(
        handle.clone(),
        Actor::system("stateless"),
        Arc::clone(&cache),
        Arc::new(NoopProtocolTelemetry),
    );
    let mut session = McpServerAdapter::with_shared_cache(
        handle,
        Actor::agent("session-agent"),
        cache,
        Arc::new(NoopProtocolTelemetry),
    );

    let baseline = calls.load(Ordering::SeqCst);
    for idx in 1..=3 {
        let req = JsonRpcRequest {
            jsonrpc: "2.0".into(),
            id: Some(json!(idx)),
            method: "tools/call".into(),
            params: Some(json!({
                "name": "task.create",
                "arguments": { "title": "" }
            })),
        };
        let resp = stateless
            .handle_stateless_request(&Actor::agent(format!("a-{idx}")), req)
            .expect("response");
        assert_eq!(resp.error.as_ref().map(|e| e.code), Some(-32006));
    }
    assert_eq!(
        calls.load(Ordering::SeqCst) - baseline,
        1,
        "shared cache should load action schemas once across stateless calls"
    );

    let session_req = JsonRpcRequest {
        jsonrpc: "2.0".into(),
        id: Some(json!(99)),
        method: "tools/call".into(),
        params: Some(json!({
            "name": "task.create",
            "arguments": { "title": "" }
        })),
    };
    let resp = session.handle_request(session_req).expect("response");
    assert_eq!(resp.error.as_ref().map(|e| e.code), Some(-32006));
    assert_eq!(
        calls.load(Ordering::SeqCst) - baseline,
        1,
        "session adapter sharing McpActionCache should not reload schemas"
    );
}

#[cfg(not(target_arch = "wasm32"))]
#[test]
fn stdio_push_flushes_resource_updates_while_client_is_idle_without_eof() {
    let calls = Arc::new(AtomicUsize::new(0));
    let kernel =
        AgentKernel::mount_with_config(CountedTaskApp::sample(calls), permissive_kernel_config())
            .expect("mount");
    let handle = KernelHandle::spawn(kernel);

    let (mut client_to_server_tx, server_rx) = blocking_pipe();
    let (server_tx, client_from_server_rx) = blocking_pipe();

    let server_handle = handle.clone();
    let server_thread = std::thread::spawn(move || {
        let mut adapter = McpServerAdapter::new(server_handle, Actor::agent("stdio-push-agent"));
        serve_stream_with_push(&mut adapter, BufReader::new(server_rx), server_tx)
    });

    // 1. Subscribe over the open pipe and wait for subscription acknowledgement.
    writeln!(
        client_to_server_tx,
        r#"{{"jsonrpc":"2.0","id":1,"method":"resources/subscribe","params":{{"uri":"ironside://semantic/summary"}}}}"#
    )
    .unwrap();
    client_to_server_tx.flush().unwrap();

    let sub_line = client_from_server_rx
        .read_line_timeout(Duration::from_secs(2))
        .expect("expected subscribe response");
    let sub_resp: Value = serde_json::from_str(&sub_line).unwrap();
    assert_eq!(sub_resp["id"], json!(1));
    assert!(sub_resp["error"].is_null());

    // 2. Keep client_to_server_tx OPEN and silent! Trigger external kernel mutation.
    let outcome = handle
        .dispatch(ActionRequest::new(
            Actor::human("alice"),
            "task.create",
            json!({ "title": "Async Push Task" }),
        ))
        .wait()
        .expect("external dispatch succeeds");
    assert!(matches!(
        outcome,
        ironside_core::agent::DispatchOutcome::Applied(_)
    ));

    // 3. Notification MUST arrive promptly while client is idle waiting (no second request, no EOF).
    let pushed_line = client_from_server_rx
        .read_line_timeout(Duration::from_secs(2))
        .expect("expected pushed notification while client stdin remains open and idle");
    let pushed: Value = serde_json::from_str(&pushed_line).unwrap();
    assert_eq!(
        pushed["method"].as_str(),
        Some("notifications/resources/updated")
    );
    assert_eq!(
        pushed["params"]["uri"].as_str(),
        Some("ironside://semantic/summary")
    );
    assert_eq!(pushed["params"]["_meta"]["revision"], json!(1));

    // 4. Unsubscribe over the same persistent stream and verify subsequent mutations are NOT pushed.
    writeln!(
        client_to_server_tx,
        r#"{{"jsonrpc":"2.0","id":2,"method":"resources/unsubscribe","params":{{"uri":"ironside://semantic/summary"}}}}"#
    )
    .unwrap();
    client_to_server_tx.flush().unwrap();
    let unsub_line = client_from_server_rx
        .read_line_timeout(Duration::from_secs(2))
        .expect("expected unsubscribe response");
    let unsub_resp: Value = serde_json::from_str(&unsub_line).unwrap();
    assert_eq!(unsub_resp["id"], json!(2));

    handle
        .dispatch(ActionRequest::new(
            Actor::human("alice"),
            "task.create",
            json!({ "title": "Silent After Unsubscribe" }),
        ))
        .wait()
        .expect("second external dispatch succeeds");
    assert!(
        client_from_server_rx
            .read_line_timeout(Duration::from_millis(120))
            .is_none(),
        "no notification should be pushed after unsubscribe"
    );

    // 5. Closing stdin triggers clean EOF shutdown.
    drop(client_to_server_tx);
    server_thread
        .join()
        .expect("server thread joined")
        .expect("serve_stream_with_push exited cleanly");
}

#[cfg(unix)]
#[test]
fn unix_socket_mcp_pushes_notifications_while_client_is_idle() {
    use ironside_protocol::mcp::serve_unix_socket;
    use std::io::BufRead;
    use std::os::unix::net::UnixStream;

    let calls = Arc::new(AtomicUsize::new(0));
    let kernel =
        AgentKernel::mount_with_config(CountedTaskApp::sample(calls), permissive_kernel_config())
            .expect("mount");
    let handle = KernelHandle::spawn(kernel);

    let sock_path = std::env::temp_dir().join(format!(
        "ironside-mcp-push-test-{}-{}.sock",
        std::process::id(),
        Instant::now().elapsed().as_nanos()
    ));
    let server_sock = sock_path.clone();
    let server_handle = handle.clone();
    let server_thread = std::thread::spawn(move || {
        let mut adapter = McpServerAdapter::new(server_handle, Actor::agent("unix-push-agent"));
        serve_unix_socket(&mut adapter, &server_sock)
    });

    // Wait briefly until listener socket exists.
    let mut client = None;
    for _ in 0..50 {
        if let Ok(s) = UnixStream::connect(&sock_path) {
            client = Some(s);
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let mut client = client.expect("connect to unix socket");
    client
        .set_read_timeout(Some(Duration::from_secs(2)))
        .unwrap();
    let mut reader = BufReader::new(client.try_clone().unwrap());

    writeln!(
        client,
        r#"{{"jsonrpc":"2.0","id":1,"method":"resources/subscribe","params":{{"uri":"ironside://semantic/tree"}}}}"#
    )
    .unwrap();
    client.flush().unwrap();

    let mut line = String::new();
    reader.read_line(&mut line).unwrap();
    let resp: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(resp["id"], json!(1));

    // Trigger mutation while socket stays open and silent.
    handle
        .dispatch(ActionRequest::new(
            Actor::human("alice"),
            "task.create",
            json!({ "title": "Unix Socket Push" }),
        ))
        .wait()
        .expect("dispatch ok");

    line.clear();
    reader
        .read_line(&mut line)
        .expect("expected pushed notification over unix socket");
    let note: Value = serde_json::from_str(&line).unwrap();
    assert_eq!(
        note["method"].as_str(),
        Some("notifications/resources/updated")
    );
    assert_eq!(
        note["params"]["uri"].as_str(),
        Some("ironside://semantic/tree")
    );

    drop(reader);
    drop(client);
    server_thread.join().unwrap().expect("unix server clean");
    let _ = std::fs::remove_file(&sock_path);
}
