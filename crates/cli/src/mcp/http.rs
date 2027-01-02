//! Streamable HTTP `/mcp` transport for the Ironside developer MCP `2026-07-28` server.

use std::io;
use std::sync::Arc;

use axum::body::Body;
use axum::extract::State;
use axum::response::Response;
use axum::routing::post;
use http::{HeaderMap, StatusCode, header};
use ironside_protocol::jsonrpc::{
    ERR_INVALID_PARAMS, ERR_PARSE_ERROR, JsonRpcRequest, JsonRpcResponse,
};
use ironside_protocol::mcp::{
    ERR_UNSUPPORTED_PROTOCOL_VERSION, MCP_PROTOCOL_VERSION, MCP_SUPPORTED_VERSIONS,
    META_PROTOCOL_VERSION,
};
use serde_json::{Value, json};

use super::DevMcpServer;

pub fn build_http_router(server: DevMcpServer) -> axum::Router {
    axum::Router::new()
        .route("/mcp", post(handle_http_mcp))
        .with_state(Arc::new(server))
}

async fn handle_http_mcp(
    State(server): State<Arc<DevMcpServer>>,
    headers: HeaderMap,
    body: axum::body::Bytes,
) -> Response {
    let mut req: JsonRpcRequest = match serde_json::from_slice(&body) {
        Ok(r) => r,
        Err(err) => {
            let resp = JsonRpcResponse::err(
                Value::Null,
                ERR_PARSE_ERROR,
                format!("malformed JSON-RPC body: {err}"),
                None,
            );
            return json_response(&resp, "no-store");
        }
    };
    let req_id = req.id.clone().unwrap_or(Value::Null);

    if let Some(raw_ver) = headers
        .get("mcp-protocol-version")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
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
            return json_response(&err, "no-store");
        }
        let params = req.params.get_or_insert_with(|| json!({}));
        if let Some(obj) = params.as_object_mut() {
            let meta = obj.entry("_meta".to_string()).or_insert_with(|| json!({}));
            if let Some(m) = meta.as_object_mut() {
                m.entry(META_PROTOCOL_VERSION.to_string())
                    .or_insert_with(|| Value::String(raw_ver.to_string()));
            }
        }
    }

    if let Some(hdr_method) = headers
        .get("mcp-method")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        && hdr_method != req.method
    {
        let err = JsonRpcResponse::err(
            req_id,
            ERR_INVALID_PARAMS,
            format!("Mcp-Method `{hdr_method}` mismatches `{}`", req.method),
            None,
        );
        return json_response(&err, "no-store");
    }

    let method = req.method.clone();
    match server.handle_request(req) {
        Some(resp) => {
            let cache = if resp.error.is_none()
                && matches!(
                    method.as_str(),
                    "server/discover" | "tools/list" | "resources/list"
                ) {
                "public, max-age=3600"
            } else {
                "no-store"
            };
            json_response(&resp, cache)
        }
        None => Response::builder()
            .status(StatusCode::ACCEPTED)
            .header("mcp-protocol-version", MCP_PROTOCOL_VERSION)
            .body(Body::empty())
            .unwrap(),
    }
}

fn json_response(resp: &JsonRpcResponse, cache_control: &'static str) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CACHE_CONTROL, cache_control)
        .header("mcp-protocol-version", MCP_PROTOCOL_VERSION)
        .body(Body::from(serde_json::to_vec(resp).unwrap()))
        .unwrap()
}

pub fn run_http_server(server: DevMcpServer, bind: &str) -> u8 {
    let rt = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(rt) => rt,
        Err(err) => {
            eprintln!("error[runtime]: failed to start tokio runtime: {err}");
            return ironside_protocol::cli::EXIT_INTERNAL;
        }
    };
    let router = build_http_router(server);
    let result: io::Result<()> = rt.block_on(async move {
        let listener = tokio::net::TcpListener::bind(bind).await?;
        eprintln!("[ironside-mcp] listening on http://{bind}/mcp (MCP {MCP_PROTOCOL_VERSION})");
        axum::serve(listener, router).await
    });
    match result {
        Ok(()) => ironside_protocol::cli::EXIT_OK,
        Err(err) => {
            eprintln!("error[mcp_http]: {err}");
            ironside_protocol::cli::EXIT_INTERNAL
        }
    }
}
