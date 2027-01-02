//! `OtelProtocolTelemetry` implementing `ProtocolTelemetry` for MCP and Headless CLI adapters.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use ironside_kernel::TraceDiagnostic;
use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Meter};
use opentelemetry::trace::{Span, SpanKind, Status, Tracer};
use opentelemetry_sdk::trace::{SdkTracer, Span as SdkSpan};

use crate::telemetry::{
    CliCommandFinish, CliCommandStart, McpResourceReadFinish, McpResourceReadStart,
    McpSubscriptionFinish, McpSubscriptionStart, McpToolCallFinish, McpToolCallStart, ProtocolKind,
    ProtocolSpanToken, ProtocolTelemetry,
};

use super::context::{parent_context_from_w3c, trace_context_from_span_context};
use super::semconv::{
    ATTR_ACTION_NAME, ATTR_ACTION_OUTCOME, ATTR_APPROVAL_ID, ATTR_CLI_COMMAND, ATTR_CLI_EXIT_CODE,
    ATTR_CLI_JSON_MODE, ATTR_ERROR_TYPE, ATTR_MCP_PROTOCOL_VERSION, ATTR_MCP_RESOURCE_TEMPLATE,
    ATTR_PROTOCOL, ATTR_RPC_JSONRPC_ERROR_CODE, ATTR_RPC_METHOD, ATTR_RPC_SYSTEM,
    ATTR_SCHEMA_VALIDATION, EVENT_TRACE_INVALID_CONTEXT, METRIC_TRACE_INVALID_CONTEXT_TOTAL,
    SPAN_CLI_COMMAND, SPAN_MCP_RESOURCES_READ, SPAN_MCP_RESOURCES_SUBSCRIBE, SPAN_MCP_TOOLS_CALL,
    invalid_trace_event_attrs, invalid_trace_metric_attrs, push_actor_span_attrs,
};

/// OpenTelemetry implementation of [`ProtocolTelemetry`] emitting `SpanKind::Server` spans for
/// MCP (`tools/call`, `resources/read`, `resources/subscribe`) and Headless CLI commands.
pub struct OtelProtocolTelemetry {
    tracer: SdkTracer,
    invalid_context_total: Counter<u64>,
    active_spans: Mutex<HashMap<u64, SdkSpan>>,
    next_span_id: AtomicU64,
}

impl OtelProtocolTelemetry {
    pub fn new(tracer: SdkTracer, meter: &Meter) -> Self {
        let invalid_context_total = meter
            .u64_counter(METRIC_TRACE_INVALID_CONTEXT_TOTAL)
            .with_unit("{event}")
            .with_description("Total invalid or degraded W3C Trace Context headers observed")
            .build();

        Self {
            tracer,
            invalid_context_total,
            active_spans: Mutex::new(HashMap::new()),
            next_span_id: AtomicU64::new(1),
        }
    }

    fn store_span(
        &self,
        span: SdkSpan,
        inherited_tracestate: Option<&str>,
        allow_propagate: bool,
    ) -> ProtocolSpanToken {
        let propagated_trace = if allow_propagate {
            trace_context_from_span_context(span.span_context(), inherited_tracestate)
        } else {
            None
        };
        let token_id = self.next_span_id.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut guard) = self.active_spans.lock() {
            guard.insert(token_id, span);
        }
        ProtocolSpanToken {
            propagated_trace,
            span_id: token_id,
        }
    }

    fn take_span(&self, token_id: u64) -> Option<SdkSpan> {
        self.active_spans
            .lock()
            .ok()
            .and_then(|mut guard| guard.remove(&token_id))
    }
}

fn attach_diagnostics(span: &mut SdkSpan, diagnostics: &[TraceDiagnostic]) {
    for diag in diagnostics {
        span.add_event(EVENT_TRACE_INVALID_CONTEXT, invalid_trace_event_attrs(diag));
    }
}

fn finish_server_span(
    mut span: SdkSpan,
    jsonrpc_error_code: Option<i64>,
    error_type: Option<&'static str>,
    is_internal_error: bool,
    is_pending: bool,
) {
    if let Some(code) = jsonrpc_error_code {
        span.set_attribute(KeyValue::new(ATTR_RPC_JSONRPC_ERROR_CODE, code));
    }
    if let Some(err) = error_type {
        span.set_attribute(KeyValue::new(ATTR_ERROR_TYPE, err));
    }
    if is_internal_error {
        span.set_status(Status::error(error_type.unwrap_or("internal_error")));
    } else if jsonrpc_error_code.is_some() || is_pending {
        span.set_status(Status::Unset);
    } else {
        span.set_status(Status::Ok);
    }
    span.end();
}

