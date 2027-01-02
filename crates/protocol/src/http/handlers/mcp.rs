//! Streamable HTTP `/mcp` handlers (`POST`, `GET` SSE, `DELETE`) aligned with MCP `2026-07-28`.

use std::collections::HashSet;
use std::convert::Infallible;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::{Extension, RawQuery, State};
use axum::response::sse::{Event, Sse};
use axum::response::{IntoResponse, Response};
use http::{HeaderMap, HeaderValue, StatusCode, header};
use ironside_core::agent::{ActionError, Actor};
use serde_json::{Value, json};
use tokio::sync::{broadcast, mpsc, watch};
use tokio_stream::wrappers::ReceiverStream;

use crate::jsonrpc::{ERR_INVALID_PARAMS, JsonRpcNotification, JsonRpcRequest, JsonRpcResponse};
use crate::mcp::{
    ERR_UNSUPPORTED_PROTOCOL_VERSION, MCP_PROTOCOL_VERSION, MCP_SUPPORTED_VERSIONS,
    META_PROTOCOL_VERSION, URI_SEMANTIC_SUMMARY, notifications_for_change,
};

use super::super::GatewayState;
use super::super::dto::parse_query_pairs;
use super::super::hooks::SseLifecycleEvent;
use super::super::mcp_session::{McpSessionEntry, SessionLookupError};
use super::super::problem::{ProblemDetails, ProblemResponse};
use super::sse::{GuardedSseStream, SseSpanGuard, wait_for_shutdown};
use super::{RequestContext, authenticate_request, extract_json_body};

pub const HEADER_MCP_PROTOCOL_VERSION: &str = "mcp-protocol-version";
pub const HEADER_MCP_METHOD: &str = "mcp-method";
pub const HEADER_MCP_NAME: &str = "mcp-name";
pub const HEADER_MCP_SESSION_ID: &str = "mcp-session-id";

const HEADER_X_ACCEL_BUFFERING: &str = "x-accel-buffering";
const MEDIA_TYPE_EVENT_STREAM: &str = "text/event-stream; charset=utf-8";
const MCP_SSE_CHANNEL_CAPACITY: usize = 64;

enum McpStreamTarget {
    Session(Arc<McpSessionEntry>),
    Anonymous(HashSet<String>),
}

impl McpStreamTarget {
    fn notifications_for_change(
        &self,
        event: &ironside_kernel::KernelChangeEvent,
    ) -> Vec<JsonRpcNotification> {
        match self {
            Self::Session(entry) => entry.notifications_for_change(event),
            Self::Anonymous(uris) => notifications_for_change(uris, event),
        }
    }
}

fn extract_header_token<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get(name)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
}

fn jsonrpc_http_response(
    resp: &JsonRpcResponse,
    cache_control: &'static str,
    session_id: Option<&str>,
) -> Response {
    let body = serde_json::to_vec(resp).unwrap_or_else(|_| b"{}".to_vec());
    let mut builder = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CACHE_CONTROL, cache_control)
        .header(HEADER_MCP_PROTOCOL_VERSION, MCP_PROTOCOL_VERSION);
    if let Some(headers) = builder.headers_mut() {
        headers.insert(
            header::HeaderName::from_static("vary"),
            HeaderValue::from_static("MCP-Protocol-Version, Mcp-Session-Id, Authorization"),
        );
        if let Some(sid) = session_id
            && let Ok(hv) = HeaderValue::from_str(sid)
        {
            headers.insert(header::HeaderName::from_static(HEADER_MCP_SESSION_ID), hv);
        }
    }
    builder.body(Body::from(body)).unwrap()
}

fn is_cacheable_method(method: &str) -> bool {
    matches!(method, "server/discover" | "tools/list" | "resources/list")
}

fn should_issue_session(method: &str) -> bool {
    matches!(method, "resources/subscribe" | "initialize")
}

