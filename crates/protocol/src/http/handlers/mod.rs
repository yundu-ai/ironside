//! Router assembly, unified observability/trace middleware, strict JSON extractor, and RFC 9457 fallbacks.

mod actions;
mod governance;
#[cfg(feature = "mcp")]
mod mcp;
mod semantic;
mod sse;

#[cfg(feature = "mcp")]
pub use mcp::{
    HEADER_MCP_METHOD, HEADER_MCP_NAME, HEADER_MCP_PROTOCOL_VERSION, HEADER_MCP_SESSION_ID,
};

use std::time::Instant;

use axum::Router;
use axum::body::Body;
use axum::extract::{DefaultBodyLimit, MatchedPath, Request, State};
use axum::middleware::{self, Next};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use http::{HeaderMap, HeaderValue, StatusCode, header};
use ironside_core::agent::Actor;
use serde::de::DeserializeOwned;

use super::GatewayState;
use super::hooks::{HttpRequestContext, HttpRequestOutcome, HttpRequestSpanToken, SharedSpanToken};
use super::problem::{ProblemDetails, ProblemOutcomeExt, ProblemResponse};
use super::trace::{HEADER_TRACEPARENT, ResolvedTrace};

/// Request metadata captured once by [`gateway_middleware`] and shared across all handlers.
#[derive(Clone)]
pub(super) struct RequestContext {
    pub(super) instance: String,
    pub(super) trace: ResolvedTrace,
    pub(super) span_token: SharedSpanToken,
    pub(super) started_at: Instant,
}

impl RequestContext {
    pub(super) fn response_traceparent(&self) -> Option<&str> {
        self.trace.response_traceparent()
    }

    pub(super) fn outbound_trace(&self) -> Option<ironside_core::agent::TraceContext> {
        let peek = self.span_token.peek();
        self.trace.outbound_trace(peek.as_ref())
    }
}

pub(super) fn assemble_router(state: GatewayState) -> Router {
    let router = Router::new()
        .route("/healthz", get(semantic::healthz))
        .route("/openapi.json", get(semantic::openapi_json))
        .route("/v1/semantic/summary", get(semantic::semantic_summary))
        .route("/v1/semantic/tree", get(semantic::semantic_tree))
        .route("/v1/semantic/nodes", get(semantic::semantic_nodes_root))
        .route(
            "/v1/semantic/nodes/{*key}",
            get(semantic::semantic_nodes_by_key),
        )
        .route("/v1/actions", get(actions::list_actions))
        .route("/v1/actions/{action}", post(actions::invoke_action))
        .route("/v1/leases", get(governance::list_leases))
        .route(
            "/v1/leases/{*key}",
            put(governance::acquire_lease).delete(governance::release_lease),
        )
        .route("/v1/approvals", get(governance::list_approvals))
        .route("/v1/approvals/{id}", get(governance::get_approval))
        .route(
            "/v1/approvals/{id}/approve",
            post(governance::approve_approval),
        )
        .route(
            "/v1/approvals/{id}/reject",
            post(governance::reject_approval),
        )
        .route(
            "/v1/approvals/{id}/cancel",
            post(governance::cancel_approval),
        )
        .route("/v1/action-log", get(governance::export_action_log))
        .route("/v1/events", get(sse::stream_events));
    #[cfg(feature = "mcp")]
    let router = router.route(
        "/mcp",
        post(mcp::handle_mcp_post)
            .get(mcp::handle_mcp_get)
            .delete(mcp::handle_mcp_delete),
    );
    router
        .fallback(not_found_fallback)
        .layer(DefaultBodyLimit::disable())
        .layer(middleware::from_fn_with_state(
            state.clone(),
            gateway_middleware,
        ))
        .with_state(state)
}

async fn gateway_middleware(
    State(state): State<GatewayState>,
    mut request: Request,
    next: Next,
) -> Response {
    let started_at = Instant::now();
    let method = request.method().as_str().to_string();
    let instance = request.uri().path().to_string();
    let route = request
        .extensions()
        .get::<MatchedPath>()
        .map(|m| classify_route_template(m.as_str()))
        .unwrap_or_else(|| classify_route_template(&instance));

    let trace = ResolvedTrace::from_headers(request.headers());
    for &diag in &trace.diagnostics {
        state
            .config
            .observability
            .on_invalid_traceparent(route, diag);
    }

    let actor_opt = state
        .config
        .authenticator
        .authenticate(request.headers())
        .ok();
    let token: HttpRequestSpanToken =
        state
            .config
            .observability
            .on_request_start(&HttpRequestContext {
                method: &method,
                route,
                actor: actor_opt.as_ref(),
                raw_trace: trace.raw.as_ref(),
                normalized_trace: trace.normalized.as_ref(),
            });
    let shared_token = SharedSpanToken::new(token);

    let req_ctx = RequestContext {
        instance: instance.clone(),
        trace: trace.clone(),
        span_token: shared_token.clone(),
        started_at,
    };
    request.extensions_mut().insert(req_ctx);

    let mut response = next.run(request).await;

    // Normalize framework-generated 405/404/413 responses into RFC 9457 Problem Details.
    if response.extensions().get::<ProblemOutcomeExt>().is_none() {
        let tp = trace.response_traceparent();
        match response.status() {
            StatusCode::METHOD_NOT_ALLOWED => {
                let allow = response
                    .headers()
                    .get(header::ALLOW)
                    .and_then(|v| v.to_str().ok())
                    .unwrap_or("")
                    .to_string();
                let detail = format!("HTTP method `{method}` is not allowed on `{instance}`");
                response = ProblemDetails::method_not_allowed(&allow, detail, Some(&instance), tp)
                    .into_response();
            }
            StatusCode::PAYLOAD_TOO_LARGE => {
                response = ProblemDetails::payload_too_large(
                    format!(
                        "request body exceeds configured limit of {} bytes",
                        state.config.max_body_bytes
                    ),
                    Some(&instance),
                    tp,
                )
                .into_response();
            }
            StatusCode::NOT_FOUND => {
                response = ProblemDetails::not_found(
                    "not_found",
                    format!("route `{instance}` not found"),
                    Some(&instance),
                    tp,
                )
                .into_response();
            }
            _ => {}
        }
    }

    if let Some(tp) = trace.response_traceparent()
        && let Ok(hv) = HeaderValue::from_str(tp)
    {
        response
            .headers_mut()
            .insert(header::HeaderName::from_static(HEADER_TRACEPARENT), hv);
    }

    // SSE streams take ownership of the span token and report completion on disconnect/shutdown.
    if let Some(remaining_token) = shared_token.take() {
        let status_code = response.status().as_u16();
        let problem_ext = response.extensions().get::<ProblemOutcomeExt>().cloned();
        let duration_us = started_at.elapsed().as_micros().min(u128::from(u64::MAX)) as u64;
        state.config.observability.on_request_complete(
            remaining_token,
            &HttpRequestOutcome {
                status_code,
                problem_type: problem_ext.as_ref().map(|p| p.problem_type.as_str()),
                error_code: problem_ext.as_ref().map(|p| p.error_code.as_str()),
                duration_us,
                traceparent: trace.response_traceparent(),
            },
        );
    }

    response
}

