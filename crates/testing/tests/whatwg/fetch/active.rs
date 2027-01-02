//! Active WHATWG Fetch / HTTP conformance tests exercising shipped Ironside APIs.

use std::io::{Read, Write};
use std::net::TcpStream;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use ironside_core::agent::{
    MAX_TRACESTATE_BYTES, MAX_TRACESTATE_ENTRIES, ParsedTraceParent, ParsedTraceState,
    TraceContext, TraceContextError, TraceField,
};
use ironside_debug::providers::{
    DEFAULT_NETWORK_TRACE_CAPACITY, NetworkProtocol, NetworkTraceEntry, NetworkTraceSink,
    clear_network_sinks, clear_network_traces, record_network_trace, register_network_sink,
    snapshot_network_traces,
};
use ironside_devtools::{DevToolsWebConfig, DevToolsWebServer, collect_live_devtools_snapshot};
use ironside_kernel::TraceDiagnostic;
use ironside_protocol::telemetry::{
    NoopProtocolTelemetry, ProtocolKind, ProtocolSpanToken, ProtocolTelemetry,
    normalize_incoming_trace,
};

fn network_probe_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn sample_entry(
    id: &str,
    method: &str,
    protocol: NetworkProtocol,
    status: Option<u16>,
) -> NetworkTraceEntry {
    NetworkTraceEntry {
        id: id.to_string(),
        method: method.to_string(),
        url: format!("https://api.ironside.invalid/{id}"),
        protocol,
        status,
        duration_ms: 12.5,
        request_bytes: 128,
        response_bytes: 512,
        streaming_chunks: u64::from(matches!(protocol, NetworkProtocol::Sse)),
        error: None,
        timestamp_us: 1_700_000_000_000,
    }
}

struct RecordingNetworkSink {
    seen: Mutex<Vec<NetworkTraceEntry>>,
}

impl RecordingNetworkSink {
    fn new() -> Self {
        Self {
            seen: Mutex::new(Vec::new()),
        }
    }

    fn take(&self) -> Vec<NetworkTraceEntry> {
        self.seen.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }
}

impl NetworkTraceSink for RecordingNetworkSink {
    fn on_trace(&self, entry: &NetworkTraceEntry) {
        self.seen
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push(entry.clone());
    }
}

struct RecordingProtocolTelemetry {
    invalid: Mutex<Vec<(ProtocolKind, TraceDiagnostic)>>,
}

impl RecordingProtocolTelemetry {
    fn new() -> Self {
        Self {
            invalid: Mutex::new(Vec::new()),
        }
    }

    fn take(&self) -> Vec<(ProtocolKind, TraceDiagnostic)> {
        self.invalid
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone()
    }
}

impl ProtocolTelemetry for RecordingProtocolTelemetry {
    fn on_invalid_trace(&self, protocol: ProtocolKind, diagnostic: &TraceDiagnostic) {
        self.invalid
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .push((protocol, *diagnostic));
    }
}

fn send_http_raw(port: u16, request: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect loopback devtools");
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .expect("set read timeout");
    stream
        .set_write_timeout(Some(Duration::from_secs(3)))
        .expect("set write timeout");
    stream.write_all(request.as_bytes()).expect("write request");
    stream.flush().expect("flush request");

    let mut response = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => response.extend_from_slice(&chunk[..n]),
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(_) if !response.is_empty() => break,
            Err(e) => panic!("loopback HTTP read failed on port {port}: {e}"),
        }
    }
    String::from_utf8_lossy(&response).into_owned()
}

#[test]
fn traceparent_header_parsing_canonicalization_and_rejection_matrix() {
    let valid_v0 = " \t00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01\t ";
    let parsed = ParsedTraceParent::parse(valid_v0).expect("valid v0 traceparent");
    assert_eq!(parsed.version, 0x00);
    assert_eq!(parsed.trace_id_hex(), "4bf92f3577b34da6a3ce929d0e0e4736");
    assert_eq!(parsed.parent_id_hex(), "00f067aa0ba902b7");
    assert_eq!(parsed.trace_flags, 0x01);
    assert!(parsed.is_sampled());
    assert_eq!(
        parsed.to_canonical_header(),
        "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01"
    );

    let unsampled =
        ParsedTraceParent::parse("00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-00")
            .expect("unsampled v0");
    assert!(!unsampled.is_sampled());

    // Future version 01 allows dash-delimited trailing extension fields; version ff is forbidden.
    let future =
        ParsedTraceParent::parse("01-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01-extra")
            .expect("future version with dash extension");
    assert_eq!(future.version, 0x01);

    let invalid_cases = [
        ("", TraceContextError::InvalidTraceParentLength),
        (
            "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01-extra",
            TraceContextError::InvalidTraceParentLength,
        ),
        (
            "01-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01extra",
            TraceContextError::InvalidTraceParentFormat,
        ),
        (
            "ff-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
            TraceContextError::InvalidTraceParentVersion,
        ),
        (
            "00-4BF92F3577B34DA6A3CE929D0E0E4736-00f067aa0ba902b7-01",
            TraceContextError::InvalidTraceParentHex,
        ),
        (
            "00-00000000000000000000000000000000-00f067aa0ba902b7-01",
            TraceContextError::AllZeroTraceId,
        ),
        (
            "00-4bf92f3577b34da6a3ce929d0e0e4736-0000000000000000-01",
            TraceContextError::AllZeroParentId,
        ),
        (
            "00_4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01",
            TraceContextError::InvalidTraceParentFormat,
        ),
        (
            "00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-0\x01",
            TraceContextError::InvalidTraceParentFormat,
        ),
    ];
    for (raw, expected) in invalid_cases {
        assert_eq!(
            ParsedTraceParent::parse(raw),
            Err(expected),
            "traceparent `{raw:?}` must produce {expected:?}"
        );
        assert_eq!(expected.field(), TraceField::TraceParent);
    }
}