fn map_session_lookup_error(
    err: SessionLookupError,
    session_id: &str,
    actor: &Actor,
    ctx: &RequestContext,
) -> ProblemResponse {
    let tp = ctx.response_traceparent();
    match err {
        SessionLookupError::NotFound => ProblemDetails::not_found(
            "mcp_session_not_found",
            format!("MCP session `{session_id}` not found or expired"),
            Some(&ctx.instance),
            tp,
        ),
        SessionLookupError::Forbidden => ProblemDetails::from_action_error(
            ActionError::PermissionDenied {
                actor: actor.clone(),
                action: "mcp.session".to_string(),
                reason: format!("MCP session `{session_id}` belongs to a different actor"),
            },
            Some(&ctx.instance),
            tp,
        ),
    }
}

pub(super) async fn handle_mcp_post(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    headers: HeaderMap,
    body: Body,
) -> Response {
    let actor = match authenticate_request(&state, &headers, &ctx) {
        Ok(actor) => actor,
        Err(problem) => return problem.into_response(),
    };

    let mut req: JsonRpcRequest = match extract_json_body(&state, &headers, body, &ctx).await {
        Ok(parsed) => parsed,
        Err(problem) => return problem.into_response(),
    };

    let req_id = req.id.clone().unwrap_or(Value::Null);

    // 1. Validate MCP-Protocol-Version HTTP header if provided.
    if let Some(raw_ver) = extract_header_token(&headers, HEADER_MCP_PROTOCOL_VERSION) {
        if !MCP_SUPPORTED_VERSIONS.contains(&raw_ver) {
            let err = JsonRpcResponse::err(
                req_id,
                ERR_UNSUPPORTED_PROTOCOL_VERSION,
                format!("unsupported MCP-Protocol-Version header `{raw_ver}`"),
                Some(json!({
                    "supported": MCP_SUPPORTED_VERSIONS,
                    "supportedVersions": MCP_SUPPORTED_VERSIONS,
                    "requested": raw_ver,
                })),
            );
            return jsonrpc_http_response(&err, "no-store", None);
        }
        // Mirror header version into params._meta if not explicitly supplied in body.
        let params = req.params.get_or_insert_with(|| json!({}));
        if let Some(obj) = params.as_object_mut() {
            let meta = obj.entry("_meta".to_string()).or_insert_with(|| json!({}));
            if let Some(meta_obj) = meta.as_object_mut() {
                meta_obj
                    .entry(META_PROTOCOL_VERSION.to_string())
                    .or_insert_with(|| Value::String(raw_ver.to_string()));
            }
        }
    }

    // 2. Validate optional routing headers (Mcp-Method / Mcp-Name).
    if let Some(hdr_method) = extract_header_token(&headers, HEADER_MCP_METHOD)
        && hdr_method != req.method
    {
        let err = JsonRpcResponse::err(
            req_id,
            ERR_INVALID_PARAMS,
            format!(
                "Mcp-Method header `{hdr_method}` does not match JSON-RPC method `{}`",
                req.method
            ),
            None,
        );
        return jsonrpc_http_response(&err, "no-store", None);
    }

    if let Some(hdr_name) = extract_header_token(&headers, HEADER_MCP_NAME)
        && req.method == "tools/call"
    {
        let body_name = req
            .params
            .as_ref()
            .and_then(|p| p.get("name"))
            .and_then(Value::as_str);
        if body_name != Some(hdr_name) {
            let err = JsonRpcResponse::err(
                req_id,
                ERR_INVALID_PARAMS,
                format!(
                    "Mcp-Name header `{hdr_name}` does not match tools/call params.name `{}`",
                    body_name.unwrap_or("<missing>")
                ),
                None,
            );
            return jsonrpc_http_response(&err, "no-store", None);
        }
    }

    let method = req.method.clone();
    let incoming_session_id = extract_header_token(&headers, HEADER_MCP_SESSION_ID);

    // 3. Route either to an existing/new persistent session or to the shared stateless adapter.
    let (response_opt, issued_session_id) = match incoming_session_id {
        Some(sid) => match state.mcp_sessions.get_session(sid, &actor) {
            Ok(session) => (session.handle_request(req), Some(session.id.clone())),
            Err(err) => {
                return map_session_lookup_error(err, sid, &actor, &ctx).into_response();
            }
        },
        None if should_issue_session(&method) => {
            let session = state.mcp_sessions.create_session(actor);
            (session.handle_request(req), Some(session.id.clone()))
        }
        None => (state.mcp_sessions.handle_stateless(&actor, req), None),
    };

    match response_opt {
        Some(resp) => {
            let cache_control = if issued_session_id.is_none()
                && resp.error.is_none()
                && is_cacheable_method(&method)
            {
                "public, max-age=3600"
            } else {
                "no-store"
            };
            jsonrpc_http_response(&resp, cache_control, issued_session_id.as_deref())
        }
        None => {
            let mut builder = Response::builder()
                .status(StatusCode::ACCEPTED)
                .header(HEADER_MCP_PROTOCOL_VERSION, MCP_PROTOCOL_VERSION);
            if let Some(sid) = issued_session_id.as_deref()
                && let Ok(hv) = HeaderValue::from_str(sid)
                && let Some(hdrs) = builder.headers_mut()
            {
                hdrs.insert(header::HeaderName::from_static(HEADER_MCP_SESSION_ID), hv);
            }
            builder.body(Body::empty()).unwrap()
        }
    }
}

