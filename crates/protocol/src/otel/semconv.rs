//! OpenTelemetry semantic conventions and low-cardinality redaction helpers for Ironside.

use ironside_core::agent::{
    ActionError, ActionRisk, Actor, ActorKind, ApprovalStatus, CapabilityEffect, TraceContextError,
};
use ironside_kernel::{ParamsMetadata, TraceDiagnostic, action_error_code};
use opentelemetry::KeyValue;

pub const INSTRUMENTATION_SCOPE_NAME: &str = "ironside-protocol";
pub const INSTRUMENTATION_SCOPE_VERSION: &str = env!("CARGO_PKG_VERSION");

// Span names
pub const SPAN_KERNEL_ACTION: &str = "ironside.kernel.action";
pub const SPAN_KERNEL_APPROVAL_DECIDE: &str = "ironside.kernel.approval.decide";
pub const SPAN_MCP_TOOLS_CALL: &str = "ironside.protocol.mcp.tools.call";
pub const SPAN_MCP_RESOURCES_READ: &str = "ironside.protocol.mcp.resources.read";
pub const SPAN_MCP_RESOURCES_SUBSCRIBE: &str = "ironside.protocol.mcp.resources.subscribe";
pub const SPAN_CLI_COMMAND: &str = "ironside.protocol.cli.command";

// Span event names
pub const EVENT_STAGE_VALIDATE: &str = "ironside.stage.validate";
pub const EVENT_STAGE_CAPABILITY: &str = "ironside.stage.capability";
pub const EVENT_STAGE_CONCURRENCY: &str = "ironside.stage.concurrency";
pub const EVENT_STAGE_EDIT_LEASE: &str = "ironside.stage.edit_lease";
pub const EVENT_STAGE_APPROVAL_GATE: &str = "ironside.stage.approval_gate";
pub const EVENT_STAGE_COMMIT: &str = "ironside.stage.commit";
pub const EVENT_TRACE_INVALID_CONTEXT: &str = "ironside.trace.invalid_context";
pub const EVENT_HTTP_SSE_CONNECTED: &str = "ironside.http.sse.connected";
pub const EVENT_HTTP_SSE_DISCONNECTED: &str = "ironside.http.sse.disconnected";

// Core low-cardinality metric names (4 + 1)
pub const METRIC_KERNEL_ACTIONS_TOTAL: &str = "ironside.kernel.actions.total";
pub const METRIC_KERNEL_APPROVALS_TOTAL: &str = "ironside.kernel.approvals.total";
pub const METRIC_KERNEL_CONFLICTS_TOTAL: &str = "ironside.kernel.conflicts.total";
pub const METRIC_KERNEL_ACTION_DURATION: &str = "ironside.kernel.action.duration";
pub const METRIC_TRACE_INVALID_CONTEXT_TOTAL: &str = "ironside.trace.invalid_context.total";

// Resource attribute keys
pub const ATTR_SERVICE_NAME: &str = "service.name";
pub const ATTR_SERVICE_VERSION: &str = "service.version";
pub const ATTR_APP_ID: &str = "ironside.app.id";
pub const ATTR_APP_VERSION: &str = "ironside.app.version";

// Kernel & governance attribute keys
pub const ATTR_ACTION_NAME: &str = "ironside.action.name";
pub const ATTR_ACTION_RISK: &str = "ironside.action.risk";
pub const ATTR_ACTION_OUTCOME: &str = "ironside.action.outcome";
pub const ATTR_ACTION_PARAMS_KIND: &str = "ironside.action.params.kind";
pub const ATTR_ACTION_PARAMS_KEY_COUNT: &str = "ironside.action.params.key_count";
pub const ATTR_ACTION_PARAMS_BYTE_LEN: &str = "ironside.action.params.byte_len";
pub const ATTR_ACTOR_KIND: &str = "ironside.actor.kind";
pub const ATTR_ACTOR_ID: &str = "ironside.actor.id";
pub const ATTR_ACTOR_SESSION_ID: &str = "ironside.actor.session_id";
pub const ATTR_TARGET_SEMANTIC_KEY: &str = "ironside.target.semantic_key";
pub const ATTR_REVISION_EXPECTED: &str = "ironside.revision.expected";
pub const ATTR_REVISION_BEFORE: &str = "ironside.revision.before";
pub const ATTR_REVISION_AFTER: &str = "ironside.revision.after";
pub const ATTR_CAPABILITY_EFFECT: &str = "ironside.capability.effect";
pub const ATTR_LEASE_CONFLICT: &str = "ironside.lease.conflict";
pub const ATTR_APPROVAL_ID: &str = "ironside.approval.id";
pub const ATTR_APPROVAL_DECISION: &str = "ironside.approval.decision";
pub const ATTR_APPROVAL_STATUS: &str = "ironside.approval.status";
pub const ATTR_APPROVAL_EVENT: &str = "ironside.approval.event";
pub const ATTR_CONFLICT_KIND: &str = "ironside.conflict.kind";
pub const ATTR_PATCH_OP_COUNT: &str = "ironside.patch.op_count";
pub const ATTR_STAGE_STATUS: &str = "ironside.stage.status";
pub const ATTR_ERROR_TYPE: &str = "error.type";

