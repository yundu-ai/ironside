use std::net::{IpAddr, Ipv4Addr, SocketAddr};

use http::{HeaderMap, HeaderValue, header};
use ironside_core::agent::{ActionError, Actor, Revision, TraceContextError};
use ironside_kernel::KernelAppMetadata;

use super::auth::{
    AuthError, HttpActorAuthenticator, LoopbackHeaderAuthenticator, StaticTokenAuthenticator,
};
use super::config::HttpGatewayConfig;
use super::dto::{
    IfMatchCondition, decode_semantic_key_path, format_revision_etag, if_none_match_matches,
    parse_if_match, parse_query_pairs,
};
use super::openapi::{OPENAPI_VERSION, build_openapi_document};
use super::problem::{
    PROBLEM_INTERNAL_ERROR, PROBLEM_LEASE_CONFLICT, PROBLEM_REVISION_CONFLICT, ProblemDetails,
};
use super::trace::{HEADER_TRACEPARENT, HEADER_TRACESTATE, ResolvedTrace};
use crate::schema::validate_meta_schema;

const VALID_TP: &str = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";

#[test]
fn traceparent_valid_normalized_and_invalid_degraded() {
    let mut headers = HeaderMap::new();
    headers.insert(HEADER_TRACEPARENT, HeaderValue::from_static(VALID_TP));
    headers.insert(
        HEADER_TRACESTATE,
        HeaderValue::from_static("rojo=00f067aa0ba902b7, congo=t61rcWkgMzE"),
    );

    let resolved = ResolvedTrace::from_headers(&headers);
    assert!(!resolved.had_invalid_traceparent);
    assert!(resolved.diagnostics.is_empty());
    assert_eq!(resolved.response_traceparent(), Some(VALID_TP));
    assert_eq!(
        resolved
            .normalized
            .as_ref()
            .and_then(|t| t.tracestate.as_deref()),
        Some("rojo=00f067aa0ba902b7,congo=t61rcWkgMzE")
    );

    // Invalid traceparent (uppercase / bad version / all-zero trace-id) degrades cleanly.
    for (bad, expected_err) in [
        (
            "ff-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
            TraceContextError::InvalidTraceParentVersion,
        ),
        (
            "00-00000000000000000000000000000000-00f067aa0ba902b7-01",
            TraceContextError::AllZeroTraceId,
        ),
        ("00-short", TraceContextError::InvalidTraceParentLength),
    ] {
        let mut h = HeaderMap::new();
        h.insert(HEADER_TRACEPARENT, HeaderValue::from_static(bad));
        h.insert(HEADER_TRACESTATE, HeaderValue::from_static("k=v"));
        let res = ResolvedTrace::from_headers(&h);
        assert!(res.had_invalid_traceparent);
        assert!(res.normalized.is_none());
        assert!(res.response_traceparent().is_none());
        assert!(res.outbound_trace(None).is_none());
        assert!(res.diagnostics.contains(&expected_err));
    }
}

#[test]
fn static_token_and_loopback_authenticators_and_bind_safety() {
    let empty = StaticTokenAuthenticator::new();
    let headers = HeaderMap::new();
    assert_eq!(
        empty.authenticate(&headers),
        Err(AuthError::MissingCredentials)
    );

    let auth = StaticTokenAuthenticator::new()
        .with_token("secret-agent", Actor::agent("bot-1"))
        .with_token("secret-human", Actor::human("alice").with_session("web"));

    let mut h = HeaderMap::new();
    h.insert(
        header::AUTHORIZATION,
        HeaderValue::from_static("Bearer secret-human"),
    );
    assert_eq!(
        auth.authenticate(&h).expect("valid token"),
        Actor::human("alice").with_session("web")
    );

    h.insert(
        header::AUTHORIZATION,
        HeaderValue::from_static("Bearer wrong-token"),
    );
    assert!(matches!(
        auth.authenticate(&h),
        Err(AuthError::InvalidCredentials(_))
    ));

    let non_loopback = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(0, 0, 0, 0)), 8080);
    let loopback = SocketAddr::new(IpAddr::V4(Ipv4Addr::LOCALHOST), 8080);

    let cfg_empty = HttpGatewayConfig::new();
    assert!(cfg_empty.validate_bind_addr(non_loopback).is_err());
    assert!(cfg_empty.validate_bind_addr(loopback).is_ok());

    let cfg_loopback_only =
        HttpGatewayConfig::new().with_authenticator(LoopbackHeaderAuthenticator);
    assert!(cfg_loopback_only.validate_bind_addr(non_loopback).is_err());
    assert!(cfg_loopback_only.validate_bind_addr(loopback).is_ok());

    let cfg_remote_ok = HttpGatewayConfig::new().with_authenticator(auth);
    assert!(cfg_remote_ok.validate_bind_addr(non_loopback).is_ok());
}