pub(super) async fn handle_mcp_get(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    headers: HeaderMap,
    RawQuery(raw_query): RawQuery,
) -> Result<Response, ProblemResponse> {
    let actor = authenticate_request(&state, &headers, &ctx)?;
    let tp = ctx.response_traceparent();

    if let Some(raw_ver) = extract_header_token(&headers, HEADER_MCP_PROTOCOL_VERSION)
        && !MCP_SUPPORTED_VERSIONS.contains(&raw_ver)
    {
        return Err(ProblemDetails::bad_request(
            format!("unsupported MCP-Protocol-Version header `{raw_ver}`"),
            Some(&ctx.instance),
            tp,
        ));
    }

    let (target, session_id_hdr, mut session_closed_rx) =
        if let Some(sid) = extract_header_token(&headers, HEADER_MCP_SESSION_ID) {
            let session = state
                .mcp_sessions
                .get_session(sid, &actor)
                .map_err(|err| map_session_lookup_error(err, sid, &actor, &ctx))?;
            let closed_rx = session.subscribe_closed();
            let id = session.id.clone();
            (McpStreamTarget::Session(session), Some(id), Some(closed_rx))
        } else {
            let uris = parse_anonymous_uri_query(raw_query.as_deref())
                .map_err(|msg| ProblemDetails::bad_request(msg, Some(&ctx.instance), tp))?;
            (McpStreamTarget::Anonymous(uris), None, None)
        };

    // Race-free subscription before returning the SSE stream response.
    let mut live_rx = state.events_tx.subscribe();
    let mut shutdown_rx = state.shutdown_tx.subscribe();

    let guard = SseSpanGuard::new(
        Arc::clone(&state.config.observability),
        ctx.span_token.take(),
        ctx.started_at,
        tp.map(ToString::to_string),
    );
    guard.notify(SseLifecycleEvent::Connected {
        last_revision: None,
    });

    let (out_tx, out_rx) = mpsc::channel::<Result<Event, Infallible>>(MCP_SSE_CHANNEL_CAPACITY);
    let keep_alive_interval = state.config.sse_keep_alive_interval;
    let task_guard = Arc::clone(&guard);

    tokio::spawn(async move {
        // Flush response headers promptly using a standard SSE comment frame.
        if out_tx
            .send(Ok(Event::default().comment("mcp-stream-connected")))
            .await
            .is_err()
        {
            task_guard.finish();
            return;
        }

        let mut ticker = tokio::time::interval(keep_alive_interval);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        ticker.tick().await;
        let mut frame_seq: u64 = 0;

        loop {
            tokio::select! {
                biased;
                _ = wait_for_shutdown(&mut shutdown_rx) => {
                    break;
                }
                _ = wait_for_optional_close(&mut session_closed_rx) => {
                    break;
                }
                _ = out_tx.closed() => {
                    break;
                }
                _ = ticker.tick() => {
                    if out_tx.send(Ok(Event::default().comment("keep-alive"))).await.is_err() {
                        break;
                    }
                }
                recv = live_rx.recv() => {
                    match recv {
                        Ok(change) => {
                            let notes = target.notifications_for_change(&change);
                            let mut failed = false;
                            for note in notes {
                                frame_seq += 1;
                                let ev = Event::default()
                                    .event("message")
                                    .id(format!("{}-{frame_seq}", change.revision.value()))
                                    .json_data(&note)
                                    .expect("JsonRpcNotification serializes to JSON");
                                if out_tx.send(Ok(ev)).await.is_err() {
                                    failed = true;
                                    break;
                                }
                            }
                            if failed {
                                break;
                            }
                        }
                        Err(broadcast::error::RecvError::Lagged(skipped)) => {
                            task_guard.notify(SseLifecycleEvent::Lagged { skipped });
                        }
                        Err(broadcast::error::RecvError::Closed) => {
                            break;
                        }
                    }
                }
            }
        }
        task_guard.finish();
    });

    let stream = GuardedSseStream {
        inner: ReceiverStream::new(out_rx),
        guard,
    };
    let mut resp = Sse::new(stream).into_response();
    resp.headers_mut().insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(MEDIA_TYPE_EVENT_STREAM),
    );
    resp.headers_mut().insert(
        header::CACHE_CONTROL,
        HeaderValue::from_static("no-cache, no-transform"),
    );
    resp.headers_mut().insert(
        header::HeaderName::from_static(HEADER_X_ACCEL_BUFFERING),
        HeaderValue::from_static("no"),
    );
    resp.headers_mut().insert(
        header::HeaderName::from_static(HEADER_MCP_PROTOCOL_VERSION),
        HeaderValue::from_static(MCP_PROTOCOL_VERSION),
    );
    if let Some(sid) = session_id_hdr.as_deref()
        && let Ok(hv) = HeaderValue::from_str(sid)
    {
        resp.headers_mut()
            .insert(header::HeaderName::from_static(HEADER_MCP_SESSION_ID), hv);
    }
    Ok(resp)
}

