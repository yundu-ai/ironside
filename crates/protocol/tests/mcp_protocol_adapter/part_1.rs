use super::*;

#[test]
fn memory_duplex_mcp_covers_handshake_resources_tools_schemas_subscriptions_and_errors() {
    let handle = spawn_taskboard_handle();
    let agent = Actor::agent("claude-agent").with_session("mcp-1");
    let mut adapter = McpServerAdapter::new(handle.clone(), agent);

    handle
        .acquire_edit_lease(
            SemanticKey::new("board/tasks/item:1").unwrap(),
            Actor::human("alice"),
            50,
        )
        .wait()
        .expect("human lease");

    let tp = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";
    let frames = run_memory_duplex(
        &mut adapter,
        &[
            r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}"#,
            r#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#,
            r#"not-valid-json"#,
            r#"{"jsonrpc":"2.0","id":99}"#,
            r#"{"jsonrpc":"2.0","id":2,"method":"unknown/method"}"#,
            r#"{"jsonrpc":"2.0","id":3,"method":"tools/list"}"#,
            r#"{"jsonrpc":"2.0","id":4,"method":"resources/list"}"#,
            r#"{"jsonrpc":"2.0","id":5,"method":"resources/subscribe","params":{"uri":"ironside://semantic/summary"}}"#,
            r#"{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"task.create","arguments":{"title":"New Task","unexpected":1}}}"#,
            r#"{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"admin.wipe","arguments":{}}}"#,
            &format!(
                r#"{{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{{"name":"task.create","arguments":{{"title":"Verified MCP Task"}},"_meta":{{"expected_revision":0,"traceparent":"{tp}"}}}}}}"#
            ),
            r#"{"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"task.create","arguments":{"title":"Stale"},"_meta":{"expected_revision":0}}}"#,
            r#"{"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"task.delete","arguments":{"id":1},"_meta":{"target":"board/tasks/item:1"}}}"#,
            r#"{"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"task.delete","arguments":{"id":2},"_meta":{"target":"board/tasks/item:2"}}}"#,
            r#"{"jsonrpc":"2.0","id":12,"method":"resources/read","params":{"uri":"ironside://semantic/summary"}}"#,
            r#"{"jsonrpc":"2.0","id":13,"method":"resources/read","params":{"uri":"ironside://approvals/pending"}}"#,
            r#"{"jsonrpc":"2.0","id":14,"method":"resources/read","params":{"uri":"ironside://semantic/catch-up/0"}}"#,
            r#"{"jsonrpc":"2.0","id":15,"method":"resources/read","params":{"uri":"ironside://semantic/node/board/tasks"}}"#,
            r#"{"jsonrpc":"2.0","id":16,"method":"server/discover","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"2026-07-28"}}}"#,
            r#"{"jsonrpc":"2.0","id":17,"method":"resources/list","params":{"_meta":{"io.modelcontextprotocol/protocolVersion":"1999-01-01"}}}"#,
        ],
    );

    let find_resp = |id: i64| -> &Value {
        frames
            .iter()
            .find(|f| f.get("id").and_then(Value::as_i64) == Some(id))
            .unwrap_or_else(|| panic!("missing response for id={id}"))
    };

    assert_eq!(MCP_PROTOCOL_VERSION, "2026-07-28");
    assert_eq!(
        find_resp(1)["result"]["protocolVersion"].as_str(),
        Some(MCP_PROTOCOL_VERSION)
    );
    assert_eq!(
        find_resp(16)["result"]["resultType"].as_str(),
        Some("complete")
    );
    assert!(
        find_resp(16)["result"]["supportedVersions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v == "2026-07-28")
    );
    assert_eq!(find_resp(17)["error"]["code"].as_i64(), Some(-32022));

    assert!(
        frames
            .iter()
            .any(|f| f["error"]["code"].as_i64() == Some(ERR_PARSE_ERROR))
    );
    assert_eq!(
        find_resp(99)["error"]["code"].as_i64(),
        Some(ERR_INVALID_REQUEST)
    );
    assert_eq!(
        find_resp(2)["error"]["code"].as_i64(),
        Some(ERR_METHOD_NOT_FOUND)
    );

    let tools = find_resp(3)["result"]["tools"].as_array().unwrap();
    let tool_names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(tool_names.contains(&"task.create"));
    assert!(tool_names.contains(&"task.delete"));
    assert!(!tool_names.contains(&"admin.wipe"));
    for tool in tools {
        validate_meta_schema(&tool["inputSchema"]).expect("tool inputSchema passes Draft 2020-12");
    }

    assert_eq!(
        find_resp(6)["error"]["code"].as_i64(),
        Some(ERR_SCHEMA_VALIDATION)
    );

    assert_eq!(
        find_resp(7)["error"]["code"].as_i64(),
        Some(ERR_PERMISSION_DENIED)
    );

    let dispatch_schema = export_core_schema(CoreSchemaName::DispatchOutcome);
    let call8 = &find_resp(8)["result"]["structuredContent"];
    validate_instance(&dispatch_schema, call8).expect("valid applied DispatchOutcome");
    assert_eq!(call8["state"].as_str(), Some("applied"));

    assert_eq!(
        find_resp(9)["error"]["code"].as_i64(),
        Some(ERR_REVISION_CONFLICT)
    );
    assert_eq!(
        find_resp(10)["error"]["code"].as_i64(),
        Some(ERR_LEASE_CONFLICT)
    );

    let call11 = &find_resp(11)["result"]["structuredContent"];
    validate_instance(&dispatch_schema, call11).expect("valid pending DispatchOutcome");
    assert_eq!(call11["state"].as_str(), Some("pending_approval"));

    let update_notes: Vec<&Value> = frames
        .iter()
        .filter(|f| {
            f.get("method").and_then(Value::as_str) == Some("notifications/resources/updated")
        })
        .collect();
    assert!(
        !update_notes.is_empty(),
        "expected at least one MCP resource update notification"
    );
    assert_eq!(
        update_notes[0]["params"]["uri"].as_str(),
        Some("ironside://semantic/summary")
    );

    let summary_text = find_resp(12)["result"]["contents"][0]["text"]
        .as_str()
        .unwrap();
    let summary_val: Value = serde_json::from_str(summary_text).unwrap();
    validate_instance(
        &export_core_schema(CoreSchemaName::SemanticSummary),
        &summary_val,
    )
    .expect("summary resource passes schema");
    let summary: SemanticSummary = serde_json::from_value(summary_val).unwrap();
    assert_eq!(summary.pending_approvals, 1);

    let approvals_text = find_resp(13)["result"]["contents"][0]["text"]
        .as_str()
        .unwrap();
    let approvals: Vec<Value> = serde_json::from_str(approvals_text).unwrap();
    assert_eq!(approvals.len(), 1);
    validate_instance(
        &export_core_schema(CoreSchemaName::ApprovalRecord),
        &approvals[0],
    )
    .expect("approval record passes schema");

    let catch_up_text = find_resp(14)["result"]["contents"][0]["text"]
        .as_str()
        .unwrap();
    let catch_up_val: Value = serde_json::from_str(catch_up_text).unwrap();
    validate_instance(
        &export_core_schema(CoreSchemaName::CatchUpResponse),
        &catch_up_val,
    )
    .expect("catch-up resource passes schema");

    let subtree_text = find_resp(15)["result"]["contents"][0]["text"]
        .as_str()
        .unwrap();
    let subtree_val: Value = serde_json::from_str(subtree_text).unwrap();
    validate_instance(
        &export_core_schema(CoreSchemaName::SemanticSubtree),
        &subtree_val,
    )
    .expect("subtree resource passes schema");

    let log = handle.action_log().wait().unwrap();
    assert!(
        log.iter().any(|entry| {
            entry.trace.as_ref().and_then(|t| t.traceparent.as_deref()) == Some(tp)
        })
    );
}

