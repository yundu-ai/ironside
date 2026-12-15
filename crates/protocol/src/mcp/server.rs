use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use ironside_core::agent::{
    ActionError, ActionRequest, Actor, DispatchOutcome, Revision, TraceContext,
};
use ironside_core::semantic::SemanticKey;
use ironside_kernel::{KernelChangeEvent, KernelHandle};
use serde_json::{Value, json};

use crate::jsonrpc::{
    ERR_APPROVAL_ERROR, ERR_INTERNAL_ERROR, ERR_INVALID_PARAMS, ERR_INVALID_REQUEST,
    ERR_LEASE_CONFLICT, ERR_METHOD_NOT_FOUND, ERR_PERMISSION_DENIED, ERR_REVISION_CONFLICT,
    ERR_SCHEMA_VALIDATION, ERR_TARGET_NOT_FOUND, JSONRPC_VERSION, JsonRpcNotification,
    JsonRpcRequest, JsonRpcResponse,
};
use crate::schema::{
    SchemaValidationError, ensure_draft_2020_12_schema_tag, get_or_compile_action_validator,
    run_validator,
};

use super::resources;

/// 锁定的 Model Context Protocol 规范版本日期。
pub const MCP_PROTOCOL_VERSION: &str = "2025-03-26";

struct CachedAction {
    name: String,
    input_validator: Result<Arc<jsonschema::Validator>, SchemaValidationError>,
    output_validator: Option<Result<Arc<jsonschema::Validator>, SchemaValidationError>>,
}

/// 绑定特定连接 `Actor` 与 `KernelHandle` 的无状态/会话态 MCP 协议适配器。
pub struct McpServerAdapter {
    kernel: KernelHandle,
    actor: Actor,
    subscribed_uris: HashSet<String>,
    action_cache: HashMap<String, CachedAction>,
}

impl McpServerAdapter {
    pub fn new(kernel: KernelHandle, actor: Actor) -> Self {
        Self {
            kernel,
            actor,
            subscribed_uris: HashSet::new(),
            action_cache: HashMap::new(),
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

    /// 处理单条 JSON-RPC 2.0 请求；对于无 `id` 的通知报文返回 `None`。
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
            "resources/read" => resources::read_resource(&self.kernel, id, &params),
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

    /// 将内核变更广播事件映射为已订阅 URI 的 MCP `notifications/resources/updated` 通知列表。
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
        let Some(uri) = params.get("uri").and_then(Value::as_str) else {
            return JsonRpcResponse::err(
                id,
                ERR_INVALID_PARAMS,
                format!("{method} requires string `uri`"),
                None,
            );
        };
        if subscribe {
            self.subscribed_uris.insert(uri.to_string());
        } else {
            self.subscribed_uris.remove(uri);
        }
        JsonRpcResponse::ok(id, json!({}))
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
                    "annotations": { "risk": desc.risk }
                })
            })
            .collect();
        JsonRpcResponse::ok(id, json!({ "tools": tools }))
    }

    fn ensure_action_cached(&mut self, name: &str) -> bool {
        if self.action_cache.contains_key(name) {
            return true;
        }
        self.action_cache.clear();
        for desc in self.kernel.actions(None).wait() {
            let input_validator = get_or_compile_action_validator(&desc.input_schema);
            let output_validator = desc
                .output_schema
                .as_ref()
                .map(get_or_compile_action_validator);
            self.action_cache.insert(
                desc.name.clone(),
                CachedAction {
                    name: desc.name,
                    input_validator,
                    output_validator,
                },
            );
        }
        self.action_cache.contains_key(name)
    }

    fn handle_tools_call(&mut self, id: Value, params: &Value) -> JsonRpcResponse {
        let Some(name) = params.get("name").and_then(Value::as_str) else {
            return JsonRpcResponse::err(
                id,
                ERR_INVALID_PARAMS,
                "tools/call requires string `name`",
                None,
            );
        };
        let arguments = params
            .get("arguments")
            .cloned()
            .unwrap_or_else(|| json!({}));

        if !self.ensure_action_cached(name) {
            return map_action_error_response(
                id,
                ActionError::UnknownAction {
                    action: name.to_string(),
                },
            );
        }
        let cached = &self.action_cache[name];
        if let Some(resp) = validate_tool_arguments(id.clone(), cached, &arguments) {
            return resp;
        }

        let request = match build_tool_request(&self.actor, name, arguments, params.get("_meta")) {
            Ok(req) => req,
            Err(msg) => return JsonRpcResponse::err(id, ERR_INVALID_PARAMS, msg, None),
        };

        match self.kernel.dispatch(request).wait() {
            Ok(outcome) => {
                if let DispatchOutcome::Applied(ref applied) = outcome
                    && let Some(out_val) = &cached.output_validator
                {
                    let res = match out_val {
                        Ok(validator) => run_validator(validator, &applied.output),
                        Err(err) => Err(err.clone()),
                    };
                    if let Err(err) = res {
                        return JsonRpcResponse::err(
                            id,
                            ERR_INTERNAL_ERROR,
                            format!(
                                "action `{}` output violated output_schema: {err}",
                                cached.name
                            ),
                            None,
                        );
                    }
                }
                let structured = serde_json::to_value(&outcome)
                    .expect("DispatchOutcome serializes to JSON Value");
                let text = serde_json::to_string(&structured).unwrap_or_default();
                let is_pending = matches!(outcome, DispatchOutcome::PendingApproval(_));
                JsonRpcResponse::ok(
                    id,
                    json!({
                        "content": [{ "type": "text", "text": text }],
                        "structuredContent": structured,
                        "isError": false,
                        "_meta": { "pendingApproval": is_pending }
                    }),
                )
            }
            Err(err) => map_action_error_response(id, err),
        }
    }
}

