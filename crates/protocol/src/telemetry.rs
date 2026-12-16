//! Zero-dependency protocol-layer observability hooks shared by MCP, Headless CLI, and HTTP adapters.

use ironside_core::agent::{Actor, ApprovalId, ParsedTraceParent, TraceContext, TraceField};
use ironside_kernel::TraceDiagnostic;

/// Identifies which protocol adapter boundary emitted an observability signal.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProtocolKind {
    Mcp,
    Cli,
    Http,
}

impl ProtocolKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Mcp => "mcp",
            Self::Cli => "cli",
            Self::Http => "http",
        }
    }
}

/// Opaque span handle returned by [`ProtocolTelemetry`] with an optional child W3C `TraceContext`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProtocolSpanToken {
    /// Child W3C `TraceContext` (`00-<trace_id>-<adapter_span_id>-<flags>` + tracestate) injected
    /// into `ActionRequest.trace` so spans continue across `KernelHandle` threads.
    pub propagated_trace: Option<TraceContext>,
    pub span_id: u64,
}

/// Result of normalizing an incoming W3C `TraceContext` at a protocol adapter entry boundary.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IncomingTraceResolution {
    pub normalized: Option<TraceContext>,
    pub parsed_parent: Option<ParsedTraceParent>,
    pub diagnostics: Vec<TraceDiagnostic>,
    pub had_invalid_traceparent: bool,
}

impl IncomingTraceResolution {
    pub fn empty() -> Self {
        Self {
            normalized: None,
            parsed_parent: None,
            diagnostics: Vec::new(),
            had_invalid_traceparent: false,
        }
    }

    /// Resolves the `TraceContext` to attach to an outbound `ActionRequest`.
    ///
    /// If the incoming `traceparent` was explicitly invalid, returns `None` so invalid contexts
    /// degrade cleanly without polluting `ActionLogEntry.trace`.
    pub fn outbound_trace(&self, token: Option<&ProtocolSpanToken>) -> Option<TraceContext> {
        if self.had_invalid_traceparent {
            return None;
        }
        token
            .and_then(|tok| tok.propagated_trace.clone())
            .or_else(|| self.normalized.clone())
    }
}

/// Validates and normalizes an incoming W3C `TraceContext` at a protocol boundary, notifying
/// `telemetry` of any low-cardinality diagnostics without ever rejecting the business request.
pub fn normalize_incoming_trace(
    protocol: ProtocolKind,
    raw: Option<TraceContext>,
    telemetry: &dyn ProtocolTelemetry,
) -> IncomingTraceResolution {
    let Some(raw_ctx) = raw else {
        return IncomingTraceResolution::empty();
    };
    let out = raw_ctx.normalize();
    let diagnostics: Vec<TraceDiagnostic> = out
        .diagnostics
        .iter()
        .copied()
        .map(TraceDiagnostic::from_error)
        .collect();
    let had_invalid_traceparent = diagnostics
        .iter()
        .any(|diag| diag.field == TraceField::TraceParent);
    for diag in &diagnostics {
        telemetry.on_invalid_trace(protocol, diag);
    }
    IncomingTraceResolution {
        normalized: out.normalized,
        parsed_parent: out.parsed_parent,
        diagnostics,
        had_invalid_traceparent,
    }
}

/// Start context for an MCP `tools/call` server span; omits raw tool arguments by design.
#[derive(Debug, Clone)]
pub struct McpToolCallStart<'a> {
    pub protocol_version: &'static str,
    pub action: Option<&'a str>,
    pub actor: &'a Actor,
    pub parent_trace: Option<&'a TraceContext>,
    pub parsed_parent: Option<ParsedTraceParent>,
    pub diagnostics: &'a [TraceDiagnostic],
    pub had_invalid_traceparent: bool,
}

/// Completion context for an MCP `tools/call` server span; carries only low-cardinality metadata.
#[derive(Debug, Clone, Copy)]
pub struct McpToolCallFinish {
    pub schema_validation: &'static str,
    pub action_outcome: Option<&'static str>,
    pub jsonrpc_error_code: Option<i64>,
    pub error_type: Option<&'static str>,
    pub is_internal_error: bool,
}