impl ProtocolTelemetry for OtelProtocolTelemetry {
    fn on_invalid_trace(&self, protocol: ProtocolKind, diagnostic: &TraceDiagnostic) {
        let attrs = invalid_trace_metric_attrs(protocol.as_str(), diagnostic);
        self.invalid_context_total.add(1, &attrs);
    }

    fn start_mcp_tool_call(&self, ctx: &McpToolCallStart<'_>) -> Option<ProtocolSpanToken> {
        let parent_cx = parent_context_from_w3c(ctx.parsed_parent, ctx.parent_trace);
        let mut attrs = Vec::with_capacity(9);
        attrs.push(KeyValue::new(ATTR_PROTOCOL, ProtocolKind::Mcp.as_str()));
        attrs.push(KeyValue::new(ATTR_RPC_SYSTEM, "jsonrpc"));
        attrs.push(KeyValue::new(ATTR_RPC_METHOD, "tools/call"));
        attrs.push(KeyValue::new(
            ATTR_MCP_PROTOCOL_VERSION,
            ctx.protocol_version,
        ));
        if let Some(action) = ctx.action {
            attrs.push(KeyValue::new(ATTR_ACTION_NAME, action.to_string()));
        }
        push_actor_span_attrs(&mut attrs, ctx.actor);

        let mut span = self
            .tracer
            .span_builder(SPAN_MCP_TOOLS_CALL)
            .with_kind(SpanKind::Server)
            .with_attributes(attrs)
            .start_with_context(&self.tracer, &parent_cx);
        attach_diagnostics(&mut span, ctx.diagnostics);

        Some(self.store_span(
            span,
            ctx.parent_trace.and_then(|t| t.tracestate.as_deref()),
            !ctx.had_invalid_traceparent,
        ))
    }

    fn finish_mcp_tool_call(&self, token: ProtocolSpanToken, ctx: &McpToolCallFinish) {
        let Some(mut span) = self.take_span(token.span_id) else {
            return;
        };
        span.set_attribute(KeyValue::new(ATTR_SCHEMA_VALIDATION, ctx.schema_validation));
        if let Some(outcome) = ctx.action_outcome {
            span.set_attribute(KeyValue::new(ATTR_ACTION_OUTCOME, outcome));
        }
        finish_server_span(
            span,
            ctx.jsonrpc_error_code,
            ctx.error_type,
            ctx.is_internal_error,
            ctx.action_outcome == Some("pending_approval"),
        );
    }

    fn start_mcp_resource_read(&self, ctx: &McpResourceReadStart<'_>) -> Option<ProtocolSpanToken> {
        let parent_cx = parent_context_from_w3c(ctx.parsed_parent, ctx.parent_trace);
        let mut attrs = Vec::with_capacity(8);
        attrs.push(KeyValue::new(ATTR_PROTOCOL, ProtocolKind::Mcp.as_str()));
        attrs.push(KeyValue::new(ATTR_RPC_SYSTEM, "jsonrpc"));
        attrs.push(KeyValue::new(ATTR_RPC_METHOD, "resources/read"));
        attrs.push(KeyValue::new(
            ATTR_MCP_PROTOCOL_VERSION,
            ctx.protocol_version,
        ));
        attrs.push(KeyValue::new(
            ATTR_MCP_RESOURCE_TEMPLATE,
            ctx.resource_template,
        ));
        push_actor_span_attrs(&mut attrs, ctx.actor);

        let mut span = self
            .tracer
            .span_builder(SPAN_MCP_RESOURCES_READ)
            .with_kind(SpanKind::Server)
            .with_attributes(attrs)
            .start_with_context(&self.tracer, &parent_cx);
        attach_diagnostics(&mut span, ctx.diagnostics);

        Some(self.store_span(
            span,
            ctx.parent_trace.and_then(|t| t.tracestate.as_deref()),
            false,
        ))
    }

    fn finish_mcp_resource_read(&self, token: ProtocolSpanToken, ctx: &McpResourceReadFinish) {
        let Some(span) = self.take_span(token.span_id) else {
            return;
        };
        finish_server_span(
            span,
            ctx.jsonrpc_error_code,
            ctx.error_type,
            ctx.is_internal_error,
            false,
        );
    }