#[test]
fn stateless_mcp_2026_07_28_supports_discover_annotations_version_errors_and_legacy_fallback() {
    let policy = CapabilityPolicy::default_deny().with_rule(
        CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Agent,
        })
        .with_action_pattern("*"),
    );
    let config = KernelConfig::default().with_policy(policy);
    let kernel = AgentKernel::mount_with_config(TaskBoardApp::sample(), config).unwrap();
    let handle = KernelHandle::local(kernel);
    let mut adapter = McpServerAdapter::new(handle, Actor::agent("stateless-2026"));

    let requests = [
        json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "server/discover",
            "params": {
                "_meta": { META_PROTOCOL_VERSION: MCP_PROTOCOL_VERSION }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "tools/list",
            "params": {
                "_meta": { META_PROTOCOL_VERSION: MCP_PROTOCOL_VERSION }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 3,
            "method": "tools/call",
            "params": {
                "name": "task.create",
                "arguments": { "title": "Stateless 2026 task" },
                "_meta": { META_PROTOCOL_VERSION: MCP_PROTOCOL_VERSION }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 4,
            "method": "tools/list",
            "params": {
                "_meta": { META_PROTOCOL_VERSION: "1999-01-01" }
            }
        }),
        json!({
            "jsonrpc": "2.0",
            "id": 5,
            "method": "initialize",
            "params": {
                "protocolVersion": MCP_LEGACY_PROTOCOL_VERSION,
                "_meta": { META_PROTOCOL_VERSION: MCP_LEGACY_PROTOCOL_VERSION }
            }
        }),
    ];

    let encoded: Vec<String> = requests
        .iter()
        .map(|r| serde_json::to_string(r).unwrap())
        .collect();
    let refs: Vec<&str> = encoded.iter().map(String::as_str).collect();
    let frames = run_memory_duplex(&mut adapter, &refs);
    let by_id = |id: u64| -> &Value {
        frames
            .iter()
            .find(|f| f.get("id").and_then(Value::as_u64) == Some(id))
            .unwrap()
    };

    // 1. server/discover returns 2026-07-28 DiscoverResult with caching metadata & serverInfo
    let discover = &by_id(1)["result"];
    assert_eq!(discover["resultType"].as_str(), Some("complete"));
    let supported: Vec<&str> = discover["supportedVersions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    assert_eq!(supported, MCP_SUPPORTED_VERSIONS);
    assert!(discover["capabilities"]["extensions"].is_object());
    assert_eq!(discover["ttlMs"].as_u64(), Some(3_600_000));
    assert_eq!(discover["cacheScope"].as_str(), Some("public"));
    assert_eq!(
        discover["_meta"][META_SERVER_INFO]["name"].as_str(),
        Some("ironside-mcp:taskboard.mcp")
    );

    // 2. Stateless tools/list without initialize includes standard MCP annotations & outputSchema
    let tools = by_id(2)["result"]["tools"].as_array().unwrap();
    let delete_tool = tools
        .iter()
        .find(|t| t["name"].as_str() == Some("task.delete"))
        .unwrap();
    assert_eq!(
        delete_tool["annotations"]["destructiveHint"].as_bool(),
        Some(true)
    );
    assert_eq!(
        delete_tool["annotations"]["readOnlyHint"].as_bool(),
        Some(false)
    );
    let create_tool = tools
        .iter()
        .find(|t| t["name"].as_str() == Some("task.create"))
        .unwrap();
    assert_eq!(
        create_tool["annotations"]["destructiveHint"].as_bool(),
        Some(false)
    );
    if let Some(output_schema) = create_tool.get("outputSchema") {
        validate_meta_schema(output_schema).expect("outputSchema passes Draft 2020-12");
    }

    // 3. Stateless tools/call without initialize succeeds with structuredContent
    assert_eq!(
        by_id(3)["result"]["structuredContent"]["state"].as_str(),
        Some("applied")
    );

    // 4. Unsupported version yields -32022 with supportedVersions
    let err4 = &by_id(4)["error"];
    assert_eq!(
        err4["code"].as_i64(),
        Some(ERR_UNSUPPORTED_PROTOCOL_VERSION)
    );
    assert!(err4["data"]["supportedVersions"].is_array());

    // 5. Legacy 2025-03-26 initialize still succeeds
    assert_eq!(
        by_id(5)["result"]["protocolVersion"].as_str(),
        Some(MCP_PROTOCOL_VERSION)
    );
}
