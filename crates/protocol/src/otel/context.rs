//! Bidirectional W3C Trace Context Level 1 <-> OpenTelemetry `Context` / `SpanContext` bridge.

use ironside_core::agent::{ParsedTraceParent, ParsedTraceState, TraceContext};
use opentelemetry::Context;
use opentelemetry::trace::{SpanContext, SpanId, TraceContextExt, TraceFlags, TraceId, TraceState};

/// Builds a remote OpenTelemetry [`SpanContext`] from a validated [`ParsedTraceParent`] and
/// optional W3C `tracestate` header value.
pub fn span_context_from_w3c(parsed: ParsedTraceParent, tracestate: Option<&str>) -> SpanContext {
    let trace_id = TraceId::from_bytes(parsed.trace_id);
    let span_id = SpanId::from_bytes(parsed.parent_id);
    let trace_flags = TraceFlags::new(parsed.trace_flags);
    let otel_state = tracestate
        .and_then(|raw| ParsedTraceState::parse_sanitized(raw).0)
        .and_then(|state| {
            let pairs = state
                .entries()
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()));
            TraceState::from_key_value(pairs).ok()
        })
        .unwrap_or(TraceState::NONE);

    SpanContext::new(trace_id, span_id, trace_flags, true, otel_state)
}

/// Builds an isolated parent OpenTelemetry [`Context`] from a validated W3C parent header.
///
/// Always starts from [`Context::new`] rather than thread-local `Context::current()` so explicit
/// W3C propagation works deterministically across `KernelHandle` threads and parallel tests.
pub fn parent_context_from_w3c(
    parsed: Option<ParsedTraceParent>,
    raw_trace: Option<&TraceContext>,
) -> Context {
    let Some(parent) = parsed else {
        return Context::new();
    };
    let tracestate = raw_trace.and_then(|ctx| ctx.tracestate.as_deref());
    let span_ctx = span_context_from_w3c(parent, tracestate);
    Context::new().with_remote_span_context(span_ctx)
}

/// Formats an active OpenTelemetry [`SpanContext`] back into a canonical 55-byte lowercase W3C
/// [`TraceContext`], preserving any sanitized `tracestate`.
pub fn trace_context_from_span_context(
    span_ctx: &SpanContext,
    inherited_tracestate: Option<&str>,
) -> Option<TraceContext> {
    if !span_ctx.is_valid() {
        return None;
    }
    let parsed = ParsedTraceParent {
        version: 0x00,
        trace_id: span_ctx.trace_id().to_bytes(),
        parent_id: span_ctx.span_id().to_bytes(),
        trace_flags: span_ctx.trace_flags().to_u8(),
    };
    let traceparent = parsed.to_canonical_header();

    let tracestate = inherited_tracestate
        .and_then(|raw| ParsedTraceState::parse_sanitized(raw).0)
        .map(|state| state.to_header_value())
        .or_else(|| {
            let header = span_ctx.trace_state().header();
            (!header.is_empty()).then_some(header)
        });

    Some(TraceContext {
        traceparent: Some(traceparent),
        tracestate,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const VALID_TP: &str = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";

    #[test]
    fn round_trips_w3c_traceparent_and_tracestate_through_span_context() {
        let parsed = ParsedTraceParent::parse(VALID_TP).expect("valid traceparent");
        let raw = TraceContext::from_traceparent(VALID_TP).with_tracestate("rojo=1,ironside=v1");

        let parent_cx = parent_context_from_w3c(Some(parsed), Some(&raw));
        let remote = parent_cx.span();
        let sc = remote.span_context();
        assert!(sc.is_valid());
        assert!(sc.is_remote());
        assert_eq!(sc.trace_id().to_string(), parsed.trace_id_hex());
        assert_eq!(sc.span_id().to_string(), parsed.parent_id_hex());
        assert_eq!(sc.trace_flags().to_u8(), 0x01);
        assert_eq!(sc.trace_state().get("rojo"), Some("1"));
        assert_eq!(sc.trace_state().get("ironside"), Some("v1"));

        let back = trace_context_from_span_context(sc, raw.tracestate.as_deref())
            .expect("canonical trace context");
        assert_eq!(back.traceparent.as_deref(), Some(VALID_TP));
        assert_eq!(back.tracestate.as_deref(), Some("rojo=1,ironside=v1"));
    }

    #[test]
    fn missing_parent_yields_empty_root_context() {
        let cx = parent_context_from_w3c(None, None);
        assert!(!cx.has_active_span());
        assert!(!cx.span().span_context().is_valid());
    }
}
