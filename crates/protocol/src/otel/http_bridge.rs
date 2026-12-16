//! Stage 2A HTTP/SSE gateway OpenTelemetry bridge contract (`HttpObservabilityBridge` & `OtelHttpBridge`).
//!
//! Designed for zero-conflict integration when Stage 2A (`feature = "http"`) lands via
//! `#[cfg(all(feature = "otel", feature = "http"))]`.

use std::collections::HashMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};

use ironside_core::agent::{Actor, TraceContext, TraceField};
use ironside_kernel::TraceDiagnostic;
use opentelemetry::KeyValue;
use opentelemetry::metrics::{Counter, Meter};
use opentelemetry::trace::{Span, SpanKind, Status, Tracer};
use opentelemetry_sdk::trace::{SdkTracer, Span as SdkSpan};

use crate::telemetry::ProtocolKind;

use super::context::{parent_context_from_w3c, trace_context_from_span_context};
use super::semconv::{
    ATTR_ERROR_TYPE, ATTR_HTTP_REQUEST_METHOD, ATTR_HTTP_RESPONSE_STATUS_CODE, ATTR_HTTP_ROUTE,
    ATTR_PROBLEM_TYPE, ATTR_PROTOCOL, EVENT_TRACE_INVALID_CONTEXT,
    METRIC_TRACE_INVALID_CONTEXT_TOTAL, invalid_trace_event_attrs, invalid_trace_metric_attrs,
    push_actor_span_attrs,
};

/// Incoming HTTP request metadata supplied by the Stage 2A HTTP gateway to start a `Server` span.
#[derive(Debug, Clone)]
pub struct HttpRequestSpanMeta<'a> {
    pub method: &'a str,
    /// Low-cardinality route template (for example, `"/v1/actions/{action}"` or `"/v1/events"`).
    pub route: &'a str,
    pub actor: Option<&'a Actor>,
    /// Raw W3C `traceparent` / `tracestate` headers; normalized via `TraceContext::normalize()`.
    pub incoming_trace: Option<TraceContext>,
}

/// Completed HTTP response metadata with strictly low-cardinality error/problem codes.
#[derive(Debug, Clone, Copy)]
pub struct HttpRequestOutcomeMeta<'a> {
    pub status_code: u16,
    pub problem_type: Option<&'a str>,
    pub error_type: Option<&'a str>,
}

/// Opaque HTTP span token carrying the optional child W3C `TraceContext` for `ActionRequest.trace`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HttpSpanToken {
    pub effective_trace: Option<TraceContext>,
    pub span_id: u64,
}

