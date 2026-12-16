//! Zero-dependency HTTP/SSE observability hooks and Stage 2E OpenTelemetry bridge adapter.

use std::sync::{Arc, Mutex};

use ironside_core::agent::{Actor, Revision, TraceContext, TraceContextError};

/// Metadata supplied to [`HttpObservabilityHook::on_request_start`].
#[derive(Debug, Clone)]
pub struct HttpRequestContext<'a> {
    pub method: &'a str,
    pub route: &'a str,
    pub actor: Option<&'a Actor>,
    /// Raw incoming W3C Trace Context headers prior to normalization.
    pub raw_trace: Option<&'a TraceContext>,
    /// Canonical normalized W3C Trace Context when `traceparent` was valid.
    pub normalized_trace: Option<&'a TraceContext>,
}

/// Lightweight opaque span token returned by [`HttpObservabilityHook::on_request_start`].
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HttpRequestSpanToken {
    /// Optional child W3C `TraceContext` propagated into `ActionRequest.trace`.
    pub effective_trace: Option<TraceContext>,
    pub span_id: u64,
}

impl HttpRequestSpanToken {
    pub const fn empty() -> Self {
        Self {
            effective_trace: None,
            span_id: 0,
        }
    }
}

/// Completed HTTP response metadata passed to [`HttpObservabilityHook::on_request_complete`].
#[derive(Debug, Clone, Copy)]
pub struct HttpRequestOutcome<'a> {
    pub status_code: u16,
    pub problem_type: Option<&'a str>,
    pub error_code: Option<&'a str>,
    pub duration_us: u64,
    pub traceparent: Option<&'a str>,
}

/// Lifecycle events emitted by WHATWG SSE connections on `GET /v1/events`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SseLifecycleEvent {
    Connected {
        last_revision: Option<Revision>,
    },
    Resync {
        current_revision: Revision,
        reason: &'static str,
    },
    Lagged {
        skipped: u64,
    },
    Disconnected,
}

/// Pluggable observability hook for HTTP/SSE request spans, metrics, and trace diagnostics.
pub trait HttpObservabilityHook: Send + Sync + 'static {
    fn on_request_start(&self, _ctx: &HttpRequestContext<'_>) -> HttpRequestSpanToken {
        HttpRequestSpanToken::empty()
    }

    fn on_request_complete(&self, _token: HttpRequestSpanToken, _outcome: &HttpRequestOutcome<'_>) {
    }

    fn on_sse_lifecycle(&self, _token: &HttpRequestSpanToken, _event: SseLifecycleEvent) {}

    fn on_invalid_traceparent(&self, _route: &str, _error: TraceContextError) {}
}

/// Default zero-overhead no-op implementation of [`HttpObservabilityHook`].
#[derive(Debug, Default, Clone, Copy)]
pub struct NoopObservabilityHook;

impl HttpObservabilityHook for NoopObservabilityHook {}

/// Request-scoped handoff slot allowing SSE streams to take ownership of the active span token.
#[derive(Clone)]
pub(crate) struct SharedSpanToken {
    inner: Arc<Mutex<Option<HttpRequestSpanToken>>>,
}

impl SharedSpanToken {
    pub(crate) fn new(token: HttpRequestSpanToken) -> Self {
        Self {
            inner: Arc::new(Mutex::new(Some(token))),
        }
    }

    pub(crate) fn peek(&self) -> Option<HttpRequestSpanToken> {
        self.inner.lock().ok().and_then(|guard| guard.clone())
    }

    pub(crate) fn take(&self) -> Option<HttpRequestSpanToken> {
        self.inner.lock().ok().and_then(|mut guard| guard.take())
    }
}

/// Adapter forwarding [`HttpObservabilityHook`] callbacks to Stage 2E's
/// [`crate::otel::HttpObservabilityBridge`] (e.g. [`crate::otel::OtelHttpBridge`]).
#[cfg(feature = "otel")]
pub struct OtelHttpHookAdapter {
    bridge: Arc<dyn crate::otel::HttpObservabilityBridge>,
}

#[cfg(feature = "otel")]
impl OtelHttpHookAdapter {
    pub fn new(bridge: Arc<dyn crate::otel::HttpObservabilityBridge>) -> Self {
        Self { bridge }
    }
}

#[cfg(feature = "otel")]
impl HttpObservabilityHook for OtelHttpHookAdapter {
    fn on_request_start(&self, ctx: &HttpRequestContext<'_>) -> HttpRequestSpanToken {
        let token = self
            .bridge
            .on_request_start(&crate::otel::HttpRequestSpanMeta {
                method: ctx.method,
                route: ctx.route,
                actor: ctx.actor,
                incoming_trace: ctx.raw_trace.cloned(),
            });
        HttpRequestSpanToken {
            effective_trace: token.effective_trace,
            span_id: token.span_id,
        }
    }

    fn on_request_complete(&self, token: HttpRequestSpanToken, outcome: &HttpRequestOutcome<'_>) {
        self.bridge.on_request_finish(
            crate::otel::HttpSpanToken {
                effective_trace: token.effective_trace,
                span_id: token.span_id,
            },
            &crate::otel::HttpRequestOutcomeMeta {
                status_code: outcome.status_code,
                problem_type: outcome.problem_type,
                error_type: outcome.error_code,
            },
        );
    }

    fn on_sse_lifecycle(&self, token: &HttpRequestSpanToken, event: SseLifecycleEvent) {
        let event_name = match event {
            SseLifecycleEvent::Connected { .. } => crate::otel::semconv::EVENT_HTTP_SSE_CONNECTED,
            SseLifecycleEvent::Disconnected => crate::otel::semconv::EVENT_HTTP_SSE_DISCONNECTED,
            SseLifecycleEvent::Resync { .. } => "ironside.http.sse.resync",
            SseLifecycleEvent::Lagged { .. } => "ironside.http.sse.lagged",
        };
        self.bridge.on_sse_event(
            &crate::otel::HttpSpanToken {
                effective_trace: token.effective_trace.clone(),
                span_id: token.span_id,
            },
            event_name,
        );
    }
}
