use std::collections::HashSet;
use std::sync::Arc;

use ironside_core::agent::{ActionRisk, Actor};
use ironside_kernel::{KernelChangeEvent, KernelHandle};
use serde_json::{Value, json};

use crate::jsonrpc::{
    ERR_INVALID_PARAMS, ERR_INVALID_REQUEST, ERR_METHOD_NOT_FOUND, JSONRPC_VERSION,
    JsonRpcNotification, JsonRpcRequest, JsonRpcResponse,
};
use crate::schema::ensure_draft_2020_12_schema_tag;
use crate::telemetry::{
    McpResourceReadFinish, McpResourceReadStart, McpSubscriptionFinish, McpSubscriptionStart,
    McpToolCallStart, NoopProtocolTelemetry, ProtocolKind, ProtocolTelemetry,
    normalize_incoming_trace,
};

use super::resources;
use super::tools::{
    McpActionCache, classify_jsonrpc_response_error, execute_tools_call, extract_meta_trace,
};

/// Latest Model Context Protocol specification version date (`https://modelcontextprotocol.io/specification/2026-07-28`).
pub const MCP_PROTOCOL_VERSION: &str = "2026-07-28";

/// Legacy stateful MCP specification version retained for backward compatibility.
pub const MCP_LEGACY_PROTOCOL_VERSION: &str = "2025-03-26";

/// Ordered list of MCP protocol versions accepted by Ironside servers (newest first).
pub const MCP_SUPPORTED_VERSIONS: &[&str] =
    &["2026-07-28", "2025-11-25", "2025-06-18", "2025-03-26"];

/// Official MCP `2026-07-28` JSON-RPC error code for unsupported protocol versions (SEP-2575).
pub const ERR_UNSUPPORTED_PROTOCOL_VERSION: i64 = -32022;

/// Reserved `_meta` key carrying per-request protocol version in MCP `2026-07-28`.
pub const META_PROTOCOL_VERSION: &str = "io.modelcontextprotocol/protocolVersion";

/// Reserved `_meta` key carrying server identity on MCP `2026-07-28` results.
pub const META_SERVER_INFO: &str = "io.modelcontextprotocol/serverInfo";

/// Validates an optional `_meta["io.modelcontextprotocol/protocolVersion"]` field against
/// [`MCP_SUPPORTED_VERSIONS`], returning the unsupported requested version on mismatch.
pub fn validate_mcp_protocol_version(params: &Value) -> Result<(), String> {
    let Some(requested) = params
        .get("_meta")
        .and_then(|m| m.get(META_PROTOCOL_VERSION))
        .and_then(Value::as_str)
    else {
        return Ok(());
    };
    if MCP_SUPPORTED_VERSIONS.contains(&requested) {
        Ok(())
    } else {
        Err(requested.to_string())
    }
}

/// Per-connection MCP server adapter binding an `Actor` and subscription set to a `KernelHandle`.
pub struct McpServerAdapter {
    kernel: KernelHandle,
    actor: Actor,
    subscribed_uris: HashSet<String>,
    action_cache: Arc<McpActionCache>,
    telemetry: Arc<dyn ProtocolTelemetry>,
}

impl McpServerAdapter {
    pub fn new(kernel: KernelHandle, actor: Actor) -> Self {
        Self::with_telemetry(kernel, actor, Arc::new(NoopProtocolTelemetry))
    }

    pub fn with_telemetry(
        kernel: KernelHandle,
        actor: Actor,
        telemetry: Arc<dyn ProtocolTelemetry>,
    ) -> Self {
        Self::with_shared_cache(kernel, actor, Arc::new(McpActionCache::new()), telemetry)
    }

    /// Creates an adapter reusing a caller-supplied compiled JSON Schema action cache.
    pub fn with_shared_cache(
        kernel: KernelHandle,
        actor: Actor,
        action_cache: Arc<McpActionCache>,
        telemetry: Arc<dyn ProtocolTelemetry>,
    ) -> Self {
        Self {
            kernel,
            actor,
            subscribed_uris: HashSet::new(),
            action_cache,
            telemetry,
        }
    }

