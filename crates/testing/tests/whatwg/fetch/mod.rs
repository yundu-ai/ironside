//! WHATWG Fetch Living Standard conformance tests.
//!
//! Specification: <https://fetch.spec.whatwg.org/>
//!
//! Active tests (`active`) exercise real shipped Ironside production APIs:
//! - `ironside_core::agent::{TraceContext, ParsedTraceParent, ParsedTraceState}` (W3C Trace
//!   Context HTTP header parsing, OWS trimming, canonicalization, and sanitization)
//! - `ironside_protocol::telemetry::{ProtocolKind, ProtocolTelemetry, normalize_incoming_trace}`
//! - `ironside_debug::providers::{NetworkProtocol, NetworkTraceEntry, NetworkTraceSink, ...}`
//! - `ironside_devtools::{DevToolsWebServer, DevToolsWebConfig, collect_live_devtools_snapshot}`
//!   (real loopback HTTP/1.1 request/response framing, status codes, headers, and JSON endpoints)
//!
//! Unimplemented WHATWG Fetch client primitives are tracked as Option A
//! `#[ignore = "spec gap: ..."]` WPT-grade table-driven acceptance vectors in
//! `headers_cors` and `request_response`.

mod active;
mod headers_cors;
mod request_response;