fn build_tool_request(
    actor: &Actor,
    name: &str,
    arguments: Value,
    meta: Option<&Value>,
) -> Result<ActionRequest, String> {
    let mut request = ActionRequest::new(actor.clone(), name.to_string(), arguments);
    if let Some(meta_obj) = meta {
        if let Some(raw_target) = meta_obj.get("target").and_then(Value::as_str) {
            let key = SemanticKey::new(raw_target)
                .map_err(|err| format!("invalid _meta.target: {err}"))?;
            request = request.with_target(key);
        }
        if let Some(rev) = meta_obj.get("expected_revision").and_then(Value::as_u64) {
            request = request.with_expected_revision(Revision::new(rev));
        }
        if let Some(tp) = meta_obj.get("traceparent").and_then(Value::as_str) {
            let tracestate = meta_obj
                .get("tracestate")
                .and_then(Value::as_str)
                .map(ToString::to_string);
            request = request.with_trace(TraceContext {
                traceparent: Some(tp.to_string()),
                tracestate,
            });
        }
    }
    Ok(request)
}

fn validate_tool_arguments(
    id: Value,
    cached: &CachedAction,
    arguments: &Value,
) -> Option<JsonRpcResponse> {
    let validation = match &cached.input_validator {
        Ok(validator) => run_validator(validator, arguments),
        Err(err) => Err(err.clone()),
    };
    match validation {
        Ok(()) => None,
        Err(SchemaValidationError::InvalidSchema(msg)) => Some(JsonRpcResponse::err(
            id,
            ERR_INTERNAL_ERROR,
            format!("action `{}` has invalid input_schema: {msg}", cached.name),
            None,
        )),
        Err(err @ SchemaValidationError::ValidationFailed(_)) => Some(JsonRpcResponse::err(
            id,
            ERR_SCHEMA_VALIDATION,
            err.to_string(),
            Some(json!({ "action": cached.name, "reason": err.to_string() })),
        )),
    }
}

pub(super) fn map_action_error_response(id: Value, err: ActionError) -> JsonRpcResponse {
    let code = match &err {
        ActionError::UnknownAction { .. } => ERR_METHOD_NOT_FOUND,
        ActionError::InvalidParams { .. } => ERR_INVALID_PARAMS,
        ActionError::TargetNotFound { .. } => ERR_TARGET_NOT_FOUND,
        ActionError::RevisionConflict { .. } => ERR_REVISION_CONFLICT,
        ActionError::LeaseConflict { .. } => ERR_LEASE_CONFLICT,
        ActionError::PermissionDenied { .. } => ERR_PERMISSION_DENIED,
        ActionError::ApprovalNotFound { .. }
        | ActionError::ApprovalNotPending { .. }
        | ActionError::ApprovalStale { .. } => ERR_APPROVAL_ERROR,
        ActionError::ExecutionFailed { .. } | ActionError::InvalidSemanticTree { .. } => {
            ERR_INTERNAL_ERROR
        }
    };
    let data = serde_json::to_value(&err).ok();
    JsonRpcResponse::err(id, code, err.to_string(), data)
}
