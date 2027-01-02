use super::*;

#[tokio::test]
async fn traceparent_propagation_degradation_hooks_and_tightened_meta_endpoints() {
    let (router, handle, hook) = build_test_harness(1024 * 1024);

    // Valid traceparent echoed on response & persisted into Action Log
    let (st, hdrs, _) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[
            ("Content-Type", "application/json"),
            (HEADER_TRACEPARENT, VALID_TP),
            (HEADER_TRACESTATE, "vendor=abc"),
        ],
        Some(br#"{"params":{"title":"Traced Item"}}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        hdrs.get(HEADER_TRACEPARENT).and_then(|v| v.to_str().ok()),
        Some(VALID_TP)
    );

    // Invalid traceparent degraded safely: business succeeds, no dirty header, no dirty log entry, hook fired
    let (st, hdrs, _) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[
            ("Content-Type", "application/json"),
            (HEADER_TRACEPARENT, INVALID_TP),
            (HEADER_TRACESTATE, "vendor=dirty"),
        ],
        Some(br#"{"params":{"title":"Degraded Trace Item"}}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert!(hdrs.get(HEADER_TRACEPARENT).is_none());

    let log = handle.action_log().await.expect("action log ok");
    assert_eq!(log.len(), 2);
    assert_eq!(log[0].traceparent(), Some(VALID_TP));
    assert_eq!(
        log[0].trace.as_ref().and_then(|t| t.tracestate.as_deref()),
        Some("vendor=abc")
    );
    assert!(log[1].trace.is_none());

    {
        let invalid_recorded = hook.invalid_traces.lock().unwrap();
        assert_eq!(invalid_recorded.len(), 1);
        assert_eq!(invalid_recorded[0].0, "/v1/actions/{action}");
        assert_eq!(
            invalid_recorded[0].1,
            TraceContextError::InvalidTraceParentVersion
        );
    }
    assert!(hook.starts.lock().unwrap().len() >= 2);
    assert!(hook.completes.lock().unwrap().len() >= 2);

    // Tightened /healthz and /openapi.json + LoopbackHeaderAuthenticator
    let kernel2 =
        AgentKernel::mount_with_config(ContractApp::sample(), contract_kernel_config()).unwrap();
    let handle2 = KernelHandle::spawn(kernel2);
    let tight_router = build_router(
        handle2,
        HttpGatewayConfig::new()
            .with_authenticator(LoopbackHeaderAuthenticator)
            .with_public_healthz(false)
            .with_public_openapi(false),
    );

    let (st_h, _, _) = send(&tight_router, Method::GET, "/healthz", None, &[], None).await;
    assert_eq!(st_h, StatusCode::UNAUTHORIZED);
    let (st_o, _, _) = send(&tight_router, Method::GET, "/openapi.json", None, &[], None).await;
    assert_eq!(st_o, StatusCode::UNAUTHORIZED);

    let (st_ok, _, _) = send(
        &tight_router,
        Method::GET,
        "/healthz",
        None,
        &[
            ("X-Ironside-Actor-Kind", "human"),
            ("X-Ironside-Actor-Id", "local-dev"),
        ],
        None,
    )
    .await;
    assert_eq!(st_ok, StatusCode::OK);
}

#[cfg(feature = "otel")]
#[tokio::test]
async fn otel_http_bridge_records_server_spans_child_trace_and_problem_type() {
    use ironside_core::agent::ParsedTraceParent;
    use ironside_protocol::otel::semconv::{
        ATTR_HTTP_RESPONSE_STATUS_CODE, ATTR_HTTP_ROUTE, ATTR_PROBLEM_TYPE,
        EVENT_TRACE_INVALID_CONTEXT, METRIC_TRACE_INVALID_CONTEXT_TOTAL,
    };
    use ironside_protocol::otel::{OtelResourceConfig, OtelTelemetryBundle, span_attr};
    use opentelemetry::trace::{SpanKind, Status};

    let harness = OtelTelemetryBundle::in_memory(OtelResourceConfig::new("http-gateway-otel-test"));
    let kernel =
        AgentKernel::mount_with_config(ContractApp::sample(), contract_kernel_config()).unwrap();
    let handle = KernelHandle::spawn(kernel);
    let router = build_router(
        handle.clone(),
        HttpGatewayConfig::new()
            .with_authenticator(default_authenticator())
            .with_otel_bridge(harness.http_bridge()),
    );

    // 1. Valid traceparent -> HTTP Server span parents under incoming & propagates child span to Action Log
    let (st, hdrs, _) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[
            ("Content-Type", "application/json"),
            (HEADER_TRACEPARENT, VALID_TP),
        ],
        Some(br#"{"params":{"title":"OTel Linked"}}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        hdrs.get(HEADER_TRACEPARENT).and_then(|v| v.to_str().ok()),
        Some(VALID_TP)
    );

    // 2. Invalid traceparent + 409 RevisionConflict -> problem_type + invalid trace metric/event
    let (st, _, _) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[
            ("Content-Type", "application/json"),
            (HEADER_TRACEPARENT, INVALID_TP),
        ],
        Some(br#"{"params":{"title":"Conflict"},"expected_revision":0}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::CONFLICT);

    let log = handle.action_log().await.expect("action log");
    let persisted_tp = log[0]
        .traceparent()
        .expect("child traceparent in action log");
    let parsed_child = ParsedTraceParent::parse(persisted_tp).expect("canonical child traceparent");
    assert_eq!(
        parsed_child.trace_id_hex(),
        "4bf92f3577b34da6a3ce929d0e0e4736"
    );
    assert_ne!(parsed_child.parent_id_hex(), "00f067aa0ba902b7");

    harness.flush().expect("flush otel");
    let spans = harness.finished_spans();
    assert_eq!(spans.len(), 2);

    let ok_span = &spans[0];
    assert_eq!(ok_span.name, "POST /v1/actions/{action}");
    assert_eq!(ok_span.span_kind, SpanKind::Server);
    assert_eq!(ok_span.status, Status::Ok);
    assert_eq!(
        span_attr(ok_span, ATTR_HTTP_ROUTE).as_deref(),
        Some("/v1/actions/{action}")
    );
    assert_eq!(
        span_attr(ok_span, ATTR_HTTP_RESPONSE_STATUS_CODE).as_deref(),
        Some("200")
    );
    assert_eq!(
        ok_span.span_context.span_id().to_string(),
        parsed_child.parent_id_hex()
    );

    let conflict_span = &spans[1];
    assert_eq!(
        span_attr(conflict_span, ATTR_PROBLEM_TYPE).as_deref(),
        Some(PROBLEM_REVISION_CONFLICT)
    );
    assert!(
        conflict_span
            .events
            .iter()
            .any(|e| e.name == EVENT_TRACE_INVALID_CONTEXT)
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_TRACE_INVALID_CONTEXT_TOTAL,
            &[
                ("ironside.protocol", "http"),
                ("ironside.trace.field", "traceparent"),
            ],
        ),
        1
    );
    harness.shutdown().expect("shutdown otel");
}

#[cfg(feature = "mcp")]
#[tokio::test]
async fn streamable_http_mcp_2026_07_28_handles_discover_headers_caching_and_version_errors() {
    let (router, _handle, _hook) = build_test_harness(1024 * 1024);

    // 1. server/discover via POST /mcp returns cacheable DiscoverResult
    let discover_body = serde_json::to_vec(&json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": "server/discover",
        "params": {}
    }))
    .unwrap();
    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/mcp",
        Some(TOKEN_AGENT),
        &[
            ("Content-Type", "application/json"),
            ("MCP-Protocol-Version", "2026-07-28"),
            ("Mcp-Method", "server/discover"),
        ],
        Some(discover_body),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        hdrs.get("mcp-protocol-version")
            .and_then(|v| v.to_str().ok()),
        Some("2026-07-28")
    );
    assert_eq!(
        hdrs.get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("public, max-age=3600")
    );
    let resp = parse_json(&bytes);
    assert_eq!(resp["result"]["resultType"].as_str(), Some("complete"));
    assert_eq!(resp["result"]["cacheScope"].as_str(), Some("public"));

    // 2. Unsupported MCP-Protocol-Version header returns -32022 and no-store
    let list_body = serde_json::to_vec(&json!({
        "jsonrpc": "2.0",
        "id": 2,
        "method": "tools/list",
        "params": {}
    }))
    .unwrap();
    let (st2, hdrs2, bytes2) = send(
        &router,
        Method::POST,
        "/mcp",
        Some(TOKEN_AGENT),
        &[
            ("Content-Type", "application/json"),
            ("MCP-Protocol-Version", "1999-01-01"),
        ],
        Some(list_body),
    )
    .await;
    assert_eq!(st2, StatusCode::OK);
    assert_eq!(
        hdrs2
            .get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("no-store")
    );
    let err2 = parse_json(&bytes2);
    assert_eq!(err2["error"]["code"].as_i64(), Some(-32022));
    assert!(err2["error"]["data"]["supportedVersions"].is_array());

    // 3. Mismatched Mcp-Method header returns -32602
    let mismatch_body = serde_json::to_vec(&json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "ping",
        "params": {}
    }))
    .unwrap();
    let (st3, _hdrs3, bytes3) = send(
        &router,
        Method::POST,
        "/mcp",
        Some(TOKEN_AGENT),
        &[
            ("Content-Type", "application/json"),
            ("Mcp-Method", "tools/list"),
        ],
        Some(mismatch_body),
    )
    .await;
    assert_eq!(st3, StatusCode::OK);
    let err3 = parse_json(&bytes3);
    assert_eq!(err3["error"]["code"].as_i64(), Some(-32602));
}
