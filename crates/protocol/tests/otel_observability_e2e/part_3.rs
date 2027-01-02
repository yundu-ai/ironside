use super::*;

#[test]
fn seam_c_redacts_secret_sentinel_and_safely_degrades_invalid_w3c_headers() {
    let envelope_schema = cli_envelope_schema();
    let app = BoardApp::sample();
    let meta = app.metadata();
    let harness = OtelTelemetryBundle::in_memory(
        OtelResourceConfig::new("ironside-e2e-security").with_app_metadata(&meta),
    );
    let kernel = AgentKernel::mount_with_config(app, board_config())
        .unwrap()
        .with_trace_observer(harness.kernel_observer() as Arc<dyn KernelTraceObserver>);
    let handle = KernelHandle::spawn(kernel);
    let telemetry = harness.protocol_telemetry();

    let agent = Actor::agent("sec-agent").with_session("sec-1");
    let mut adapter = McpServerAdapter::with_telemetry(
        handle.clone(),
        agent,
        Arc::clone(&telemetry) as Arc<dyn ProtocolTelemetry>,
    );

    let oversized_ts = format!(
        "ok=1,BADKEY={SENTINEL},{}",
        (0..40)
            .map(|i| format!("k{i}=vvvvvvvvvvvvvvvvvvv{i}"))
            .collect::<Vec<_>>()
            .join(",")
    );

    // 1. MCP version=ff, 2. MCP all-zero trace-id, 3. MCP valid traceparent + malformed/oversized tracestate.
    let frames = run_memory_duplex(
        &mut adapter,
        &[
            format!(
                r#"{{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{{"name":"task.create","arguments":{{"title":"T1 {SENTINEL}"}},"_meta":{{"traceparent":"ff-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01","tracestate":"rojo=1"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":2,"method":"tools/call","params":{{"name":"task.create","arguments":{{"title":"T2 {SENTINEL}"}},"_meta":{{"traceparent":"00-00000000000000000000000000000000-00f067aa0ba902b7-01"}}}}}}"#
            ),
            format!(
                r#"{{"jsonrpc":"2.0","id":3,"method":"tools/call","params":{{"name":"task.create","arguments":{{"title":"T3 {SENTINEL}"}},"_meta":{{"traceparent":"{EXT_TP_A}","tracestate":"{oversized_ts}"}}}}}}"#
            ),
        ],
    );
    for id in [1i64, 2, 3] {
        let resp = frames
            .iter()
            .find(|f| f.get("id").and_then(Value::as_i64) == Some(id))
            .unwrap();
        assert_eq!(
            resp["result"]["structuredContent"]["state"].as_str(),
            Some("applied"),
            "invalid trace header must never block MCP action id={id}"
        );
    }

    // 4. CLI all-zero parent-id & 5. CLI uppercase hex (both under --json verifying clean stdout).
    for bad_tp in [
        "00-4bf92f3577b34da6a3ce929d0e0e4736-0000000000000000-01",
        "00-4BF92F3577B34DA6A3CE929D0E0E4736-00f067aa0ba902b7-01",
    ] {
        let params = format!(r#"{{"title":"CLI {SENTINEL}"}}"#);
        let (code, out, _) = run_cli(
            &handle,
            telemetry.as_ref(),
            &[
                "ironside-headless",
                "--json",
                "--traceparent",
                bad_tp,
                "invoke",
                "task.create",
                "--params",
                &params,
            ],
        );
        assert_eq!(code, EXIT_OK);
        let env: Value = serde_json::from_str(out.trim()).expect("pure JSON stdout");
        validate_instance(&envelope_schema, &env).unwrap();
    }

    // Verify all 5 business actions committed & Revision reached 5.
    let log = handle.action_log().wait().expect("action log");
    assert_eq!(log.len(), 5);
    assert_eq!(handle.snapshot().wait().revision, Revision::new(5));

    // Invalid traceparent cases (entries 0, 1, 3, 4) persist `trace == None`.
    for idx in [0usize, 1, 3, 4] {
        assert!(
            log[idx].trace.is_none(),
            "entry {idx} with invalid traceparent must persist trace == None"
        );
    }

    // Entry 2 (valid traceparent + malformed/oversized tracestate) preserves valid canonical traceparent & sanitized tracestate.
    let entry2_trace = log[2].trace.as_ref().expect("entry 2 retains valid trace");
    let parsed_tp =
        ParsedTraceParent::parse(entry2_trace.traceparent.as_deref().unwrap()).expect("valid tp");
    assert_eq!(parsed_tp.trace_id_hex(), EXT_TRACE_ID_A);
    let sanitized_ts = entry2_trace.tracestate.as_deref().expect("sanitized ts");
    assert!(sanitized_ts.starts_with("ok=1"));
    assert!(sanitized_ts.len() <= MAX_TRACESTATE_BYTES);
    assert!(!sanitized_ts.contains(SENTINEL));

    harness.flush().expect("flush metrics");
    let spans = harness.finished_spans();
    let metrics = harness.finished_metrics();

    // Hard redaction invariant: sentinel NEVER appears anywhere in spans, events, status, or metrics.
    assert_no_secret_leak(&spans, &metrics, SENTINEL);

    // Kernel action spans still carry safe redacted params shape metadata.
    let kernel_spans: Vec<_> = spans
        .iter()
        .filter(|s| s.name == SPAN_KERNEL_ACTION)
        .collect();
    assert_eq!(kernel_spans.len(), 5);
    for ks in &kernel_spans {
        assert_eq!(
            span_attr(ks, ATTR_ACTION_PARAMS_KIND).as_deref(),
            Some("object")
        );
        assert_eq!(
            span_attr(ks, ATTR_ACTION_PARAMS_KEY_COUNT).as_deref(),
            Some("1")
        );
        assert!(span_attr(ks, ATTR_ACTION_PARAMS_BYTE_LEN).is_some());
    }

    // Verify invalid-context Span Events were emitted on all 5 adapter spans.
    let invalid_event_count = spans
        .iter()
        .flat_map(|s| s.events.iter())
        .filter(|e| e.name == EVENT_TRACE_INVALID_CONTEXT)
        .count();
    assert!(
        invalid_event_count >= 5,
        "expected >= 5 invalid context events, got {invalid_event_count}"
    );

    // Verify low-cardinality diagnostic counters incremented per protocol & error code.
    assert_eq!(
        harness.counter_sum(
            METRIC_TRACE_INVALID_CONTEXT_TOTAL,
            &[
                ("ironside.protocol", "mcp"),
                ("ironside.trace.field", "traceparent"),
                ("ironside.trace.error", "invalid_traceparent_version"),
            ],
        ),
        1
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_TRACE_INVALID_CONTEXT_TOTAL,
            &[
                ("ironside.protocol", "mcp"),
                ("ironside.trace.field", "traceparent"),
                ("ironside.trace.error", "all_zero_trace_id"),
            ],
        ),
        1
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_TRACE_INVALID_CONTEXT_TOTAL,
            &[
                ("ironside.protocol", "mcp"),
                ("ironside.trace.field", "tracestate"),
                ("ironside.trace.error", "invalid_tracestate_entry"),
            ],
        ),
        1
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_TRACE_INVALID_CONTEXT_TOTAL,
            &[
                ("ironside.protocol", "cli"),
                ("ironside.trace.field", "traceparent"),
                ("ironside.trace.error", "all_zero_parent_id"),
            ],
        ),
        1
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_TRACE_INVALID_CONTEXT_TOTAL,
            &[
                ("ironside.protocol", "cli"),
                ("ironside.trace.field", "traceparent"),
                ("ironside.trace.error", "invalid_traceparent_hex"),
            ],
        ),
        1
    );

    harness.shutdown().expect("shutdown");
}