pub(super) async fn handle_mcp_delete(
    State(state): State<GatewayState>,
    Extension(ctx): Extension<RequestContext>,
    headers: HeaderMap,
) -> Result<Response, ProblemResponse> {
    let actor = authenticate_request(&state, &headers, &ctx)?;
    let tp = ctx.response_traceparent();

    let Some(sid) = extract_header_token(&headers, HEADER_MCP_SESSION_ID) else {
        return Err(ProblemDetails::bad_request(
            "DELETE /mcp requires a non-empty `Mcp-Session-Id` header",
            Some(&ctx.instance),
            tp,
        ));
    };

    state
        .mcp_sessions
        .delete_session(sid, &actor)
        .map_err(|err| map_session_lookup_error(err, sid, &actor, &ctx))?;

    Ok(Response::builder()
        .status(StatusCode::NO_CONTENT)
        .header(HEADER_MCP_PROTOCOL_VERSION, MCP_PROTOCOL_VERSION)
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::empty())
        .unwrap())
}

fn parse_anonymous_uri_query(raw_query: Option<&str>) -> Result<HashSet<String>, String> {
    let pairs = parse_query_pairs(raw_query)?;
    let mut uris = HashSet::new();
    for (k, v) in pairs {
        if k != "uri" {
            return Err(format!("unknown query parameter `{k}` on GET /mcp"));
        }
        if !v.is_empty() {
            uris.insert(v);
        }
    }
    if uris.is_empty() {
        uris.insert(URI_SEMANTIC_SUMMARY.to_string());
    }
    Ok(uris)
}

async fn wait_for_optional_close(rx: &mut Option<watch::Receiver<bool>>) {
    match rx {
        Some(closed_rx) => wait_for_shutdown(closed_rx).await,
        None => std::future::pending::<()>().await,
    }
}
