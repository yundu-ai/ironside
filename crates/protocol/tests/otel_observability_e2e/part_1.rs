use super::*;

#[test]
fn seam_a_memory_duplex_mcp_four_hop_trace_stages_conflicts_and_metrics() {
    let app = BoardApp::sample();
    let meta = app.metadata();
    let harness = OtelTelemetryBundle::in_memory(
        OtelResourceConfig::new("ironside-e2e-mcp").with_app_metadata(&meta),
    );
    let kernel = AgentKernel::mount_with_config(app, board_config())
        .unwrap()
        .with_trace_observer(harness.kernel_observer() as Arc<dyn KernelTraceObserver>);
    let handle = KernelHandle::spawn(kernel);

    handle
        .acquire_edit_lease(
            SemanticKey::new("board/tasks/item:1").unwrap(),
            Actor::human("alice"),
            50,
        )
        .wait()
        .expect("acquire human edit lease");

    let agent = Actor::agent("mcp-agent").with_session("mcp-e2e-1");
    let mut adapter = McpServerAdapter::with_telemetry(
        handle.clone(),
        agent,
        harness.protocol_telemetry() as Arc<dyn ProtocolTelemetry>,
    );

    let ts = "vendor=ok,ironside=v1";
    let frames = run_memory_duplex(
        &mut adapter,
        &[
            format!(
                r#"{{"jsonrpc":"2.0","id":1,"method":"resources/subscribe","params":{{"uri":"ironside://semantic/node/board/tasks","_meta":{{"traceparent":"{EXT_TP_A}","tracestate":"{ts}"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":2,"method":"resources/read","params":{{"uri":"ironside://semantic/node/board/tasks","_meta":{{"traceparent":"{EXT_TP_A}","tracestate":"{ts}"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":3,"method":"resources/read","params":{{"uri":"ironside://semantic/catch-up/0","_meta":{{"traceparent":"{EXT_TP_A}"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":4,"method":"tools/call","params":{{"name":"task.create","arguments":{{"title":"MCP Traced Task"}},"_meta":{{"expected_revision":0,"traceparent":"{EXT_TP_A}","tracestate":"{ts}"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":5,"method":"tools/call","params":{{"name":"task.create","arguments":{{"title":"Bad","extra":1}},"_meta":{{"traceparent":"{EXT_TP_A}"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":6,"method":"tools/call","params":{{"name":"admin.wipe","arguments":{{}},"_meta":{{"traceparent":"{EXT_TP_A}"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":7,"method":"tools/call","params":{{"name":"task.create","arguments":{{"title":"Stale"}},"_meta":{{"expected_revision":0,"traceparent":"{EXT_TP_A}"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":8,"method":"tools/call","params":{{"name":"task.delete","arguments":{{"id":1}},"_meta":{{"target":"board/tasks/item:1","traceparent":"{EXT_TP_A}"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":9,"method":"resources/unsubscribe","params":{{"uri":"ironside://semantic/node/board/tasks","_meta":{{"traceparent":"{EXT_TP_A}"}}}}}}"#
            ),
        ],
    );

    let find_resp = |id: i64| -> &Value {
        frames
            .iter()
            .find(|f| f.get("id").and_then(Value::as_i64) == Some(id))
            .unwrap_or_else(|| panic!("missing json-rpc response for id={id}"))
    };
    assert_eq!(
        find_resp(4)["result"]["structuredContent"]["state"].as_str(),
        Some("applied")
    );
    assert_eq!(
        find_resp(5)["error"]["code"].as_i64(),
        Some(ERR_SCHEMA_VALIDATION)
    );
    assert_eq!(
        find_resp(6)["error"]["code"].as_i64(),
        Some(ERR_PERMISSION_DENIED)
    );
    assert_eq!(
        find_resp(7)["error"]["code"].as_i64(),
        Some(ERR_REVISION_CONFLICT)
    );
    assert_eq!(
        find_resp(8)["error"]["code"].as_i64(),
        Some(ERR_LEASE_CONFLICT)
    );

    harness.flush().expect("flush metrics");
    let spans = harness.finished_spans();

    // Verify normalized low-cardinality MCP resource templates on subscribe & reads.
    let sub_spans: Vec<_> = spans
        .iter()
        .filter(|s| s.name == SPAN_MCP_RESOURCES_SUBSCRIBE)
        .collect();
    assert_eq!(sub_spans.len(), 2);
    assert_eq!(
        span_attr(sub_spans[0], ATTR_MCP_RESOURCE_TEMPLATE).as_deref(),
        Some("ironside://semantic/node/{semantic_key}")
    );
    assert_eq!(sub_spans[0].parent_span_id.to_string(), EXT_SPAN_ID_A);

    let read_spans: Vec<_> = spans
        .iter()
        .filter(|s| s.name == SPAN_MCP_RESOURCES_READ)
        .collect();
    assert_eq!(read_spans.len(), 2);
    assert_eq!(
        span_attr(read_spans[0], ATTR_MCP_RESOURCE_TEMPLATE).as_deref(),
        Some("ironside://semantic/node/{semantic_key}")
    );
    assert_eq!(
        span_attr(read_spans[1], ATTR_MCP_RESOURCE_TEMPLATE).as_deref(),
        Some("ironside://semantic/catch-up/{last_revision}")
    );

    // Verify 4-hop continuous trace: external -> MCP tools/call -> Kernel action -> ActionLogEntry.
    let mcp_ok_span = spans
        .iter()
        .find(|s| {
            s.name == SPAN_MCP_TOOLS_CALL
                && span_attr(s, ATTR_ACTION_OUTCOME).as_deref() == Some("applied")
        })
        .expect("applied MCP tools/call span");
    assert_eq!(mcp_ok_span.span_kind, SpanKind::Server);
    assert_eq!(mcp_ok_span.status, Status::Ok);
    assert_eq!(
        mcp_ok_span.span_context.trace_id().to_string(),
        EXT_TRACE_ID_A
    );
    assert_eq!(mcp_ok_span.parent_span_id.to_string(), EXT_SPAN_ID_A);

    let kernel_ok_span = spans
        .iter()
        .find(|s| {
            s.name == SPAN_KERNEL_ACTION
                && span_attr(s, ATTR_ACTION_OUTCOME).as_deref() == Some("applied")
        })
        .expect("applied kernel action span");
    assert_eq!(kernel_ok_span.span_kind, SpanKind::Internal);
    assert_eq!(kernel_ok_span.status, Status::Ok);
    assert_eq!(
        kernel_ok_span.span_context.trace_id(),
        mcp_ok_span.span_context.trace_id()
    );
    assert_eq!(
        kernel_ok_span.parent_span_id,
        mcp_ok_span.span_context.span_id()
    );

    let stage_names: Vec<&str> = kernel_ok_span
        .events
        .iter()
        .map(|e| e.name.as_ref())
        .collect();
    assert_eq!(
        stage_names,
        vec![
            EVENT_STAGE_VALIDATE,
            EVENT_STAGE_CAPABILITY,
            EVENT_STAGE_CONCURRENCY,
            EVENT_STAGE_EDIT_LEASE,
            EVENT_STAGE_APPROVAL_GATE,
            EVENT_STAGE_COMMIT,
        ]
    );

    let log = handle.action_log().wait().expect("action log");
    let expected_tp = format!(
        "00-{}-{}-01",
        EXT_TRACE_ID_A,
        kernel_ok_span.span_context.span_id()
    );
    assert_eq!(log[0].traceparent(), Some(expected_tp.as_str()));
    assert_eq!(
        log[0].trace.as_ref().and_then(|t| t.tracestate.as_deref()),
        Some(ts)
    );

    // Schema validation error stays at MCP Server boundary (Status::Unset, no kernel span).
    let schema_err_span = spans
        .iter()
        .find(|s| {
            s.name == SPAN_MCP_TOOLS_CALL
                && span_attr(s, ATTR_SCHEMA_VALIDATION).as_deref() == Some("failed")
        })
        .expect("schema failure MCP span");
    assert_eq!(schema_err_span.status, Status::Unset);
    assert_eq!(
        span_attr(schema_err_span, ATTR_ERROR_TYPE).as_deref(),
        Some("schema_validation_failed")
    );

    // PermissionDenied, RevisionConflict, LeaseConflict: Server span Unset vs Kernel span Error.
    for expected_err in ["permission_denied", "revision_conflict", "lease_conflict"] {
        let server_span = spans
            .iter()
            .find(|s| {
                s.name == SPAN_MCP_TOOLS_CALL
                    && span_attr(s, ATTR_ERROR_TYPE).as_deref() == Some(expected_err)
            })
            .unwrap_or_else(|| panic!("missing MCP span for {expected_err}"));
        assert_eq!(server_span.status, Status::Unset);

        let kernel_span = spans
            .iter()
            .find(|s| {
                s.name == SPAN_KERNEL_ACTION
                    && span_attr(s, ATTR_ERROR_TYPE).as_deref() == Some(expected_err)
            })
            .unwrap_or_else(|| panic!("missing kernel span for {expected_err}"));
        assert!(matches!(kernel_span.status, Status::Error { .. }));
        assert_eq!(
            kernel_span.parent_span_id,
            server_span.span_context.span_id()
        );
    }

    // Assert exact core metric counts across all 4 kernel dispatches.
    assert_eq!(
        harness.counter_sum(
            METRIC_KERNEL_ACTIONS_TOTAL,
            &[("ironside.action.outcome", "applied")],
        ),
        1
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_KERNEL_ACTIONS_TOTAL,
            &[("ironside.action.outcome", "rejected")],
        ),
        3
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_KERNEL_CONFLICTS_TOTAL,
            &[("ironside.conflict.kind", "revision")],
        ),
        1
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_KERNEL_CONFLICTS_TOTAL,
            &[("ironside.conflict.kind", "edit_lease")],
        ),
        1
    );
    assert_eq!(
        harness.histogram_count(METRIC_KERNEL_ACTION_DURATION, &[]),
        4
    );

    harness.shutdown().expect("shutdown");
}