    pub fn kernel(&self) -> &KernelHandle {
        &self.kernel
    }

    pub fn actor(&self) -> &Actor {
        &self.actor
    }

    pub fn subscribed_uris(&self) -> &HashSet<String> {
        &self.subscribed_uris
    }

    pub fn action_cache(&self) -> &Arc<McpActionCache> {
        &self.action_cache
    }

    pub fn clear_subscriptions(&mut self) {
        self.subscribed_uris.clear();
    }

    /// Handles a single JSON-RPC 2.0 message, returning `None` for notifications (messages without an `id`).
    pub fn handle_request(&mut self, request: JsonRpcRequest) -> Option<JsonRpcResponse> {
        let (id, method, params) = match self.prepare_request(request) {
            PreparedRequest::IgnoreNotification => return None,
            PreparedRequest::ImmediateError(resp) => return Some(resp),
            PreparedRequest::Ready { id, method, params } => (id, method, params),
        };

        let mut response = match method.as_str() {
            "resources/subscribe" => self.handle_subscription(id, &params, true),
            "resources/unsubscribe" => self.handle_subscription(id, &params, false),
            _ => self.dispatch_stateless_method(&self.actor, id, &method, &params),
        };
        self.decorate_mcp_2026_result(&mut response);
        Some(response)
    }

    /// Handles a stateless JSON-RPC 2.0 request on behalf of `actor`, reusing `self.action_cache`
    /// concurrently without mutating per-session subscriptions.
    pub fn handle_stateless_request(
        &self,
        actor: &Actor,
        request: JsonRpcRequest,
    ) -> Option<JsonRpcResponse> {
        let (id, method, params) = match self.prepare_request(request) {
            PreparedRequest::IgnoreNotification => return None,
            PreparedRequest::ImmediateError(resp) => return Some(resp),
            PreparedRequest::Ready { id, method, params } => (id, method, params),
        };

        let mut response = match method.as_str() {
            "resources/subscribe" => JsonRpcResponse::err(
                id,
                ERR_INVALID_REQUEST,
                "resources/subscribe requires a stateful MCP session",
                None,
            ),
            "resources/unsubscribe" => match params.get("uri").and_then(Value::as_str) {
                Some(_) => JsonRpcResponse::ok(id, json!({})),
                None => JsonRpcResponse::err(
                    id,
                    ERR_INVALID_PARAMS,
                    "resources/unsubscribe requires string `uri`",
                    None,
                ),
            },
            _ => self.dispatch_stateless_method(actor, id, &method, &params),
        };
        self.decorate_mcp_2026_result(&mut response);
        Some(response)
    }

