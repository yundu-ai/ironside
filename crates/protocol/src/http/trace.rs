//! W3C Trace Context Level 1 HTTP header parsing, normalization, and safe degradation.

use http::HeaderMap;
use ironside_core::agent::{TraceContext, TraceContextError, TraceField};

use super::hooks::HttpRequestSpanToken;

pub const HEADER_TRACEPARENT: &str = "traceparent";
pub const HEADER_TRACESTATE: &str = "tracestate";

/// Normalized W3C Trace Context extracted from incoming HTTP request headers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedTrace {
    /// Raw incoming headers before normalization (forwarded to `OtelHttpBridge`).
    pub raw: Option<TraceContext>,
    /// Canonical lowercase W3C `TraceContext` when `traceparent` was present and valid.
    pub normalized: Option<TraceContext>,
    /// Low-cardinality W3C validation diagnostics (never echoes raw header bytes).
    pub diagnostics: Vec<TraceContextError>,
    /// `true` when an explicit `traceparent` header was present and failed W3C validation.
    pub had_invalid_traceparent: bool,
}

impl ResolvedTrace {
    pub fn empty() -> Self {
        Self {
            raw: None,
            normalized: None,
            diagnostics: Vec::new(),
            had_invalid_traceparent: false,
        }
    }

    /// Parses and normalizes `traceparent` and `tracestate` using [`TraceContext::normalize`].
    ///
    /// Invalid headers never reject the HTTP request; instead `normalized` is set to `None` and
    /// `diagnostics` records low-cardinality error codes.
    pub fn from_headers(headers: &HeaderMap) -> Self {
        let traceparent = extract_traceparent(headers);
        let tracestate = extract_tracestate(headers);

        if traceparent.is_none() && tracestate.is_none() {
            return Self::empty();
        }

        let raw = TraceContext {
            traceparent,
            tracestate,
        };
        let outcome = raw.normalize();
        let had_invalid_traceparent = outcome
            .diagnostics
            .iter()
            .any(|err| err.field() == TraceField::TraceParent);

        Self {
            raw: Some(raw),
            normalized: outcome.normalized,
            diagnostics: outcome.diagnostics,
            had_invalid_traceparent,
        }
    }

    /// Canonical `traceparent` value safe to echo on HTTP responses and RFC 9457 error bodies.
    pub fn response_traceparent(&self) -> Option<&str> {
        self.normalized
            .as_ref()
            .and_then(|ctx| ctx.traceparent.as_deref())
    }

    /// Resolves the `TraceContext` to attach to `ActionRequest::with_trace`.
    ///
    /// Degrades to `None` whenever the incoming `traceparent` was explicitly invalid.
    pub fn outbound_trace(&self, token: Option<&HttpRequestSpanToken>) -> Option<TraceContext> {
        if self.had_invalid_traceparent {
            return None;
        }
        token
            .and_then(|tok| tok.effective_trace.clone())
            .or_else(|| self.normalized.clone())
    }
}

fn extract_traceparent(headers: &HeaderMap) -> Option<String> {
    let mut values = headers.get_all(HEADER_TRACEPARENT).iter();
    let first = values.next()?;
    if values.next().is_some() {
        // W3C Trace Context prohibits multiple `traceparent` headers; degrade cleanly.
        return Some("\x00multiple".to_string());
    }
    match first.to_str() {
        Ok(s) => Some(s.to_string()),
        Err(_) => Some("\x00non-utf8".to_string()),
    }
}

fn extract_tracestate(headers: &HeaderMap) -> Option<String> {
    let mut combined = String::new();
    let mut saw_any = false;
    for val in headers.get_all(HEADER_TRACESTATE) {
        if saw_any {
            combined.push(',');
        }
        saw_any = true;
        match val.to_str() {
            Ok(s) => combined.push_str(s),
            Err(_) => combined.push_str("\x00invalid"),
        }
    }
    saw_any.then_some(combined)
}