#[test]
fn tracestate_sanitization_deduplication_and_bounds_enforcement() {
    let (state, diags) = ParsedTraceState::parse_sanitized(
        " rojo=00f067aa0ba902b7 , tenant1@sys=val1, rojo=dup, BAD=upper, empty=, badval=a=b ",
    );
    let parsed = state.expect("valid members retained");
    assert_eq!(parsed.len(), 2);
    assert_eq!(parsed.get("rojo"), Some("00f067aa0ba902b7"));
    assert_eq!(parsed.get("tenant1@sys"), Some("val1"));
    assert_eq!(
        parsed.to_header_value(),
        "rojo=00f067aa0ba902b7,tenant1@sys=val1"
    );
    assert!(diags.contains(&TraceContextError::DuplicateTraceStateKey));
    assert!(diags.contains(&TraceContextError::InvalidTraceStateEntry));

    // Entry count capped at MAX_TRACESTATE_ENTRIES (32).
    let many: Vec<String> = (0..(MAX_TRACESTATE_ENTRIES + 4))
        .map(|i| format!("k{i}=v"))
        .collect();
    let (capped, cap_diags) = ParsedTraceState::parse_sanitized(&many.join(","));
    assert_eq!(capped.unwrap().len(), MAX_TRACESTATE_ENTRIES);
    assert!(cap_diags.contains(&TraceContextError::TraceStateTooManyEntries));

    // Total serialized header byte length capped at MAX_TRACESTATE_BYTES (512).
    let long_val = "x".repeat(200);
    let oversized = format!("a={long_val},b={long_val},c={long_val}");
    let (bounded, len_diags) = ParsedTraceState::parse_sanitized(&oversized);
    let header = bounded.unwrap().to_header_value();
    assert!(header.len() <= MAX_TRACESTATE_BYTES);
    assert!(len_diags.contains(&TraceContextError::TraceStateTooLong));

    // tracestate without traceparent is dropped with diagnostic.
    let orphan = TraceContext {
        traceparent: None,
        tracestate: Some("rojo=1".to_string()),
    }
    .normalize();
    assert!(orphan.normalized.is_none());
    assert_eq!(
        orphan.diagnostics,
        vec![TraceContextError::TraceStateDroppedWithoutTraceParent]
    );
}

#[test]
fn protocol_telemetry_http_trace_normalization_and_outbound_degradation() {
    assert_eq!(ProtocolKind::Http.as_str(), "http");
    assert_eq!(ProtocolKind::Mcp.as_str(), "mcp");
    assert_eq!(ProtocolKind::Cli.as_str(), "cli");

    let observer = RecordingProtocolTelemetry::new();
    let valid_ctx =
        TraceContext::from_traceparent(" 00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01 ")
            .with_tracestate("congo=t61rcWkgMzE");
    let resolved = normalize_incoming_trace(ProtocolKind::Http, Some(valid_ctx), &observer);
    assert!(!resolved.had_invalid_traceparent);
    assert!(resolved.diagnostics.is_empty());
    assert!(observer.take().is_empty());

    let child =
        TraceContext::from_traceparent("00-4bf92f3577b34da6a3ce929d0e0e4736-1111222233334444-01");
    let token = ProtocolSpanToken {
        propagated_trace: Some(child.clone()),
        span_id: 7,
    };
    assert_eq!(resolved.outbound_trace(Some(&token)), Some(child));
    assert_eq!(resolved.outbound_trace(None), resolved.normalized);

    // Invalid traceparent degrades cleanly to None even if a span token exists.
    let bad_ctx = TraceContext::from_traceparent("invalid-header");
    let bad_res = normalize_incoming_trace(ProtocolKind::Http, Some(bad_ctx), &observer);
    assert!(bad_res.had_invalid_traceparent);
    assert!(bad_res.normalized.is_none());
    assert_eq!(bad_res.outbound_trace(Some(&token)), None);
    let recorded = observer.take();
    assert_eq!(recorded.len(), 1);
    assert_eq!(recorded[0].0, ProtocolKind::Http);
    assert_eq!(recorded[0].1.field, TraceField::TraceParent);

    let empty = normalize_incoming_trace(ProtocolKind::Http, None, &NoopProtocolTelemetry);
    assert!(empty.normalized.is_none());
    assert!(!empty.had_invalid_traceparent);
}