/// Reusable HTTP/SSE observability bridge trait for Stage 2A `HttpObservabilityHook` forwarding.
pub trait HttpObservabilityBridge: Send + Sync {
    fn on_request_start(&self, meta: &HttpRequestSpanMeta<'_>) -> HttpSpanToken;

    fn on_sse_event(&self, _token: &HttpSpanToken, _event_name: &'static str) {}

    fn on_request_finish(&self, token: HttpSpanToken, outcome: &HttpRequestOutcomeMeta<'_>);
}

/// OpenTelemetry implementation of [`HttpObservabilityBridge`] recording `{method} {http.route}`
/// `Server` spans, RFC 9457 `ironside.problem.type`, SSE lifecycle events, and child W3C traces.
pub struct OtelHttpBridge {
    tracer: SdkTracer,
    invalid_context_total: Counter<u64>,
    active_spans: Mutex<HashMap<u64, SdkSpan>>,
    next_span_id: AtomicU64,
}

impl OtelHttpBridge {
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
}

impl HttpObservabilityBridge for OtelHttpBridge {
    fn on_request_start(&self, meta: &HttpRequestSpanMeta<'_>) -> HttpSpanToken {
        let (normalized, parsed_parent, diagnostics, had_invalid_traceparent) =
            match meta.incoming_trace.as_ref() {
                Some(raw) => {
                    let out = raw.normalize();
                    let diags: Vec<TraceDiagnostic> = out
                        .diagnostics
                        .iter()
                        .copied()
                        .map(TraceDiagnostic::from_error)
                        .collect();
                    let invalid_tp = diags.iter().any(|d| d.field == TraceField::TraceParent);
                    for diag in &diags {
                        let metric_attrs =
                            invalid_trace_metric_attrs(ProtocolKind::Http.as_str(), diag);
                        self.invalid_context_total.add(1, &metric_attrs);
                    }
                    (out.normalized, out.parsed_parent, diags, invalid_tp)
                }
                None => (None, None, Vec::new(), false),
            };

        let parent_cx = parent_context_from_w3c(parsed_parent, normalized.as_ref());
        let span_name = format!("{} {}", meta.method, meta.route);
        let mut attrs = Vec::with_capacity(6);
        attrs.push(KeyValue::new(ATTR_PROTOCOL, ProtocolKind::Http.as_str()));
        attrs.push(KeyValue::new(
            ATTR_HTTP_REQUEST_METHOD,
            meta.method.to_string(),
        ));
        attrs.push(KeyValue::new(ATTR_HTTP_ROUTE, meta.route.to_string()));
        if let Some(actor) = meta.actor {
            push_actor_span_attrs(&mut attrs, actor);
        }

        let mut span = self
            .tracer
            .span_builder(span_name)
            .with_kind(SpanKind::Server)
            .with_attributes(attrs)
            .start_with_context(&self.tracer, &parent_cx);

        for diag in &diagnostics {
            span.add_event(EVENT_TRACE_INVALID_CONTEXT, invalid_trace_event_attrs(diag));
        }

        let effective_trace = if !had_invalid_traceparent {
            trace_context_from_span_context(
                span.span_context(),
                normalized.as_ref().and_then(|t| t.tracestate.as_deref()),
            )
        } else {
            None
        };

        let span_id = self.next_span_id.fetch_add(1, Ordering::Relaxed);
        if let Ok(mut guard) = self.active_spans.lock() {
            guard.insert(span_id, span);
        }
        HttpSpanToken {
            effective_trace,
            span_id,
        }
    }

    fn on_sse_event(&self, token: &HttpSpanToken, event_name: &'static str) {
        if let Ok(mut guard) = self.active_spans.lock()
            && let Some(span) = guard.get_mut(&token.span_id)
        {
            span.add_event(event_name, Vec::new());
        }
    }

    fn on_request_finish(&self, token: HttpSpanToken, outcome: &HttpRequestOutcomeMeta<'_>) {
        let span = self
            .active_spans
            .lock()
            .ok()
            .and_then(|mut guard| guard.remove(&token.span_id));
        let Some(mut span) = span else {
            return;
        };

        span.set_attribute(KeyValue::new(
            ATTR_HTTP_RESPONSE_STATUS_CODE,
            i64::from(outcome.status_code),
        ));
        if let Some(problem) = outcome.problem_type {
            span.set_attribute(KeyValue::new(ATTR_PROBLEM_TYPE, problem.to_string()));
        }
        if let Some(err) = outcome.error_type {
            span.set_attribute(KeyValue::new(ATTR_ERROR_TYPE, err.to_string()));
        }

        match outcome.status_code {
            500..=599 => span.set_status(Status::error(
                outcome
                    .error_type
                    .unwrap_or("http_internal_error")
                    .to_string(),
            )),
            200..=299 => span.set_status(Status::Ok),
            _ => span.set_status(Status::Unset),
        }
        span.end();
    }
}

#[cfg(test)]
mod tests {
    use ironside_core::agent::{Actor, ParsedTraceParent, TraceContext};
    use opentelemetry::trace::{SpanKind, Status};

    use super::*;
    use crate::otel::semconv::{EVENT_HTTP_SSE_CONNECTED, METRIC_TRACE_INVALID_CONTEXT_TOTAL};
    use crate::otel::testing::span_attr;
    use crate::otel::{OtelResourceConfig, OtelTelemetryBundle};

    const EXT_TP: &str = "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01";

    #[test]
    fn http_bridge_propagates_child_trace_records_semconv_and_degrades_invalid_headers() {
        let harness = OtelTelemetryBundle::in_memory(OtelResourceConfig::new("http-bridge-test"));
        let bridge = harness.http_bridge();
        let actor = Actor::agent("http-agent").with_session("s-http");

        let token = bridge.on_request_start(&HttpRequestSpanMeta {
            method: "POST",
            route: "/v1/actions/{action}",
            actor: Some(&actor),
            incoming_trace: Some(TraceContext::from_traceparent(EXT_TP).with_tracestate("v=1")),
        });
        let child = token
            .effective_trace
            .as_ref()
            .and_then(|t| t.traceparent.as_deref())
            .expect("child traceparent");
        let parsed_child = ParsedTraceParent::parse(child).expect("valid canonical child");
        assert_eq!(
            parsed_child.trace_id_hex(),
            "4bf92f3577b34da6a3ce929d0e0e4736"
        );
        assert_ne!(parsed_child.parent_id_hex(), "00f067aa0ba902b7");

        bridge.on_sse_event(&token, EVENT_HTTP_SSE_CONNECTED);
        bridge.on_request_finish(
            token,
            &HttpRequestOutcomeMeta {
                status_code: 200,
                problem_type: None,
                error_type: None,
            },
        );

        let bad_token = bridge.on_request_start(&HttpRequestSpanMeta {
            method: "GET",
            route: "/v1/semantic/summary",
            actor: None,
            incoming_trace: Some(TraceContext::from_traceparent("ff-bad")),
        });
        assert!(bad_token.effective_trace.is_none());
        bridge.on_request_finish(
            bad_token,
            &HttpRequestOutcomeMeta {
                status_code: 409,
                problem_type: Some("urn:ironside:problem:revision-conflict"),
                error_type: Some("revision_conflict"),
            },
        );

        harness.flush().expect("flush");
        let spans = harness.finished_spans();
        assert_eq!(spans.len(), 2);

        let post = &spans[0];
        assert_eq!(post.name, "POST /v1/actions/{action}");
        assert_eq!(post.span_kind, SpanKind::Server);
        assert_eq!(post.status, Status::Ok);
        assert_eq!(post.parent_span_id.to_string(), "00f067aa0ba902b7");
        assert_eq!(
            post.span_context.span_id().to_string(),
            parsed_child.parent_id_hex()
        );
        assert_eq!(
            span_attr(post, ATTR_HTTP_RESPONSE_STATUS_CODE).as_deref(),
            Some("200")
        );
        assert!(
            post.events
                .iter()
                .any(|e| e.name == EVENT_HTTP_SSE_CONNECTED)
        );

        let get = &spans[1];
        assert_eq!(get.name, "GET /v1/semantic/summary");
        assert_eq!(get.status, Status::Unset);
        assert_eq!(
            span_attr(get, ATTR_PROBLEM_TYPE).as_deref(),
            Some("urn:ironside:problem:revision-conflict")
        );
        assert!(
            get.events
                .iter()
                .any(|e| e.name == EVENT_TRACE_INVALID_CONTEXT)
        );

        assert_eq!(
            harness.counter_sum(
                METRIC_TRACE_INVALID_CONTEXT_TOTAL,
                &[
                    ("ironside.protocol", "http"),
                    ("ironside.trace.field", "traceparent"),
                ],
            ),
            1
        );
        harness.shutdown().expect("shutdown");
    }
}