#[test]
fn etag_if_none_match_if_match_and_semantic_key_decoding() {
    assert_eq!(format_revision_etag(Revision::new(7)), "\"rev-7\"");

    let mut h = HeaderMap::new();
    h.insert(
        header::IF_NONE_MATCH,
        HeaderValue::from_static("\"rev-1\", W/\"rev-7\""),
    );
    assert!(if_none_match_matches(&h, Revision::new(7)));
    assert!(!if_none_match_matches(&h, Revision::new(8)));

    let mut im = HeaderMap::new();
    im.insert(header::IF_MATCH, HeaderValue::from_static("\"rev-4\""));
    assert_eq!(
        parse_if_match(&im).unwrap(),
        Some(IfMatchCondition::Revisions(vec![Revision::new(4)]))
    );
    im.insert(header::IF_MATCH, HeaderValue::from_static("W/\"rev-4\""));
    assert_eq!(
        parse_if_match(&im).unwrap(),
        Some(IfMatchCondition::NeverMatches)
    );
    im.insert(header::IF_MATCH, HeaderValue::from_static("rev-4"));
    assert!(parse_if_match(&im).is_err());

    assert_eq!(
        decode_semantic_key_path("todo/list/item%3A12")
            .unwrap()
            .as_str(),
        "todo/list/item:12"
    );
    assert!(decode_semantic_key_path("todo/../secret").is_err());
    assert!(decode_semantic_key_path("todo/%ZZ").is_err());

    let pairs = parse_query_pairs(Some("role=button&role=checkbox&limit=10")).unwrap();
    assert_eq!(
        pairs,
        vec![
            ("role".into(), "button".into()),
            ("role".into(), "checkbox".into()),
            ("limit".into(), "10".into()),
        ]
    );
}

#[test]
fn problem_details_maps_revision_lease_and_storage_errors() {
    let rev_409 = ProblemDetails::from_action_error(
        ActionError::RevisionConflict {
            expected: Revision::new(1),
            current: Revision::new(2),
        },
        Some("/v1/actions/todo.add"),
        Some(VALID_TP),
    );
    assert_eq!(rev_409.body.status, 409);
    assert_eq!(rev_409.body.problem_type, PROBLEM_REVISION_CONFLICT);
    assert_eq!(rev_409.body.code, "revision_conflict");
    assert_eq!(rev_409.body.revision, Some(Revision::new(2)));

    let rev_412 = ProblemDetails::from_action_error_with_if_match(
        ActionError::RevisionConflict {
            expected: Revision::new(1),
            current: Revision::new(2),
        },
        true,
        Some("/v1/actions/todo.add"),
        Some(VALID_TP),
    );
    assert_eq!(rev_412.body.status, 412);
    assert_eq!(rev_412.body.problem_type, PROBLEM_REVISION_CONFLICT);
    assert_eq!(rev_412.body.code, "precondition_failed");

    let lease_409 = ProblemDetails::from_action_error(
        ActionError::LeaseConflict {
            target: ironside_core::semantic::SemanticKey::new("todo/input").unwrap(),
            held_by: Actor::human("alice"),
            expires_at: ironside_core::agent::LogicalTick::new(50),
        },
        None,
        None,
    );
    assert_eq!(lease_409.body.status, 409);
    assert_eq!(lease_409.body.problem_type, PROBLEM_LEASE_CONFLICT);

    let storage_500 = ProblemDetails::from_action_error(
        ActionError::StorageFailed {
            reason: "disk full".into(),
        },
        Some("/v1/actions/todo.add"),
        None,
    );
    assert_eq!(storage_500.body.status, 500);
    assert_eq!(storage_500.body.problem_type, PROBLEM_INTERNAL_ERROR);
    assert_eq!(storage_500.body.code, "storage_failed");
}

#[test]
fn openapi_document_components_are_valid_draft_2020_12_without_dangling_refs() {
    let doc = build_openapi_document(&KernelAppMetadata::new("demo.app", "Demo App", "0.4.0"));
    assert_eq!(doc["openapi"].as_str(), Some(OPENAPI_VERSION));
    let schemas = doc["components"]["schemas"]
        .as_object()
        .expect("components.schemas object");
    assert!(schemas.contains_key("ProblemDetails"));
    assert!(schemas.contains_key("SemanticTree"));
    assert!(schemas.contains_key("DispatchOutcome"));

    for (name, schema) in schemas {
        validate_meta_schema(schema)
            .unwrap_or_else(|e| panic!("component schema `{name}` invalid Draft 2020-12: {e}"));
    }

    // Verify every `$ref` in the entire document resolves inside `#/components/schemas/`.
    let mut refs = Vec::new();
    collect_refs(&doc, &mut refs);
    assert!(!refs.is_empty());
    for r in refs {
        let target = r
            .strip_prefix("#/components/schemas/")
            .unwrap_or_else(|| panic!("unexpected external or non-component $ref `{r}`"));
        assert!(
            schemas.contains_key(target),
            "dangling $ref `{r}` not found in components.schemas"
        );
    }
}

fn collect_refs(value: &serde_json::Value, out: &mut Vec<String>) {
    match value {
        serde_json::Value::Object(map) => {
            if let Some(serde_json::Value::String(r)) = map.get("$ref") {
                out.push(r.clone());
            }
            for v in map.values() {
                collect_refs(v, out);
            }
        }
        serde_json::Value::Array(arr) => {
            for v in arr {
                collect_refs(v, out);
            }
        }
        _ => {}
    }
}