#[test]
fn network_trace_sink_forwarding_and_bounded_ring_eviction() {
    let _guard = network_probe_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    clear_network_traces();
    clear_network_sinks();

    assert_eq!(NetworkProtocol::Http.as_str(), "http");
    assert_eq!(NetworkProtocol::Sse.as_str(), "sse");
    assert_eq!(NetworkProtocol::WebSocket.as_str(), "websocket");
    assert_eq!(NetworkProtocol::Custom.as_str(), "custom");

    let sink = Arc::new(RecordingNetworkSink::new());
    register_network_sink(sink.clone());

    let e1 = sample_entry("req-1", "GET", NetworkProtocol::Http, Some(200));
    let e2 = sample_entry("req-2", "POST", NetworkProtocol::Sse, Some(200));
    record_network_trace(e1.clone());
    record_network_trace(e2.clone());

    let snap = snapshot_network_traces();
    assert_eq!(snap, vec![e1.clone(), e2.clone()]);
    assert_eq!(sink.take(), vec![e1, e2]);

    // Verify bounded ring retains exact latest DEFAULT_NETWORK_TRACE_CAPACITY entries.
    clear_network_traces();
    clear_network_sinks();
    let total = DEFAULT_NETWORK_TRACE_CAPACITY + 5;
    for idx in 0..total {
        record_network_trace(sample_entry(
            &format!("ring-{idx}"),
            "GET",
            NetworkProtocol::Http,
            Some(200),
        ));
    }
    let bounded = snapshot_network_traces();
    assert_eq!(bounded.len(), DEFAULT_NETWORK_TRACE_CAPACITY);
    assert_eq!(bounded.first().unwrap().id, "ring-5");
    assert_eq!(bounded.last().unwrap().id, format!("ring-{}", total - 1));

    clear_network_traces();
}

#[test]
fn devtools_loopback_http_server_methods_status_codes_and_headers() {
    let _guard = network_probe_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    clear_network_traces();
    record_network_trace(sample_entry(
        "http-probe-1",
        "GET",
        NetworkProtocol::Http,
        Some(201),
    ));

    let mut server =
        DevToolsWebServer::start(DevToolsWebConfig::default()).expect("start loopback server");
    let port = server.local_port();

    // GET / -> 200 OK with text/html and Cache-Control: no-store
    let index_resp = send_http_raw(port, "GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n");
    assert!(index_resp.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(index_resp.contains("Content-Type: text/html; charset=utf-8\r\n"));
    assert!(index_resp.contains("Cache-Control: no-store\r\n"));

    // GET /api/snapshot -> 200 OK JSON reflecting live network probes
    let live = collect_live_devtools_snapshot(&[], None);
    server.publish_snapshot(live);
    let snap_resp = send_http_raw(
        port,
        "GET /api/snapshot HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
    );
    assert!(snap_resp.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(snap_resp.contains("Content-Type: application/json; charset=utf-8\r\n"));
    let (_, body) = snap_resp.split_once("\r\n\r\n").expect("http body");
    let parsed: serde_json::Value = serde_json::from_str(body).expect("valid snapshot json");
    assert_eq!(parsed["network"][0]["id"], "http-probe-1");
    assert_eq!(parsed["network"][0]["status"], 201);

    // POST /api/action -> 200 OK JSON action response
    let payload = r#"{"action":"clear_network"}"#;
    let action_req = format!(
        "POST /api/action HTTP/1.1\r\nHost: 127.0.0.1\r\nContent-Length: {}\r\n\r\n{payload}",
        payload.len()
    );
    let action_resp = send_http_raw(port, &action_req);
    assert!(action_resp.starts_with("HTTP/1.1 200 OK\r\n"));
    assert!(action_resp.contains(r#""ok":true"#));
    assert!(snapshot_network_traces().is_empty());

    // Unknown path -> 404 Not Found
    let not_found = send_http_raw(
        port,
        "GET /does-not-exist HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
    );
    assert!(not_found.starts_with("HTTP/1.1 404 Not Found\r\n"));

    // Malformed request line -> 400 Bad Request
    let bad_req = send_http_raw(port, "BROKEN\r\n\r\n");
    assert!(bad_req.starts_with("HTTP/1.1 400 Bad Request\r\n"));

    // Too many headers (> 64) -> 431 Request Header Fields Too Large
    let mut too_many = String::from("GET / HTTP/1.1\r\n");
    for i in 0..70 {
        too_many.push_str(&format!("X-H-{i}: v\r\n"));
    }
    too_many.push_str("\r\n");
    let too_large = send_http_raw(port, &too_many);
    assert!(too_large.starts_with("HTTP/1.1 431 Request Header Fields Too Large\r\n"));

    server.stop();
}
