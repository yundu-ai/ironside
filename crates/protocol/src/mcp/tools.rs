use std::collections::HashMap;
use std::sync::{Arc, RwLock};

use ironside_core::agent::{
    ActionError, ActionRequest, Actor, DispatchOutcome, Revision, TraceContext,
};
use ironside_core::semantic::SemanticKey;
use ironside_kernel::{KernelHandle, action_error_code};
use serde_json::{Value, json};

use crate::jsonrpc::{
    ERR_APPROVAL_ERROR, ERR_INTERNAL_ERROR, ERR_INVALID_PARAMS, ERR_LEASE_CONFLICT,
    ERR_METHOD_NOT_FOUND, ERR_PERMISSION_DENIED, ERR_REVISION_CONFLICT, ERR_SCHEMA_VALIDATION,
    ERR_TARGET_NOT_FOUND, JsonRpcResponse,
};
use crate::schema::{SchemaValidationError, get_or_compile_action_validator, run_validator};
use crate::telemetry::{IncomingTraceResolution, McpToolCallFinish, ProtocolSpanToken};

pub(super) struct CachedAction {
    pub(super) name: String,
    raw_input_schema: Value,
    raw_output_schema: Option<Value>,
    pub(super) input_validator: Result<Arc<jsonschema::Validator>, SchemaValidationError>,
    pub(super) output_validator: Option<Result<Arc<jsonschema::Validator>, SchemaValidationError>>,
}

/// Thread-safe shared cache of compiled JSON Schema Draft 2020-12 validators for kernel actions.
///
/// Shared across stateless HTTP `/mcp` requests and persistent MCP sessions so action schemas are
/// compiled once instead of per request.
#[derive(Default)]
pub struct McpActionCache {
    entries: RwLock<HashMap<String, Arc<CachedAction>>>,
}

impl McpActionCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub(super) fn get_or_load(
        &self,
        kernel: &KernelHandle,
        name: &str,
    ) -> Option<Arc<CachedAction>> {
        if let Ok(guard) = self.entries.read()
            && let Some(hit) = guard.get(name)
        {
            return Some(Arc::clone(hit));
        }

        // Fetch descriptors outside the write lock to avoid blocking concurrent cache readers.
        let descriptors = kernel.actions(None).wait();
        let mut guard = self.entries.write().ok()?;
        if let Some(hit) = guard.get(name) {
            return Some(Arc::clone(hit));
        }

        let mut refreshed = HashMap::with_capacity(descriptors.len());
        for desc in descriptors {
            let reusable = guard.get(&desc.name).and_then(|existing| {
                if existing.raw_input_schema == desc.input_schema
                    && existing.raw_output_schema == desc.output_schema
                {
                    Some(Arc::clone(existing))
                } else {
                    None
                }
            });
            let entry = reusable.unwrap_or_else(|| {
                let input_validator = get_or_compile_action_validator(&desc.input_schema);
                let output_validator = desc
                    .output_schema
                    .as_ref()
                    .map(get_or_compile_action_validator);
                Arc::new(CachedAction {
                    name: desc.name.clone(),
                    raw_input_schema: desc.input_schema,
                    raw_output_schema: desc.output_schema,
                    input_validator,
                    output_validator,
                })
            });
            refreshed.insert(desc.name, entry);
        }
        *guard = refreshed;
        guard.get(name).cloned()
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn execute_tools_call(
    kernel: &KernelHandle,
    actor: &Actor,
    action_cache: &McpActionCache,
    id: Value,
    params: &Value,
    name: Option<&str>,
    incoming: &IncomingTraceResolution,
    token: Option<&ProtocolSpanToken>,
) -> (JsonRpcResponse, McpToolCallFinish) {
    let Some(name) = name else {
        return (
            JsonRpcResponse::err(
                id,
                ERR_INVALID_PARAMS,
                "tools/call requires string `name`",
                None,
            ),
            McpToolCallFinish {
                schema_validation: "skipped",
                action_outcome: None,
                jsonrpc_error_code: Some(ERR_INVALID_PARAMS),
                error_type: Some("invalid_params"),
                is_internal_error: false,
            },
        );
    };
    let arguments = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    let Some(cached) = action_cache.get_or_load(kernel, name) else {
        return (
            map_action_error_response(
                id,
                ActionError::UnknownAction {
                    action: name.to_string(),
                },
            ),
            McpToolCallFinish {
                schema_validation: "skipped",
                action_outcome: Some("rejected"),
                jsonrpc_error_code: Some(ERR_METHOD_NOT_FOUND),
                error_type: Some("unknown_action"),
                is_internal_error: false,
            },
        );
    };
    if let Some(failure) = validate_tool_arguments(id.clone(), &cached, &arguments) {
        return failure;
    }

    let outbound_trace = incoming.outbound_trace(token);
    let request =
        match build_tool_request(actor, name, arguments, params.get("_meta"), outbound_trace) {
            Ok(req) => req,
            Err(msg) => {
                return (
                    JsonRpcResponse::err(id, ERR_INVALID_PARAMS, msg, None),
                    McpToolCallFinish {
                        schema_validation: "ok",
                        action_outcome: None,
                        jsonrpc_error_code: Some(ERR_INVALID_PARAMS),
                        error_type: Some("invalid_params"),
                        is_internal_error: false,
                    },
                );
            }
        };

    match kernel.dispatch(request).wait() {
        Ok(outcome) => {
            if let DispatchOutcome::Applied(ref applied) = outcome
                && let Some(out_val) = &cached.output_validator
            {
                let res = match out_val {
                    Ok(validator) => run_validator(validator, &applied.output),
                    Err(err) => Err(err.clone()),
                };
                if let Err(err) = res {
                    return (
                        JsonRpcResponse::err(
                            id,
                            ERR_INTERNAL_ERROR,
                            format!(
                                "action `{}` output violated output_schema: {err}",
                                cached.name
                            ),
                            None,
                        ),
                        McpToolCallFinish {
                            schema_validation: "output_violation",
                            action_outcome: Some("applied"),
                            jsonrpc_error_code: Some(ERR_INTERNAL_ERROR),
                            error_type: Some("output_schema_violation"),
                            is_internal_error: true,
                        },
                    );
                }
            }
            let is_pending = matches!(outcome, DispatchOutcome::PendingApproval(_));
            let structured =
                serde_json::to_value(&outcome).expect("DispatchOutcome serializes to JSON Value");
            let text = serde_json::to_string(&structured).unwrap_or_default();
            let resp = JsonRpcResponse::ok(
                id,
                json!({
                    "content": [{ "type": "text", "text": text }],
                    "structuredContent": structured,
                    "isError": false,
                    "_meta": { "pendingApproval": is_pending }
                }),
            );
            let finish = McpToolCallFinish {
                schema_validation: "ok",
                action_outcome: Some(if is_pending {
                    "pending_approval"
                } else {
                    "applied"
                }),
                jsonrpc_error_code: None,
                error_type: None,
                is_internal_error: false,
            };
            (resp, finish)
        }
        Err(err) => {
            let err_type = action_error_code(&err);
            let resp = map_action_error_response(id, err);
            let code = resp.error.as_ref().map(|e| e.code);
            let finish = McpToolCallFinish {
                schema_validation: "ok",
                action_outcome: Some("rejected"),
                jsonrpc_error_code: code,
                error_type: Some(err_type),
                is_internal_error: code == Some(ERR_INTERNAL_ERROR),
            };
            (resp, finish)
        }
    }
}

pub(super) fn extract_meta_trace(meta: Option<&Value>) -> Option<TraceContext> {
    let obj = meta?.as_object()?;
    let has_tp = obj.contains_key("traceparent");
    let has_ts = obj.contains_key("tracestate");
    if !has_tp && !has_ts {
        return None;
    }
    let traceparent = obj
        .get("traceparent")
        .map(|v| v.as_str().unwrap_or("").to_string());
    let tracestate = obj
        .get("tracestate")
        .map(|v| v.as_str().unwrap_or("").to_string());
    Some(TraceContext {
        traceparent,
        tracestate,
    })
}

fn build_tool_request(
    actor: &Actor,
    name: &str,
    arguments: Value,
    meta: Option<&Value>,
    trace: Option<TraceContext>,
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
    }
    if let Some(trace_ctx) = trace {
        request = request.with_trace(trace_ctx);
    }
    Ok(request)
}