// W3C Trace diagnostic attribute keys
pub const ATTR_TRACE_FIELD: &str = "ironside.trace.field";
pub const ATTR_TRACE_ERROR: &str = "ironside.trace.error";

// Protocol adapter attribute keys (MCP, CLI, HTTP)
pub const ATTR_PROTOCOL: &str = "ironside.protocol";
pub const ATTR_RPC_SYSTEM: &str = "rpc.system";
pub const ATTR_RPC_METHOD: &str = "rpc.method";
pub const ATTR_RPC_JSONRPC_ERROR_CODE: &str = "rpc.jsonrpc.error_code";
pub const ATTR_MCP_PROTOCOL_VERSION: &str = "ironside.mcp.protocol_version";
pub const ATTR_MCP_RESOURCE_TEMPLATE: &str = "ironside.mcp.resource_template";
pub const ATTR_SCHEMA_VALIDATION: &str = "ironside.schema.validation";
pub const ATTR_CLI_COMMAND: &str = "ironside.cli.command";
pub const ATTR_CLI_JSON_MODE: &str = "ironside.cli.json_mode";
pub const ATTR_CLI_EXIT_CODE: &str = "ironside.cli.exit_code";
pub const ATTR_HTTP_REQUEST_METHOD: &str = "http.request.method";
pub const ATTR_HTTP_ROUTE: &str = "http.route";
pub const ATTR_HTTP_RESPONSE_STATUS_CODE: &str = "http.response.status_code";
pub const ATTR_PROBLEM_TYPE: &str = "ironside.problem.type";

pub const fn actor_kind_str(kind: ActorKind) -> &'static str {
    match kind {
        ActorKind::Human => "human",
        ActorKind::Agent => "agent",
        ActorKind::System => "system",
        ActorKind::Plugin => "plugin",
    }
}

pub const fn action_risk_str(risk: ActionRisk) -> &'static str {
    match risk {
        ActionRisk::Read => "read",
        ActionRisk::Write => "write",
        ActionRisk::Destructive => "destructive",
        ActionRisk::External => "external",
    }
}

pub const fn capability_effect_str(effect: CapabilityEffect) -> &'static str {
    match effect {
        CapabilityEffect::Allow => "allow",
        CapabilityEffect::RequireApproval => "require_approval",
        CapabilityEffect::Deny => "deny",
    }
}

pub const fn approval_status_str(status: ApprovalStatus) -> &'static str {
    match status {
        ApprovalStatus::Pending => "pending",
        ApprovalStatus::Approved => "approved",
        ApprovalStatus::Rejected => "rejected",
        ApprovalStatus::Cancelled => "cancelled",
        ApprovalStatus::Expired => "expired",
    }
}

pub const fn action_error_type(err: &ActionError) -> &'static str {
    action_error_code(err)
}

pub const fn trace_error_type(err: TraceContextError) -> &'static str {
    err.code()
}

/// Appends safe span attributes identifying an `Actor` (used on spans only, never on metrics).
pub fn push_actor_span_attrs(attrs: &mut Vec<KeyValue>, actor: &Actor) {
    attrs.push(KeyValue::new(ATTR_ACTOR_KIND, actor_kind_str(actor.kind)));
    attrs.push(KeyValue::new(ATTR_ACTOR_ID, actor.id.clone()));
    if let Some(session) = &actor.session_id {
        attrs.push(KeyValue::new(ATTR_ACTOR_SESSION_ID, session.clone()));
    }
}

/// Builds redacted shape-only attributes for `ActionRequest.params`; never includes raw values.
pub fn push_params_metadata_attrs(attrs: &mut Vec<KeyValue>, params: ParamsMetadata) {
    attrs.push(KeyValue::new(ATTR_ACTION_PARAMS_KIND, params.kind));
    if let Some(count) = params.key_count {
        attrs.push(KeyValue::new(ATTR_ACTION_PARAMS_KEY_COUNT, count as i64));
    }
    attrs.push(KeyValue::new(
        ATTR_ACTION_PARAMS_BYTE_LEN,
        params.byte_len as i64,
    ));
}

/// Builds low-cardinality diagnostic event attributes with zero raw untrusted header echoes.
pub fn invalid_trace_event_attrs(diagnostic: &TraceDiagnostic) -> Vec<KeyValue> {
    vec![
        KeyValue::new(ATTR_TRACE_FIELD, diagnostic.field.as_str()),
        KeyValue::new(ATTR_TRACE_ERROR, diagnostic.error.code()),
    ]
}

/// Builds low-cardinality metric labels for `ironside.trace.invalid_context.total`.
pub fn invalid_trace_metric_attrs(
    protocol: &'static str,
    diagnostic: &TraceDiagnostic,
) -> [KeyValue; 3] {
    [
        KeyValue::new(ATTR_PROTOCOL, protocol),
        KeyValue::new(ATTR_TRACE_FIELD, diagnostic.field.as_str()),
        KeyValue::new(ATTR_TRACE_ERROR, diagnostic.error.code()),
    ]
}