/// Start context for an MCP `resources/read` server span.
#[derive(Debug, Clone)]
pub struct McpResourceReadStart<'a> {
    pub protocol_version: &'static str,
    pub resource_template: &'static str,
    pub actor: &'a Actor,
    pub parent_trace: Option<&'a TraceContext>,
    pub parsed_parent: Option<ParsedTraceParent>,
    pub diagnostics: &'a [TraceDiagnostic],
    pub had_invalid_traceparent: bool,
}

/// Completion context for an MCP `resources/read` server span.
#[derive(Debug, Clone, Copy)]
pub struct McpResourceReadFinish {
    pub jsonrpc_error_code: Option<i64>,
    pub error_type: Option<&'static str>,
    pub is_internal_error: bool,
}

/// Start context for an MCP `resources/subscribe` or `resources/unsubscribe` server span.
#[derive(Debug, Clone)]
pub struct McpSubscriptionStart<'a> {
    pub protocol_version: &'static str,
    pub method: &'static str,
    pub resource_template: &'static str,
    pub actor: &'a Actor,
    pub parent_trace: Option<&'a TraceContext>,
    pub parsed_parent: Option<ParsedTraceParent>,
    pub diagnostics: &'a [TraceDiagnostic],
    pub had_invalid_traceparent: bool,
}

/// Completion context for an MCP subscription server span.
#[derive(Debug, Clone, Copy)]
pub struct McpSubscriptionFinish {
    pub jsonrpc_error_code: Option<i64>,
    pub error_type: Option<&'static str>,
    pub is_internal_error: bool,
}

/// Start context for a headless CLI command server span; omits raw `--params` JSON by design.
#[derive(Debug, Clone)]
pub struct CliCommandStart<'a> {
    pub command: &'static str,
    pub json_mode: bool,
    pub actor: &'a Actor,
    pub action: Option<&'a str>,
    pub approval_id: Option<ApprovalId>,
    pub parent_trace: Option<&'a TraceContext>,
    pub parsed_parent: Option<ParsedTraceParent>,
    pub diagnostics: &'a [TraceDiagnostic],
    pub had_invalid_traceparent: bool,
}

/// Completion context for a headless CLI command server span.
#[derive(Debug, Clone, Copy)]
pub struct CliCommandFinish {
    pub exit_code: u8,
    pub action_outcome: Option<&'static str>,
    pub approval_id: Option<ApprovalId>,
    pub error_type: Option<&'static str>,
    pub is_internal_error: bool,
}

/// Zero-dependency protocol adapter telemetry hook implemented by [`NoopProtocolTelemetry`] and
/// (when `feature = "otel"` is enabled) `otel::OtelProtocolTelemetry`.
pub trait ProtocolTelemetry: Send + Sync {
    fn on_invalid_trace(&self, _protocol: ProtocolKind, _diagnostic: &TraceDiagnostic) {}

    fn start_mcp_tool_call(&self, _ctx: &McpToolCallStart<'_>) -> Option<ProtocolSpanToken> {
        None
    }

    fn finish_mcp_tool_call(&self, _token: ProtocolSpanToken, _ctx: &McpToolCallFinish) {}

    fn start_mcp_resource_read(
        &self,
        _ctx: &McpResourceReadStart<'_>,
    ) -> Option<ProtocolSpanToken> {
        None
    }

    fn finish_mcp_resource_read(&self, _token: ProtocolSpanToken, _ctx: &McpResourceReadFinish) {}

    fn start_mcp_subscription(&self, _ctx: &McpSubscriptionStart<'_>) -> Option<ProtocolSpanToken> {
        None
    }

    fn finish_mcp_subscription(&self, _token: ProtocolSpanToken, _ctx: &McpSubscriptionFinish) {}

    fn start_cli_command(&self, _ctx: &CliCommandStart<'_>) -> Option<ProtocolSpanToken> {
        None
    }

    fn finish_cli_command(&self, _token: ProtocolSpanToken, _ctx: &CliCommandFinish) {}
}

/// Default no-op protocol telemetry implementation with zero allocations or runtime overhead.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopProtocolTelemetry;

impl ProtocolTelemetry for NoopProtocolTelemetry {}
