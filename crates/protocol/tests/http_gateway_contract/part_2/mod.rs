use super::*;

mod governance;

#[tokio::test]
async fn layer2_rfc9457_exact_status_mapping_and_governance_matrix() {
    let (router, handle, _hook) = build_test_harness(256);
    let (_, _, oa_bytes) = send(&router, Method::GET, "/openapi.json", None, &[], None).await;
    let openapi = parse_json(&oa_bytes);

    // 401 Unauthorized (missing & wrong token + WWW-Authenticate: Bearer)
    let (st, hdrs, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/summary",
        None,
        &[],
        None,
    )
    .await;
    assert_eq!(
        hdrs.get(header::WWW_AUTHENTICATE)
            .and_then(|v| v.to_str().ok()),
        Some("Bearer")
    );
    assert_problem_response(
        &openapi,
        Some(("/v1/semantic/summary", "get")),
        (
            StatusCode::UNAUTHORIZED,
            PROBLEM_UNAUTHORIZED,
            "unauthorized",
        ),
        (st, &hdrs, &bytes),
    );

    let (st, hdrs, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/summary",
        Some("wrong-token"),
        &[],
        None,
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/semantic/summary", "get")),
        (
            StatusCode::UNAUTHORIZED,
            PROBLEM_UNAUTHORIZED,
            "unauthorized",
        ),
        (st, &hdrs, &bytes),
    );

    // 403 Forbidden (Default-Deny guard on non-Action endpoint)
    let (st, hdrs, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/summary",
        Some(TOKEN_UNAUTH_AGENT),
        &[],
        None,
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/semantic/summary", "get")),
        (
            StatusCode::FORBIDDEN,
            PROBLEM_PERMISSION_DENIED,
            "permission_denied",
        ),
        (st, &hdrs, &bytes),
    );

    // 404 Not Found (unmatched path, unknown action, unknown semantic key, unknown approval, unheld lease)
    let (st, hdrs, bytes) = send(
        &router,
        Method::GET,
        "/v1/does-not-exist",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_problem_response(
        &openapi,
        None,
        (StatusCode::NOT_FOUND, PROBLEM_NOT_FOUND, "not_found"),
        (st, &hdrs, &bytes),
    );

    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.nope",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{}}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/actions/{action}", "post")),
        (StatusCode::NOT_FOUND, PROBLEM_NOT_FOUND, "unknown_action"),
        (st, &hdrs, &bytes),
    );

    let (st, hdrs, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/nodes/board/missing",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/semantic/nodes/{key}", "get")),
        (StatusCode::NOT_FOUND, PROBLEM_NOT_FOUND, "target_not_found"),
        (st, &hdrs, &bytes),
    );

    let (st, hdrs, bytes) = send(
        &router,
        Method::DELETE,
        "/v1/leases/board/input",
        Some(TOKEN_HUMAN),
        &[],
        None,
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/leases/{key}", "delete")),
        (StatusCode::NOT_FOUND, PROBLEM_NOT_FOUND, "not_found"),
        (st, &hdrs, &bytes),
    );

    // 405 Method Not Allowed + Allow header
    let (st, hdrs, bytes) = send(&router, Method::DELETE, "/healthz", None, &[], None).await;
    assert!(hdrs.get(header::ALLOW).is_some());
    assert_problem_response(
        &openapi,
        Some(("/healthz", "get")),
        (
            StatusCode::METHOD_NOT_ALLOWED,
            PROBLEM_METHOD_NOT_ALLOWED,
            "method_not_allowed",
        ),
        (st, &hdrs, &bytes),
    );

    // 415 Unsupported Media Type
    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[("Content-Type", "text/plain")],
        Some(br#"{"params":{"title":"x"}}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/actions/{action}", "post")),
        (
            StatusCode::UNSUPPORTED_MEDIA_TYPE,
            PROBLEM_UNSUPPORTED_MEDIA_TYPE,
            "unsupported_media_type",
        ),
        (st, &hdrs, &bytes),
    );

    // 413 Content Too Large (max_body_bytes = 256)
    let huge = format!(r#"{{"params":{{"title":"{}"}}}}"#, "a".repeat(300));
    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(huge.into_bytes()),
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/actions/{action}", "post")),
        (
            StatusCode::PAYLOAD_TOO_LARGE,
            PROBLEM_PAYLOAD_TOO_LARGE,
            "payload_too_large",
        ),
        (st, &hdrs, &bytes),
    );

    // 400 Bad Request: malformed JSON, invalid SemanticKey, conflicting If-Match vs expected_revision, bad SSE cursor
    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(b"{not-json".to_vec()),
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/actions/{action}", "post")),
        (StatusCode::BAD_REQUEST, PROBLEM_BAD_REQUEST, "bad_request"),
        (st, &hdrs, &bytes),
    );

    let (st, hdrs, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/nodes/board%2F..%2Fescape",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/semantic/nodes/{key}", "get")),
        (StatusCode::BAD_REQUEST, PROBLEM_BAD_REQUEST, "bad_request"),
        (st, &hdrs, &bytes),
    );

    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[
            ("Content-Type", "application/json"),
            ("If-Match", "\"rev-0\""),
        ],
        Some(br#"{"params":{"title":"x"},"expected_revision":9}"#.to_vec()),
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/actions/{action}", "post")),
        (StatusCode::BAD_REQUEST, PROBLEM_BAD_REQUEST, "bad_request"),
        (st, &hdrs, &bytes),
    );

    let (st, hdrs, bytes) = send(
        &router,
        Method::GET,
        "/v1/events",
        Some(TOKEN_AGENT),
        &[("Last-Event-ID", "not-a-number")],
        None,
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/events", "get")),
        (StatusCode::BAD_REQUEST, PROBLEM_BAD_REQUEST, "bad_request"),
        (st, &hdrs, &bytes),
    );

    // 422 Unprocessable Content (Draft 2020-12 input_schema violation with `errors` array)
    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{"title":"","extra":1}}"#.to_vec()),
    )
    .await;
    let body422 = assert_problem_response(
        &openapi,
        Some(("/v1/actions/{action}", "post")),
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            PROBLEM_VALIDATION_FAILED,
            "schema_validation_failed",
        ),
        (st, &hdrs, &bytes),
    );
    assert!(!body422["errors"].as_array().unwrap().is_empty());

    governance::verify_conflicts_approvals_errors_and_replay(&router, &handle, &openapi).await;
}
