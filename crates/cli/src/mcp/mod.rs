//! Unified Ironside developer MCP `2026-07-28` server (`is mcp`).

pub mod catalog;
pub mod hardware_tools;
#[cfg(feature = "http")]
pub mod http;
#[cfg(all(test, feature = "http"))]
mod http_tests;
pub mod resources;
pub mod tools;

use std::io::{self, BufRead, Write};
use std::path::PathBuf;

use ironside_protocol::jsonrpc::{
    ERR_INVALID_REQUEST, ERR_METHOD_NOT_FOUND, ERR_PARSE_ERROR, JSONRPC_VERSION, JsonRpcRequest,
    JsonRpcResponse, read_json_line, write_json_line,
};
use ironside_protocol::mcp::{
    ERR_UNSUPPORTED_PROTOCOL_VERSION, MCP_PROTOCOL_VERSION, MCP_SUPPORTED_VERSIONS,
    META_SERVER_INFO, validate_mcp_protocol_version,
};
use serde_json::{Value, json};

use crate::cli::args::McpTransport;

#[derive(Debug, Clone)]
pub struct DevMcpServer {
    pub discovery_dir: Option<PathBuf>,
    pub default_pid: Option<u32>,
    pub default_endpoint: Option<String>,
}

impl DevMcpServer {
    pub fn new(
        discovery_dir: Option<PathBuf>,
        default_pid: Option<u32>,
        default_endpoint: Option<String>,
    ) -> Self {
        Self {
            discovery_dir,
            default_pid,
            default_endpoint,
        }
    }

    pub fn handle_request(&self, request: JsonRpcRequest) -> Option<JsonRpcResponse> {
        if request.jsonrpc != JSONRPC_VERSION {
            return request.id.map(|id| {
                JsonRpcResponse::err(
                    id,
                    ERR_INVALID_REQUEST,
                    format!("unsupported jsonrpc version `{}`", request.jsonrpc),
                    None,
                )
            });
        }
        let id = request.id?;
        let params = request.params.unwrap_or_else(|| json!({}));
        if let Err(requested) = validate_mcp_protocol_version(&params) {
            return Some(JsonRpcResponse::err(
                id,
                ERR_UNSUPPORTED_PROTOCOL_VERSION,
                format!("unsupported MCP protocol version `{requested}`"),
                Some(json!({
                    "supported": MCP_SUPPORTED_VERSIONS,
                    "supportedVersions": MCP_SUPPORTED_VERSIONS,
                    "requested": requested,
                })),
            ));
        }

        let mut resp = match request.method.as_str() {
            "server/discover" => self.handle_discover(id),
            "initialize" => self.handle_initialize(id),
            "ping" => JsonRpcResponse::ok(id, json!({})),
            "resources/list" => resources::list_resources(id),
            "resources/read" => resources::read_resource(id, &params),
            "tools/list" => catalog::list_tools(id),
            "tools/call" => tools::call_tool(self, id, &params),
            other => JsonRpcResponse::err(
                id,
                ERR_METHOD_NOT_FOUND,
                format!("method `{other}` not found"),
                None,
            ),
        };
        decorate_server_result(&mut resp);
        Some(resp)
    }

    fn handle_discover(&self, id: Value) -> JsonRpcResponse {
        JsonRpcResponse::ok(
            id,
            json!({
                "resultType": "complete",
                "supportedVersions": MCP_SUPPORTED_VERSIONS,
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false },
                    "extensions": {}
                },
                "instructions": "Ironside developer MCP server (stateless 2026-07-28). Inspect core JSON Schemas, semantic families, traces, and attach to local Debug Mode Ironside apps.",
                "ttlMs": 3_600_000,
                "cacheScope": "public"
            }),
        )
    }

    fn handle_initialize(&self, id: Value) -> JsonRpcResponse {
        JsonRpcResponse::ok(
            id,
            json!({
                "resultType": "complete",
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "supportedVersions": MCP_SUPPORTED_VERSIONS,
                "capabilities": {
                    "tools": { "listChanged": false },
                    "resources": { "subscribe": false, "listChanged": false }
                },
                "serverInfo": {
                    "name": "ironside-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                }
            }),
        )
    }
}

fn decorate_server_result(resp: &mut JsonRpcResponse) {
    let Some(Value::Object(obj)) = resp.result.as_mut() else {
        return;
    };
    obj.entry("resultType".to_string())
        .or_insert_with(|| json!("complete"));
    let meta = obj.entry("_meta".to_string()).or_insert_with(|| json!({}));
    if let Some(meta_obj) = meta.as_object_mut() {
        meta_obj
            .entry(META_SERVER_INFO.to_string())
            .or_insert_with(|| {
                json!({
                    "name": "ironside-mcp",
                    "version": env!("CARGO_PKG_VERSION")
                })
            });
    }
}

pub fn serve_stream<R: BufRead, W: Write>(
    server: &DevMcpServer,
    mut reader: R,
    mut writer: W,
) -> io::Result<()> {
    while let Some(line) = read_json_line(&mut reader)? {
        match serde_json::from_str::<JsonRpcRequest>(&line) {
            Ok(req) => {
                if let Some(resp) = server.handle_request(req) {
                    write_json_line(&mut writer, &resp)?;
                }
            }
            Err(err) => {
                let resp = JsonRpcResponse::err(
                    Value::Null,
                    ERR_PARSE_ERROR,
                    format!("malformed JSON-RPC frame: {err}"),
                    None,
                );
                write_json_line(&mut writer, &resp)?;
            }
        }
    }
    Ok(())
}

pub fn run(
    transport: McpTransport,
    bind: String,
    pid: Option<u32>,
    endpoint: Option<String>,
    discovery_dir: Option<PathBuf>,
) -> u8 {
    let server = DevMcpServer::new(discovery_dir, pid, endpoint);
    match transport {
        McpTransport::Stdio => {
            let stdin = io::stdin();
            let stdout = io::stdout();
            if let Err(err) = serve_stream(&server, stdin.lock(), stdout.lock()) {
                eprintln!("error[mcp_stdio]: {err}");
                return ironside_protocol::cli::EXIT_INTERNAL;
            }
            ironside_protocol::cli::EXIT_OK
        }
        McpTransport::Http => {
            #[cfg(feature = "http")]
            {
                http::run_http_server(server, &bind)
            }
            #[cfg(not(feature = "http"))]
            {
                let _ = bind;
                eprintln!(
                    "error[feature_disabled]: Streamable HTTP transport requires the `http` feature"
                );
                ironside_protocol::cli::EXIT_USAGE_OR_CONTRACT
            }
        }
    }
}