    fn start_mcp_subscription(&self, ctx: &McpSubscriptionStart<'_>) -> Option<ProtocolSpanToken> {
        let parent_cx = parent_context_from_w3c(ctx.parsed_parent, ctx.parent_trace);
        let mut attrs = Vec::with_capacity(8);
        attrs.push(KeyValue::new(ATTR_PROTOCOL, ProtocolKind::Mcp.as_str()));
        attrs.push(KeyValue::new(ATTR_RPC_SYSTEM, "jsonrpc"));
        attrs.push(KeyValue::new(ATTR_RPC_METHOD, ctx.method));
        attrs.push(KeyValue::new(
            ATTR_MCP_PROTOCOL_VERSION,
            ctx.protocol_version,
        ));
        attrs.push(KeyValue::new(
            ATTR_MCP_RESOURCE_TEMPLATE,
            ctx.resource_template,
        ));
        push_actor_span_attrs(&mut attrs, ctx.actor);

        let mut span = self
            .tracer
            .span_builder(SPAN_MCP_RESOURCES_SUBSCRIBE)
            .with_kind(SpanKind::Server)
            .with_attributes(attrs)
            .start_with_context(&self.tracer, &parent_cx);
        attach_diagnostics(&mut span, ctx.diagnostics);

        Some(self.store_span(
            span,
            ctx.parent_trace.and_then(|t| t.tracestate.as_deref()),
            false,
        ))
    }

    fn finish_mcp_subscription(&self, token: ProtocolSpanToken, ctx: &McpSubscriptionFinish) {
        let Some(span) = self.take_span(token.span_id) else {
            return;
        };
        finish_server_span(
            span,
            ctx.jsonrpc_error_code,
            ctx.error_type,
            ctx.is_internal_error,
            false,
        );
    }

    fn start_cli_command(&self, ctx: &CliCommandStart<'_>) -> Option<ProtocolSpanToken> {
        let parent_cx = parent_context_from_w3c(ctx.parsed_parent, ctx.parent_trace);
        let mut attrs = Vec::with_capacity(9);
        attrs.push(KeyValue::new(ATTR_PROTOCOL, ProtocolKind::Cli.as_str()));
        attrs.push(KeyValue::new(ATTR_CLI_COMMAND, ctx.command));
        attrs.push(KeyValue::new(ATTR_CLI_JSON_MODE, ctx.json_mode));
        push_actor_span_attrs(&mut attrs, ctx.actor);
        if let Some(action) = ctx.action {
            attrs.push(KeyValue::new(ATTR_ACTION_NAME, action.to_string()));
        }
        if let Some(approval_id) = ctx.approval_id {
            attrs.push(KeyValue::new(ATTR_APPROVAL_ID, approval_id.0 as i64));
        }

        let mut span = self
            .tracer
            .span_builder(SPAN_CLI_COMMAND)
            .with_kind(SpanKind::Server)
            .with_attributes(attrs)
            .start_with_context(&self.tracer, &parent_cx);
        attach_diagnostics(&mut span, ctx.diagnostics);

        Some(self.store_span(
            span,
            ctx.parent_trace.and_then(|t| t.tracestate.as_deref()),
            !ctx.had_invalid_traceparent,
        ))
    }

    fn finish_cli_command(&self, token: ProtocolSpanToken, ctx: &CliCommandFinish) {
        let Some(mut span) = self.take_span(token.span_id) else {
            return;
        };
        span.set_attribute(KeyValue::new(ATTR_CLI_EXIT_CODE, i64::from(ctx.exit_code)));
        if let Some(outcome) = ctx.action_outcome {
            span.set_attribute(KeyValue::new(ATTR_ACTION_OUTCOME, outcome));
        }
        if let Some(approval_id) = ctx.approval_id {
            span.set_attribute(KeyValue::new(ATTR_APPROVAL_ID, approval_id.0 as i64));
        }
        if let Some(err) = ctx.error_type {
            span.set_attribute(KeyValue::new(ATTR_ERROR_TYPE, err));
        }
        if ctx.is_internal_error {
            span.set_status(Status::error(ctx.error_type.unwrap_or("internal_error")));
        } else if ctx.exit_code == 0 {
            span.set_status(Status::Ok);
        } else {
            span.set_status(Status::Unset);
        }
        span.end();
    }
}
