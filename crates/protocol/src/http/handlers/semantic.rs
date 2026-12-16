//! Readiness (`/healthz`), OpenAPI discovery (`/openapi.json`), and Semantic Tree observation endpoints.

use axum::Json;
use axum::extract::{Extension, Path, RawQuery, State};
use axum::response::{IntoResponse, Response};
use http::{HeaderMap, HeaderValue, StatusCode, header};
use ironside_core::agent::{ActionRisk, Revision, SubtreeQuery};
use ironside_core::semantic::{SemanticKey, SemanticRole};
use serde::Serialize;

use super::{RequestContext, authenticate_request};
use crate::http::GatewayState;
use crate::http::auth::{CAP_SEMANTIC_OBSERVE, require_capability};
use crate::http::dto::{
    HealthResponse, decode_semantic_key_path, if_none_match_matches, insert_revision_headers,
    parse_query_pairs,
};
use crate::http::openapi::MEDIA_TYPE_OPENAPI_JSON;
use crate::http::problem::{ProblemDetails, ProblemResponse};

pub(super) async fn healthz(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    headers: HeaderMap,
) -> Result<Response, ProblemResponse> {
    if !state.config.public_healthz {
        let _actor = authenticate_request(&state, &headers, &ctx)?;
    }
    let snap = state.kernel.snapshot().await;
    let payload = HealthResponse {
        status: "ok".to_string(),
        app_id: snap.metadata.id,
        app_version: snap.metadata.version,
        revision: snap.revision,
    };
    let mut resp = Json(payload).into_response();
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    insert_revision_headers(resp.headers_mut(), snap.revision, true);
    Ok(resp)
}

pub(super) async fn openapi_json(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    headers: HeaderMap,
) -> Result<Response, ProblemResponse> {
    if !state.config.public_openapi {
        let _actor = authenticate_request(&state, &headers, &ctx)?;
    }
    let bytes = serde_json::to_vec(&*state.openapi_doc).map_err(|err| {
        ProblemDetails::internal_error(
            "openapi_serialization_failed",
            err.to_string(),
            Some(&ctx.instance),
            ctx.response_traceparent(),
        )
    })?;
    let mut resp = Response::new(axum::body::Body::from(bytes));
    *resp.status_mut() = StatusCode::OK;
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(MEDIA_TYPE_OPENAPI_JSON),
    );
    resp.headers_mut()
        .insert(header::CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    Ok(resp)
}

pub(super) async fn semantic_summary(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ProblemResponse> {
    let actor = authenticate_request(&state, &headers, &ctx)?;
    let tp = ctx.response_traceparent();
    require_capability(
        &state.kernel,
        &actor,
        CAP_SEMANTIC_OBSERVE,
        ActionRisk::Read,
        None,
        &ctx.instance,
        tp,
    )
    .await?;

    let collapse_threshold = parse_summary_query(raw_query.as_deref())
        .map_err(|msg| ProblemDetails::bad_request(msg, Some(&ctx.instance), tp))?;

    let summary = state.kernel.observe_summary(collapse_threshold).await;
    Ok(conditional_json_response(
        &headers,
        summary.revision,
        &summary,
    ))
}

pub(super) async fn semantic_tree(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    headers: HeaderMap,
) -> Result<Response, ProblemResponse> {
    let actor = authenticate_request(&state, &headers, &ctx)?;
    let tp = ctx.response_traceparent();
    require_capability(
        &state.kernel,
        &actor,
        CAP_SEMANTIC_OBSERVE,
        ActionRisk::Read,
        None,
        &ctx.instance,
        tp,
    )
    .await?;

    let snap = state.kernel.snapshot().await;
    Ok(conditional_json_response(
        &headers,
        snap.revision,
        &snap.semantic_tree,
    ))
}

pub(super) async fn semantic_nodes_root(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ProblemResponse> {
    semantic_nodes_common(state, ctx, headers, None, raw_query).await
}

pub(super) async fn semantic_nodes_by_key(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    Path(raw_key): Path<String>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ProblemResponse> {
    let tp = ctx.response_traceparent();
    let key = decode_semantic_key_path(&raw_key)
        .map_err(|msg| ProblemDetails::bad_request(msg, Some(&ctx.instance), tp))?;
    semantic_nodes_common(state, ctx, headers, Some(key), raw_query).await
}

async fn semantic_nodes_common(
    state: GatewayState,
    ctx: RequestContext,
    headers: HeaderMap,
    root_key: Option<SemanticKey>,
    raw_query: Option<String>,
) -> Result<Response, ProblemResponse> {
    let actor = authenticate_request(&state, &headers, &ctx)?;
    let tp = ctx.response_traceparent();
    require_capability(
        &state.kernel,
        &actor,
        CAP_SEMANTIC_OBSERVE,
        ActionRisk::Read,
        root_key.clone(),
        &ctx.instance,
        tp,
    )
    .await?;

    let mut query = parse_nodes_query(raw_query.as_deref())
        .map_err(|msg| ProblemDetails::bad_request(msg, Some(&ctx.instance), tp))?;
    query.root_key = root_key;

    let subtree = state
        .kernel
        .query_subtree(query)
        .await
        .map_err(|err| ProblemDetails::from_action_error(err, Some(&ctx.instance), tp))?;

    Ok(conditional_json_response(
        &headers,
        subtree.revision,
        &subtree,
    ))
}

fn conditional_json_response<T: Serialize>(
    headers: &HeaderMap,
    revision: Revision,
    payload: &T,
) -> Response {
    if if_none_match_matches(headers, revision) {
        let mut resp = StatusCode::NOT_MODIFIED.into_response();
        insert_revision_headers(resp.headers_mut(), revision, true);
        return resp;
    }
    let mut resp = Json(payload).into_response();
    insert_revision_headers(resp.headers_mut(), revision, true);
    resp
}

fn parse_summary_query(raw: Option<&str>) -> Result<Option<usize>, String> {
    let pairs = parse_query_pairs(raw)?;
    let mut threshold = None;
    for (k, v) in pairs {
        if k == "collapse_threshold" {
            let parsed = v
                .parse::<usize>()
                .map_err(|_| format!("invalid collapse_threshold `{v}`: expected integer"))?;
            threshold = Some(parsed);
        } else {
            return Err(format!("unknown query parameter `{k}`"));
        }
    }
    Ok(threshold)
}

fn parse_nodes_query(raw: Option<&str>) -> Result<SubtreeQuery, String> {
    let pairs = parse_query_pairs(raw)?;
    let mut roles: Vec<SemanticRole> = Vec::new();
    let mut offset: usize = 0;
    let mut limit: Option<usize> = None;

    for (k, v) in pairs {
        match k.as_str() {
            "role" => {
                let role: SemanticRole =
                    serde_json::from_value(serde_json::Value::String(v.clone()))
                        .map_err(|_| format!("invalid semantic role `{v}`"))?;
                roles.push(role);
            }
            "offset" => {
                offset = v
                    .parse::<usize>()
                    .map_err(|_| format!("invalid offset `{v}`: expected non-negative integer"))?;
            }
            "limit" => {
                let parsed = v
                    .parse::<usize>()
                    .map_err(|_| format!("invalid limit `{v}`: expected non-negative integer"))?;
                limit = Some(parsed);
            }
            other => {
                return Err(format!("unknown query parameter `{other}`"));
            }
        }
    }

    Ok(SubtreeQuery {
        root_key: None,
        roles: (!roles.is_empty()).then_some(roles),
        offset,
        limit,
    })
}