    fn prepare_request(&self, request: JsonRpcRequest) -> PreparedRequest {
        if request.jsonrpc != JSONRPC_VERSION {
            return match request.id {
                Some(id) => PreparedRequest::ImmediateError(JsonRpcResponse::err(
                    id,
                    ERR_INVALID_REQUEST,
                    format!("unsupported jsonrpc version `{}`", request.jsonrpc),
                    None,
                )),
                None => PreparedRequest::IgnoreNotification,
            };
        }

        let Some(id) = request.id else {
            return PreparedRequest::IgnoreNotification;
        };
        let params = request.params.unwrap_or_else(|| json!({}));
        if let Err(requested) = validate_mcp_protocol_version(&params) {
            return PreparedRequest::ImmediateError(JsonRpcResponse::err(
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

        PreparedRequest::Ready {
            id,
            method: request.method,
            params,
        }
    }

    fn dispatch_stateless_method(
        &self,
        actor: &Actor,
        id: Value,
        method: &str,
        params: &Value,
    ) -> JsonRpcResponse {
        match method {
            "server/discover" => self.handle_discover(id),
            "initialize" => self.handle_initialize(id),
            "ping" => JsonRpcResponse::ok(id, json!({})),
            "resources/list" => resources::list_resources(id),
            "resources/templates/list" => resources::list_resource_templates(id),
            "resources/read" => self.handle_resources_read(actor, id, params),
            "tools/list" => self.handle_tools_list(actor, id),
            "tools/call" => self.handle_tools_call(actor, id, params),
            other => JsonRpcResponse::err(
                id,
                ERR_METHOD_NOT_FOUND,
                format!("method `{other}` not found"),
                None,
            ),
        }
    }

    fn decorate_mcp_2026_result(&self, response: &mut JsonRpcResponse) {
        let Some(Value::Object(obj)) = response.result.as_mut() else {
            return;
        };
        obj.entry("resultType".to_string())
            .or_insert_with(|| json!("complete"));
        let snap = self.kernel.snapshot().wait();
        let server_info = json!({
            "name": format!("ironside-mcp:{}", snap.metadata.id),
            "version": snap.metadata.version,
        });
        let meta = obj.entry("_meta".to_string()).or_insert_with(|| json!({}));
        if let Some(meta_obj) = meta.as_object_mut() {
            meta_obj
                .entry(META_SERVER_INFO.to_string())
                .or_insert(server_info);
        }
    }

    /// Maps a `KernelChangeEvent` to MCP `notifications/resources/updated` notifications for subscribed URIs.
    pub fn notifications_for_change(&self, event: &KernelChangeEvent) -> Vec<JsonRpcNotification> {
        resources::notifications_for_change(&self.subscribed_uris, event)
    }

    fn handle_discover(&self, id: Value) -> JsonRpcResponse {
        JsonRpcResponse::ok(
            id,
            json!({
                "resultType": "complete",
                "supportedVersions": MCP_SUPPORTED_VERSIONS,
                "capabilities": {
                    "resources": { "subscribe": true, "listChanged": false },
                    "tools": { "listChanged": false },
                    "extensions": {}
                },
                "instructions": "Ironside Agent Kernel MCP server (stateless 2026-07-28). Read semantic resources and invoke typed actions via tools/call.",
                "ttlMs": 3_600_000,
                "cacheScope": "public"
            }),
        )
    }

    fn handle_initialize(&self, id: Value) -> JsonRpcResponse {
        let snap = self.kernel.snapshot().wait();
        JsonRpcResponse::ok(
            id,
            json!({
                "resultType": "complete",
                "protocolVersion": MCP_PROTOCOL_VERSION,
                "supportedVersions": MCP_SUPPORTED_VERSIONS,
                "capabilities": {
                    "resources": { "subscribe": true, "listChanged": false },
                    "tools": { "listChanged": false }
                },
                "serverInfo": {
                    "name": format!("ironside-mcp:{}", snap.metadata.id),
                    "version": snap.metadata.version
                }
            }),
        )
    }

    fn handle_resources_read(&self, actor: &Actor, id: Value, params: &Value) -> JsonRpcResponse {
        let incoming = normalize_incoming_trace(
            ProtocolKind::Mcp,
            extract_meta_trace(params.get("_meta")),
            self.telemetry.as_ref(),
        );
        let template =
            resources::normalize_resource_template(params.get("uri").and_then(Value::as_str));
        let token = self
            .telemetry
            .start_mcp_resource_read(&McpResourceReadStart {
                protocol_version: MCP_PROTOCOL_VERSION,
                resource_template: template,
                actor,
                parent_trace: incoming.normalized.as_ref(),
                parsed_parent: incoming.parsed_parent,
                diagnostics: &incoming.diagnostics,
                had_invalid_traceparent: incoming.had_invalid_traceparent,
            });
        let resp = resources::read_resource(&self.kernel, id, params);
        if let Some(tok) = token {
            let (code, err_type, internal) = classify_jsonrpc_response_error(&resp);
            self.telemetry.finish_mcp_resource_read(
                tok,
                &McpResourceReadFinish {
                    jsonrpc_error_code: code,
                    error_type: err_type,
                    is_internal_error: internal,
                },
            );
        }
        resp
    }

    fn handle_subscription(
        &mut self,
        id: Value,
        params: &Value,
        subscribe: bool,
    ) -> JsonRpcResponse {
        let method = if subscribe {
            "resources/subscribe"
        } else {
            "resources/unsubscribe"
        };
        let incoming = normalize_incoming_trace(
            ProtocolKind::Mcp,
            extract_meta_trace(params.get("_meta")),
            self.telemetry.as_ref(),
        );
        let raw_uri = params.get("uri").and_then(Value::as_str);
        let template = resources::normalize_resource_template(raw_uri);
        let token = self
            .telemetry
            .start_mcp_subscription(&McpSubscriptionStart {
                protocol_version: MCP_PROTOCOL_VERSION,
                method,
                resource_template: template,
                actor: &self.actor,
                parent_trace: incoming.normalized.as_ref(),
                parsed_parent: incoming.parsed_parent,
                diagnostics: &incoming.diagnostics,
                had_invalid_traceparent: incoming.had_invalid_traceparent,
            });
        let resp = match raw_uri {
            Some(uri) => {
                if subscribe {
                    self.subscribed_uris.insert(uri.to_string());
                } else {
                    self.subscribed_uris.remove(uri);
                }
                JsonRpcResponse::ok(id, json!({}))
            }
            None => JsonRpcResponse::err(
                id,
                ERR_INVALID_PARAMS,
                format!("{method} requires string `uri`"),
                None,
            ),
        };
        if let Some(tok) = token {
            let (code, err_type, internal) = classify_jsonrpc_response_error(&resp);
            self.telemetry.finish_mcp_subscription(
                tok,
                &McpSubscriptionFinish {
                    jsonrpc_error_code: code,
                    error_type: err_type,
                    is_internal_error: internal,
                },
            );
        }
        resp
    }

    fn handle_tools_list(&self, actor: &Actor, id: Value) -> JsonRpcResponse {
        let tools: Vec<Value> = self
            .kernel
            .actions(Some(actor.clone()))
            .wait()
            .into_iter()
            .map(|desc| {
                let mut schema = desc.input_schema;
                ensure_draft_2020_12_schema_tag(&mut schema);
                let mut entry = json!({
                    "name": desc.name,
                    "title": desc.title,
                    "description": desc.description,
                    "inputSchema": schema,
                    "annotations": {
                        "readOnlyHint": matches!(desc.risk, ActionRisk::Read),
                        "destructiveHint": matches!(desc.risk, ActionRisk::Destructive),
                        "idempotentHint": matches!(desc.risk, ActionRisk::Read),
                        "openWorldHint": matches!(desc.risk, ActionRisk::External),
                        "risk": desc.risk,
                        "audit": desc.audit
                    }
                });
                if let Some(mut output_schema) = desc.output_schema {
                    ensure_draft_2020_12_schema_tag(&mut output_schema);
                    entry["outputSchema"] = output_schema;
                }
                entry
            })
            .collect();
        JsonRpcResponse::ok(id, json!({ "tools": tools }))
    }

    fn handle_tools_call(&self, actor: &Actor, id: Value, params: &Value) -> JsonRpcResponse {
        let incoming = normalize_incoming_trace(
            ProtocolKind::Mcp,
            extract_meta_trace(params.get("_meta")),
            self.telemetry.as_ref(),
        );
        let name = params.get("name").and_then(Value::as_str);
        let token = self.telemetry.start_mcp_tool_call(&McpToolCallStart {
            protocol_version: MCP_PROTOCOL_VERSION,
            action: name,
            actor,
            parent_trace: incoming.normalized.as_ref(),
            parsed_parent: incoming.parsed_parent,
            diagnostics: &incoming.diagnostics,
            had_invalid_traceparent: incoming.had_invalid_traceparent,
        });
        let (resp, finish) = execute_tools_call(
            &self.kernel,
            actor,
            &self.action_cache,
            id,
            params,
            name,
            &incoming,
            token.as_ref(),
        );
        if let Some(tok) = token {
            self.telemetry.finish_mcp_tool_call(tok, &finish);
        }
        resp
    }
}

enum PreparedRequest {
    IgnoreNotification,
    ImmediateError(JsonRpcResponse),
    Ready {
        id: Value,
        method: String,
        params: Value,
    },
}
