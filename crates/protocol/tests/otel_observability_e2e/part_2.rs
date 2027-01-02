use super::*;

#[test]
fn seam_b_headless_cli_trace_async_approval_correlation_and_ndjson_replay() {
    let envelope_schema = cli_envelope_schema();
    let app = BoardApp::sample();
    let meta = app.metadata();
    let harness = OtelTelemetryBundle::in_memory(
        OtelResourceConfig::new("ironside-e2e-cli").with_app_metadata(&meta),
    );
    let kernel = AgentKernel::mount_with_config(app, board_config())
        .unwrap()
        .with_trace_observer(harness.kernel_observer() as Arc<dyn KernelTraceObserver>);
    let handle = KernelHandle::spawn(kernel);
    let telemetry = harness.protocol_telemetry();
    let ts = "cli=e2e,vendor=1";

    // 1. observe
    let (code, out, err) = run_cli(
        &handle,
        telemetry.as_ref(),
        &[
            "ironside-headless",
            "--json",
            "--traceparent",
            EXT_TP_B,
            "--tracestate",
            ts,
            "observe",
        ],
    );
    assert_eq!(code, EXIT_OK);
    assert!(err.is_empty());
    validate_instance(&envelope_schema, &serde_json::from_str(&out).unwrap()).unwrap();

    // 2. invoke write action (also exercises backward-compatible `--traceparent` placement after `invoke`)
    let (code, out, _) = run_cli(
        &handle,
        telemetry.as_ref(),
        &[
            "ironside-headless",
            "--json",
            "invoke",
            "task.create",
            "--params",
            r#"{"title":"CLI Traced Task"}"#,
            "--traceparent",
            EXT_TP_B,
            "--tracestate",
            ts,
        ],
    );
    assert_eq!(code, EXIT_OK);
    validate_instance(&envelope_schema, &serde_json::from_str(&out).unwrap()).unwrap();

    // 3. invoke destructive action -> PendingApproval
    let (code, out, _) = run_cli(
        &handle,
        telemetry.as_ref(),
        &[
            "ironside-headless",
            "--json",
            "--traceparent",
            EXT_TP_B,
            "--tracestate",
            ts,
            "invoke",
            "task.delete",
            "--params",
            r#"{"id":1}"#,
        ],
    );
    assert_eq!(code, EXIT_APPROVAL_PENDING);
    let pending_env: Value = serde_json::from_str(&out).unwrap();
    validate_instance(&envelope_schema, &pending_env).unwrap();
    let approval_id = pending_env["data"]["id"].as_u64().unwrap().to_string();

    // 4. approvals approve (Human actor)
    let (code, out, _) = run_cli(
        &handle,
        telemetry.as_ref(),
        &[
            "ironside-headless",
            "--json",
            "--actor-kind",
            "human",
            "--actor-id",
            "alice",
            "--traceparent",
            EXT_TP_B,
            "--tracestate",
            ts,
            "approvals",
            "approve",
            &approval_id,
            "--reason",
            "approved in seam b",
        ],
    );
    assert_eq!(code, EXIT_OK);
    validate_instance(&envelope_schema, &serde_json::from_str(&out).unwrap()).unwrap();

    // 5. log export & deterministic NDJSON replay
    let (code, out, _) = run_cli(
        &handle,
        telemetry.as_ref(),
        &[
            "ironside-headless",
            "--json",
            "--traceparent",
            EXT_TP_B,
            "log",
            "export",
        ],
    );
    assert_eq!(code, EXIT_OK);
    let export_env: Value = serde_json::from_str(&out).unwrap();
    validate_instance(&envelope_schema, &export_env).unwrap();
    let ndjson = export_env["data"]["ndjson"].as_str().unwrap();
    let replayed = replay_action_log_ndjson(BoardApp::sample(), board_config(), ndjson)
        .expect("exported NDJSON replays cleanly");
    assert_eq!(replayed.revision(), Revision::new(2));

    harness.flush().expect("flush metrics");
    let spans = harness.finished_spans();

    // Verify CLI spans cover observe, invoke(x2), approvals.approve, log.export under EXT_TRACE_ID_B.
    let cli_spans: Vec<_> = spans
        .iter()
        .filter(|s| s.name == SPAN_CLI_COMMAND)
        .collect();
    assert_eq!(cli_spans.len(), 5);
    for s in &cli_spans {
        assert_eq!(s.span_kind, SpanKind::Server);
        assert_eq!(s.span_context.trace_id().to_string(), EXT_TRACE_ID_B);
        assert_eq!(s.parent_span_id.to_string(), EXT_SPAN_ID_B);
        assert_eq!(span_attr(s, ATTR_CLI_JSON_MODE).as_deref(), Some("true"));
    }

    let cli_pending = cli_spans
        .iter()
        .find(|s| span_attr(s, ATTR_ACTION_OUTCOME).as_deref() == Some("pending_approval"))
        .expect("CLI pending approval span");
    assert_eq!(cli_pending.status, Status::Unset);
    assert_eq!(
        span_attr(cli_pending, ATTR_CLI_EXIT_CODE).as_deref(),
        Some("5")
    );
    assert_eq!(
        span_attr(cli_pending, ATTR_APPROVAL_ID).as_deref(),
        Some(approval_id.as_str())
    );

    // Verify PendingApproval kernel span -> async ApprovalDecide kernel span parent-child continuity.
    let kernel_pending = spans
        .iter()
        .find(|s| {
            s.name == SPAN_KERNEL_ACTION
                && span_attr(s, ATTR_ACTION_OUTCOME).as_deref() == Some("pending_approval")
        })
        .expect("kernel pending span");
    assert_eq!(kernel_pending.status, Status::Unset);
    assert_eq!(
        kernel_pending.span_context.trace_id().to_string(),
        EXT_TRACE_ID_B
    );
    assert_eq!(
        kernel_pending.parent_span_id,
        cli_pending.span_context.span_id()
    );

    let decide_span = spans
        .iter()
        .find(|s| s.name == SPAN_KERNEL_APPROVAL_DECIDE)
        .expect("kernel approval decide span");
    assert_eq!(decide_span.status, Status::Ok);
    assert_eq!(
        decide_span.span_context.trace_id(),
        kernel_pending.span_context.trace_id()
    );
    assert_eq!(
        decide_span.parent_span_id,
        kernel_pending.span_context.span_id()
    );

    let observe_span = cli_spans
        .iter()
        .find(|s| span_attr(s, ATTR_CLI_COMMAND).as_deref() == Some("observe"))
        .unwrap();
    assert_eq!(observe_span.status, Status::Ok);

    assert_eq!(
        harness.counter_sum(
            METRIC_KERNEL_APPROVALS_TOTAL,
            &[("ironside.approval.event", "created")],
        ),
        1
    );
    assert_eq!(
        harness.counter_sum(
            METRIC_KERNEL_APPROVALS_TOTAL,
            &[("ironside.approval.event", "approved")],
        ),
        1
    );
    harness.shutdown().expect("shutdown");
}
