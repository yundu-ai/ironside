use super::*;

pub(super) async fn verify_conflicts_approvals_errors_and_replay(
    router: &axum::Router,
    handle: &KernelHandle,
    openapi: &Value,
) {
    // 409 RevisionConflict (body expected_revision) vs 412 Precondition Failed (If-Match header)
    let (st, hdrs, bytes) = send(
        router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{"title":"x"},"expected_revision":99}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        openapi,
        Some(("/v1/actions/{action}", "post")),
        (
            StatusCode::CONFLICT,
            PROBLEM_REVISION_CONFLICT,
            "revision_conflict",
        ),
        (st, &hdrs, &bytes),
    );

    let (st, hdrs, bytes) = send(
        router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[
            ("Content-Type", "application/json"),
            ("If-Match", "\"rev-99\""),
        ],
        Some(br#"{"params":{"title":"x"}}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        openapi,
        Some(("/v1/actions/{action}", "post")),
        (
            StatusCode::PRECONDITION_FAILED,
            PROBLEM_REVISION_CONFLICT,
            "precondition_failed",
        ),
        (st, &hdrs, &bytes),
    );

    // 409 EditLease conflict -> renew -> release -> succeed
    let (st, _, _) = send(
        router,
        Method::PUT,
        "/v1/leases/board/input",
        Some(TOKEN_HUMAN),
        &[("Content-Type", "application/json")],
        Some(br#"{"ttl_ticks":10}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, hdrs, bytes) = send(
        router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{"title":"Blocked"},"target":"board/input"}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        openapi,
        Some(("/v1/actions/{action}", "post")),
        (
            StatusCode::CONFLICT,
            PROBLEM_LEASE_CONFLICT,
            "lease_conflict",
        ),
        (st, &hdrs, &bytes),
    );

    // Human idempotently renews then releases
    let (st, _, _) = send(
        router,
        Method::PUT,
        "/v1/leases/board/input",
        Some(TOKEN_HUMAN),
        &[("Content-Type", "application/json")],
        Some(br#"{"ttl_ticks":20}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let (st, _, _) = send(
        router,
        Method::DELETE,
        "/v1/leases/board/input",
        Some(TOKEN_HUMAN),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);

    // Approval governance: Agent self-approve -> 403, reject/cancel/stale -> 409
    let (st, _, _) = send(
        router,
        Method::POST,
        "/v1/actions/item.delete",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{"id":1}}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED);

    // Agent self-approval denied (403)
    let (st, hdrs, bytes) = send(
        router,
        Method::POST,
        "/v1/approvals/1/approve",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        openapi,
        Some(("/v1/approvals/{id}/approve", "post")),
        (
            StatusCode::FORBIDDEN,
            PROBLEM_PERMISSION_DENIED,
            "permission_denied",
        ),
        (st, &hdrs, &bytes),
    );

    // Mutate state so approval #1 becomes stale, then human tries to approve -> 409 approval_stale
    let (st, _, _) = send(
        router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{"title":"Advance Rev"}}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);

    let (st, hdrs, bytes) = send(
        router,
        Method::POST,
        "/v1/approvals/1/approve",
        Some(TOKEN_HUMAN),
        &[("Content-Type", "application/json")],
        Some(br#"{}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        openapi,
        Some(("/v1/approvals/{id}/approve", "post")),
        (
            StatusCode::CONFLICT,
            PROBLEM_APPROVAL_CONFLICT,
            "approval_stale",
        ),
        (st, &hdrs, &bytes),
    );

    // Repeat decision on finalized approval -> 409 approval_not_pending
    let (st, hdrs, bytes) = send(
        router,
        Method::POST,
        "/v1/approvals/1/reject",
        Some(TOKEN_HUMAN),
        &[("Content-Type", "application/json")],
        Some(br#"{"reason":"too late"}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        openapi,
        Some(("/v1/approvals/{id}/reject", "post")),
        (
            StatusCode::CONFLICT,
            PROBLEM_APPROVAL_CONFLICT,
            "approval_not_pending",
        ),
        (st, &hdrs, &bytes),
    );

    // Reject & Cancel flows
    let (st, _, _) = send(
        router,
        Method::POST,
        "/v1/actions/item.delete",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{"id":2}}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED);
    let (st, _, bytes) = send(
        router,
        Method::POST,
        "/v1/approvals/2/cancel",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"reason":"withdrawn by requester"}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(parse_json(&bytes)["approval"]["status"], json!("cancelled"));

    // 500 Internal Server Error: StorageFailed & output_schema violation
    let (st, hdrs, bytes) = send(
        router,
        Method::POST,
        "/v1/actions/item.fail_storage",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{}}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        openapi,
        Some(("/v1/actions/{action}", "post")),
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            PROBLEM_INTERNAL_ERROR,
            "storage_failed",
        ),
        (st, &hdrs, &bytes),
    );

    let (st, hdrs, bytes) = send(
        router,
        Method::POST,
        "/v1/actions/item.bad_output",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{}}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        openapi,
        Some(("/v1/actions/{action}", "post")),
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            PROBLEM_INTERNAL_ERROR,
            "output_schema_violation",
        ),
        (st, &hdrs, &bytes),
    );

    // Action Log NDJSON export + Draft 2020-12 line validation + offline replay equivalence
    let (st, hdrs, bytes) = send(
        router,
        Method::GET,
        "/v1/action-log",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        hdrs.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()),
        Some("application/x-ndjson; charset=utf-8")
    );
    let ndjson = String::from_utf8(bytes).expect("valid UTF-8 NDJSON");
    let entry_schema = export_core_schema(CoreSchemaName::ActionLogEntry);
    let mut line_count = 0;
    for line in ndjson.lines().filter(|l| !l.trim().is_empty()) {
        let entry: Value = serde_json::from_str(line).expect("valid NDJSON line");
        validate_instance(&entry_schema, &entry).expect("ActionLogEntry valid Draft 2020-12");
        line_count += 1;
    }
    assert!(line_count >= 3);

    let replayed =
        replay_action_log_ndjson(ContractApp::sample(), contract_kernel_config(), &ndjson)
            .expect("deterministic NDJSON replay succeeds");
    let live_snap = handle.snapshot().await;
    assert_eq!(replayed.revision(), live_snap.revision);
    assert_eq!(replayed.semantic_tree(), &live_snap.semantic_tree);
}
