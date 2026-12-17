use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ironside_core::agent::Actor;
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
    CachedAction, classify_jsonrpc_response_error, execute_tools_call, extract_meta_trace,
};

/// Pinned Model Context Protocol specification version date.
pub const MCP_PROTOCOL_VERSION: &str = "2025-03-26";

/// Per-connection MCP server adapter binding an `Actor` and subscription set to a `KernelHandle`.
pub struct McpServerAdapter {
    kernel: KernelHandle,
    actor: Actor,
    subscribed_uris: HashSet<String>,
    action_cache: HashMap<String, CachedAction>,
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
        Self {
            kernel,
            actor,
            subscribed_uris: HashSet::new(),
            action_cache: HashMap::new(),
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

    /// Handles a single JSON-RPC 2.0 message, returning `None` for notifications (messages without an `id`).
    pub fn handle_request(&mut self, request: JsonRpcRequest) -> Option<JsonRpcResponse> {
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
        let response = match request.method.as_str() {
            "initialize" => self.handle_initialize(id),
            "ping" => JsonRpcResponse::ok(id, json!({})),
            "resources/list" => resources::list_resources(id),
            "resources/templates/list" => resources::list_resource_templates(id),
            "resources/read" => self.handle_resources_read(id, &params),
            "resources/subscribe" => self.handle_subscription(id, &params, true),
            "resources/unsubscribe" => self.handle_subscription(id, &params, false),
            "tools/list" => self.handle_tools_list(id),
            "tools/call" => self.handle_tools_call(id, &params),
            other => JsonRpcResponse::err(
                id,
                ERR_METHOD_NOT_FOUND,
                format!("method `{other}` not found"),
                None,
            ),
        };
        Some(response)
    }

    /// Maps a `KernelChangeEvent` to MCP `notifications/resources/updated` notifications for subscribed URIs.
    pub fn notifications_for_change(&self, event: &KernelChangeEvent) -> Vec<JsonRpcNotification> {
        resources::notifications_for_change(&self.subscribed_uris, event)
    }

    fn handle_initialize(&self, id: Value) -> JsonRpcResponse {
        let snap = self.kernel.snapshot().wait();
        JsonRpcResponse::ok(
            id,
            json!({
                "protocolVersion": MCP_PROTOCOL_VERSION,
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

    fn handle_resources_read(&self, id: Value, params: &Value) -> JsonRpcResponse {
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
                actor: &self.actor,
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

    fn handle_tools_list(&self, id: Value) -> JsonRpcResponse {
        let tools: Vec<Value> = self
            .kernel
            .actions(Some(self.actor.clone()))
            .wait()
            .into_iter()
            .map(|desc| {
                let mut schema = desc.input_schema;
                ensure_draft_2020_12_schema_tag(&mut schema);
                json!({
                    "name": desc.name,
                    "title": desc.title,
                    "description": desc.description,
                    "inputSchema": schema,
                    "annotations": { "risk": desc.risk, "audit": desc.audit }
                })
            })
            .collect();
        JsonRpcResponse::ok(id, json!({ "tools": tools }))
    }

    fn handle_tools_call(&mut self, id: Value, params: &Value) -> JsonRpcResponse {
        let incoming = normalize_incoming_trace(
            ProtocolKind::Mcp,
            extract_meta_trace(params.get("_meta")),
            self.telemetry.as_ref(),
        );
        let name = params.get("name").and_then(Value::as_str);
        let token = self.telemetry.start_mcp_tool_call(&McpToolCallStart {
            protocol_version: MCP_PROTOCOL_VERSION,
            action: name,
            actor: &self.actor,
            parent_trace: incoming.normalized.as_ref(),
            parsed_parent: incoming.parsed_parent,
            diagnostics: &incoming.diagnostics,
            had_invalid_traceparent: incoming.had_invalid_traceparent,
        });
        let (resp, finish) = execute_tools_call(
            &self.kernel,
            &self.actor,
            &mut self.action_cache,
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