async fn not_found_fallback(request: Request) -> Response {
    let instance = request.uri().path().to_string();
    let tp = request
        .extensions()
        .get::<RequestContext>()
        .and_then(|ctx| ctx.response_traceparent())
        .map(ToString::to_string);
    ProblemDetails::not_found(
        "not_found",
        format!("route `{instance}` not found"),
        Some(&instance),
        tp.as_deref(),
    )
    .into_response()
}

pub(super) fn authenticate_request(
    state: &GatewayState,
    headers: &HeaderMap,
    ctx: &RequestContext,
) -> Result<Actor, ProblemResponse> {
    state
        .config
        .authenticator
        .authenticate(headers)
        .map_err(|err| {
            ProblemDetails::unauthorized(
                err.to_string(),
                Some(&ctx.instance),
                ctx.response_traceparent(),
            )
        })
}

pub(super) async fn extract_json_body<T: DeserializeOwned>(
    state: &GatewayState,
    headers: &HeaderMap,
    body: Body,
    ctx: &RequestContext,
) -> Result<T, ProblemResponse> {
    let tp = ctx.response_traceparent();
    let is_json = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| s.split(';').next())
        .map(str::trim)
        .is_some_and(|essence| essence.eq_ignore_ascii_case("application/json"));

    if !is_json {
        return Err(ProblemDetails::unsupported_media_type(
            "expected Content-Type: application/json",
            Some(&ctx.instance),
            tp,
        ));
    }

    let bytes = axum::body::to_bytes(body, state.config.max_body_bytes)
        .await
        .map_err(|_| {
            ProblemDetails::payload_too_large(
                format!(
                    "request body exceeds configured limit of {} bytes",
                    state.config.max_body_bytes
                ),
                Some(&ctx.instance),
                tp,
            )
        })?;

    serde_json::from_slice::<T>(&bytes).map_err(|err| {
        ProblemDetails::bad_request(
            format!("malformed JSON request body: {err}"),
            Some(&ctx.instance),
            tp,
        )
    })
}

pub(super) fn classify_route_template(path: &str) -> &'static str {
    match path {
        "/healthz" => "/healthz",
        "/openapi.json" => "/openapi.json",
        "/mcp" => "/mcp",
        "/v1/semantic/summary" => "/v1/semantic/summary",
        "/v1/semantic/tree" => "/v1/semantic/tree",
        "/v1/semantic/nodes" => "/v1/semantic/nodes",
        "/v1/actions" => "/v1/actions",
        "/v1/leases" => "/v1/leases",
        "/v1/approvals" => "/v1/approvals",
        "/v1/action-log" => "/v1/action-log",
        "/v1/events" => "/v1/events",
        _ if path.starts_with("/v1/semantic/nodes/") => "/v1/semantic/nodes/{key}",
        _ if path.starts_with("/v1/leases/") => "/v1/leases/{key}",
        _ if let Some(rest) = path.strip_prefix("/v1/actions/")
            && !rest.is_empty()
            && !rest.contains('/') =>
        {
            "/v1/actions/{action}"
        }
        _ if let Some(rest) = path.strip_prefix("/v1/approvals/") => {
            if rest.is_empty() {
                "<unmatched>"
            } else if !rest.contains('/') {
                "/v1/approvals/{id}"
            } else if let Some((id_seg, action_seg)) = rest.split_once('/')
                && !id_seg.is_empty()
            {
                match action_seg {
                    "approve" => "/v1/approvals/{id}/approve",
                    "reject" => "/v1/approvals/{id}/reject",
                    "cancel" => "/v1/approvals/{id}/cancel",
                    _ => "<unmatched>",
                }
            } else {
                "<unmatched>"
            }
        }
        _ => "<unmatched>",
    }
}
