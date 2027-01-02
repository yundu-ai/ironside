use super::*;

#[tokio::test]
async fn layer1_openapi_31_structure_meta_schema_and_all_endpoint_instance_contracts() {
    let (router, _handle, _hook) = build_test_harness(1024 * 1024);

    // 1. Fetch & validate /openapi.json (public by default)
    let (st, hdrs, bytes) = send(&router, Method::GET, "/openapi.json", None, &[], None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        hdrs.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()),
        Some(MEDIA_TYPE_OPENAPI_JSON)
    );
    let openapi = parse_json(&bytes);
    validate_instance(&offline_openapi_31_structure_schema(), &openapi)
        .expect("OpenAPI 3.1.0 structural schema valid");

    let schemas = openapi["components"]["schemas"].as_object().unwrap();
    for (name, schema) in schemas {
        validate_meta_schema(schema)
            .unwrap_or_else(|e| panic!("component schema `{name}` fails Draft 2020-12 meta: {e}"));
    }

    // 2. GET /healthz (public)
    let (st, hdrs, bytes) = send(&router, Method::GET, "/healthz", None, &[], None).await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        hdrs.get(header::CACHE_CONTROL)
            .and_then(|v| v.to_str().ok()),
        Some("no-store")
    );
    assert_eq!(
        hdrs.get(header::ETAG).and_then(|v| v.to_str().ok()),
        Some("\"rev-0\"")
    );
    let health = parse_json(&bytes);
    validate_against_openapi_response(
        &openapi,
        "/healthz",
        "get",
        StatusCode::OK,
        "application/json",
        &health,
    );

    // 3. GET /v1/semantic/summary + If-None-Match -> 304
    let (st, hdrs, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/summary?collapse_threshold=10",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let etag = hdrs
        .get(header::ETAG)
        .and_then(|v| v.to_str().ok())
        .unwrap()
        .to_string();
    assert_eq!(etag, "\"rev-0\"");
    assert_eq!(
        hdrs.get(HEADER_REVISION).and_then(|v| v.to_str().ok()),
        Some("0")
    );
    let summary = parse_json(&bytes);
    validate_against_openapi_response(
        &openapi,
        "/v1/semantic/summary",
        "get",
        StatusCode::OK,
        "application/json",
        &summary,
    );

    let (st304, _, body304) = send(
        &router,
        Method::GET,
        "/v1/semantic/summary",
        Some(TOKEN_AGENT),
        &[("If-None-Match", &etag)],
        None,
    )
    .await;
    assert_eq!(st304, StatusCode::NOT_MODIFIED);
    assert!(body304.is_empty());

    // 4. GET /v1/semantic/tree + If-None-Match weak comparison -> 304
    let (st, _, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/tree",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    validate_against_openapi_response(
        &openapi,
        "/v1/semantic/tree",
        "get",
        StatusCode::OK,
        "application/json",
        &parse_json(&bytes),
    );
    let (st304, _, _) = send(
        &router,
        Method::GET,
        "/v1/semantic/tree",
        Some(TOKEN_AGENT),
        &[("If-None-Match", "W/\"rev-0\"")],
        None,
    )
    .await;
    assert_eq!(st304, StatusCode::NOT_MODIFIED);

    // 5. GET /v1/semantic/nodes and /v1/semantic/nodes/{*key} with `/` and `:`, multi `?role=`, pagination
    let (st, _, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/nodes?role=checkbox&role=button&offset=1&limit=2",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let subtree = parse_json(&bytes);
    assert_eq!(subtree["total_matched"], json!(4));
    assert_eq!(subtree["offset"], json!(1));
    assert_eq!(subtree["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(subtree["next_offset"], json!(3));
    validate_against_openapi_response(
        &openapi,
        "/v1/semantic/nodes",
        "get",
        StatusCode::OK,
        "application/json",
        &subtree,
    );

    let (st, _, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/nodes/board/list/item:1",
        Some(TOKEN_SCOPED_AGENT),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let item1 = parse_json(&bytes);
    assert_eq!(item1["root_key"], json!("board/list/item:1"));
    validate_against_openapi_response(
        &openapi,
        "/v1/semantic/nodes/{key}",
        "get",
        StatusCode::OK,
        "application/json",
        &item1,
    );

    // target_prefix isolation: scoped agent denied on board/private
    let (st, hdrs, bytes) = send(
        &router,
        Method::GET,
        "/v1/semantic/nodes/board/private",
        Some(TOKEN_SCOPED_AGENT),
        &[],
        None,
    )
    .await;
    assert_problem_response(
        &openapi,
        Some(("/v1/semantic/nodes/{key}", "get")),
        (
            StatusCode::FORBIDDEN,
            PROBLEM_PERMISSION_DENIED,
            "permission_denied",
        ),
        (st, &hdrs, &bytes),
    );

    // 6. GET /v1/actions filters by Actor capability (admin.secret hidden from bot-main)
    let (st, _, bytes) = send(
        &router,
        Method::GET,
        "/v1/actions",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    let actions = parse_json(&bytes);
    let names: Vec<&str> = actions
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["name"].as_str().unwrap())
        .collect();
    assert!(names.contains(&"item.add"));
    assert!(names.contains(&"item.delete"));
    assert!(!names.contains(&"admin.secret"));
    for desc in actions.as_array().unwrap() {
        assert_eq!(
            desc["input_schema"]["$schema"].as_str(),
            Some("https://json-schema.org/draft/2020-12/schema")
        );
    }
    validate_against_openapi_response(
        &openapi,
        "/v1/actions",
        "get",
        StatusCode::OK,
        "application/json",
        &actions,
    );

    // 7. POST /v1/actions/item.add -> 200 OK
    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.add",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{"title":"Gamma Task"},"expected_revision":0}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        hdrs.get(header::ETAG).and_then(|v| v.to_str().ok()),
        Some("\"rev-1\"")
    );
    let applied = parse_json(&bytes);
    assert_eq!(applied["state"], json!("applied"));
    validate_against_openapi_response(
        &openapi,
        "/v1/actions/{action}",
        "post",
        StatusCode::OK,
        "application/json",
        &applied,
    );

    // 8. POST /v1/actions/item.delete -> 202 Accepted + Location + DispatchOutcome::PendingApproval
    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/actions/item.delete",
        Some(TOKEN_AGENT),
        &[("Content-Type", "application/json")],
        Some(br#"{"params":{"id":1},"target":"board/list/item:1"}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::ACCEPTED);
    assert_eq!(
        hdrs.get(header::CONTENT_TYPE).and_then(|v| v.to_str().ok()),
        Some("application/json")
    );
    let location = hdrs
        .get(header::LOCATION)
        .and_then(|v| v.to_str().ok())
        .expect("Location header on 202")
        .to_string();
    assert_eq!(location, "/v1/approvals/1");
    let pending = parse_json(&bytes);
    assert_eq!(pending["state"], json!("pending_approval"));
    validate_against_openapi_response(
        &openapi,
        "/v1/actions/{action}",
        "post",
        StatusCode::ACCEPTED,
        "application/json",
        &pending,
    );

    // 9. GET /v1/approvals + GET Location + POST .../approve -> OpenAPI instance validation
    let (st, _, bytes) = send(
        &router,
        Method::GET,
        "/v1/approvals?status=pending",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    validate_against_openapi_response(
        &openapi,
        "/v1/approvals",
        "get",
        StatusCode::OK,
        "application/json",
        &parse_json(&bytes),
    );

    let (st, _, bytes) = send(
        &router,
        Method::GET,
        &location,
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    validate_against_openapi_response(
        &openapi,
        "/v1/approvals/{id}",
        "get",
        StatusCode::OK,
        "application/json",
        &parse_json(&bytes),
    );

    let (st, hdrs, bytes) = send(
        &router,
        Method::POST,
        "/v1/approvals/1/approve",
        Some(TOKEN_HUMAN),
        &[("Content-Type", "application/json")],
        Some(br#"{"reason":"verified by alice"}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    assert_eq!(
        hdrs.get(header::ETAG).and_then(|v| v.to_str().ok()),
        Some("\"rev-2\"")
    );
    validate_against_openapi_response(
        &openapi,
        "/v1/approvals/{id}/approve",
        "post",
        StatusCode::OK,
        "application/json",
        &parse_json(&bytes),
    );

    // 10. Leases: PUT / GET / DELETE
    let (st, _, bytes) = send(
        &router,
        Method::PUT,
        "/v1/leases/board/input",
        Some(TOKEN_HUMAN),
        &[("Content-Type", "application/json")],
        Some(br#"{"ttl_ticks":15}"#.to_vec()),
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    validate_against_openapi_response(
        &openapi,
        "/v1/leases/{key}",
        "put",
        StatusCode::OK,
        "application/json",
        &parse_json(&bytes),
    );

    let (st, _, bytes) = send(
        &router,
        Method::GET,
        "/v1/leases",
        Some(TOKEN_AGENT),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::OK);
    validate_against_openapi_response(
        &openapi,
        "/v1/leases",
        "get",
        StatusCode::OK,
        "application/json",
        &parse_json(&bytes),
    );

    let (st, _, _) = send(
        &router,
        Method::DELETE,
        "/v1/leases/board/input",
        Some(TOKEN_HUMAN),
        &[],
        None,
    )
    .await;
    assert_eq!(st, StatusCode::NO_CONTENT);
}