fn validate_tool_arguments(
    id: Value,
    cached: &CachedAction,
    arguments: &Value,
) -> Option<(JsonRpcResponse, McpToolCallFinish)> {
    let validation = match &cached.input_validator {
        Ok(validator) => run_validator(validator, arguments),
        Err(err) => Err(err.clone()),
    };
    match validation {
        Ok(()) => None,
        Err(SchemaValidationError::InvalidSchema(msg)) => Some((
            JsonRpcResponse::err(
                id,
                ERR_INTERNAL_ERROR,
                format!("action `{}` has invalid input_schema: {msg}", cached.name),
                None,
            ),
            McpToolCallFinish {
                schema_validation: "invalid_schema",
                action_outcome: None,
                jsonrpc_error_code: Some(ERR_INTERNAL_ERROR),
                error_type: Some("invalid_schema"),
                is_internal_error: true,
            },
        )),
        Err(err @ SchemaValidationError::ValidationFailed(_)) => Some((
            JsonRpcResponse::err(
                id,
                ERR_SCHEMA_VALIDATION,
                err.to_string(),
                Some(json!({ "action": cached.name, "reason": err.to_string() })),
            ),
            McpToolCallFinish {
                schema_validation: "failed",
                action_outcome: None,
                jsonrpc_error_code: Some(ERR_SCHEMA_VALIDATION),
                error_type: Some("schema_validation_failed"),
                is_internal_error: false,
            },
        )),
    }
}

pub(super) fn classify_jsonrpc_response_error(
    resp: &JsonRpcResponse,
) -> (Option<i64>, Option<&'static str>, bool) {
    let Some(err) = resp.error.as_ref() else {
        return (None, None, false);
    };
    let err_type = match err.code {
        ERR_INVALID_PARAMS => "invalid_params",
        ERR_METHOD_NOT_FOUND => "method_not_found",
        ERR_TARGET_NOT_FOUND => "target_not_found",
        ERR_REVISION_CONFLICT => "revision_conflict",
        ERR_LEASE_CONFLICT => "lease_conflict",
        ERR_PERMISSION_DENIED => "permission_denied",
        ERR_APPROVAL_ERROR => "approval_error",
        ERR_SCHEMA_VALIDATION => "schema_validation_failed",
        ERR_INTERNAL_ERROR => "internal_error",
        _ => "jsonrpc_error",
    };
    (
        Some(err.code),
        Some(err_type),
        err.code == ERR_INTERNAL_ERROR,
    )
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
        ActionError::ExecutionFailed { .. }
        | ActionError::InvalidSemanticTree { .. }
        | ActionError::StorageFailed { .. } => ERR_INTERNAL_ERROR,
    };
    let data = serde_json::to_value(&err).ok();
    JsonRpcResponse::err(id, code, err.to_string(), data)
}
