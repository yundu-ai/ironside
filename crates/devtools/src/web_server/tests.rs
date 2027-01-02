use std::io::{Cursor, Read, Write};
use std::net::TcpStream;
use std::sync::Arc;
use std::time::Duration;

use ironside_debug::{
    CacheMetric, NetworkProtocol, NetworkTraceEntry, ReactivityNodeKind, StorageEntry,
    StorageInspectorProvider, StorageScope, clear_cache_metrics, clear_network_traces,
    clear_reactivity_graph, clear_storage_providers, record_cache_metric, record_network_trace,
    record_reactivity_recompute, record_reactivity_write, register_storage_provider,
};
use serde_json::Value;

use super::http::is_loopback_origin;
use super::ws::{
    WsError, WsFrame, compute_accept_key, is_valid_ws_key, read_ws_frame, read_ws_server_frame,
    write_ws_close_frame,
};
use super::{DEVTOOLS_PANELS, DevToolsWebConfig, DevToolsWebServer, MAX_WS_CONNECTIONS};

struct TestStorage;

impl StorageInspectorProvider for TestStorage {
    fn provider_name(&self) -> &str {
        "os-prefs"
    }

    fn list_entries(&self) -> Vec<StorageEntry> {
        vec![StorageEntry {
            provider: "os-prefs".to_string(),
            scope: StorageScope::Preferences,
            key: "ui.theme".to_string(),
            value_preview: "dark".to_string(),
            size_bytes: 4,
            redacted: false,
        }]
    }
}

fn http_exchange(port: u16, raw_req: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect loopback");
    stream
        .set_read_timeout(Some(Duration::from_secs(3)))
        .expect("timeout");
    stream.write_all(raw_req.as_bytes()).expect("write req");
    stream.flush().expect("flush");
    let mut resp = String::new();
    let _ = stream.read_to_string(&mut resp);
    resp
}

#[test]
fn rejects_non_loopback_bind_address() {
    let err = DevToolsWebServer::start(DevToolsWebConfig {
        bind_addr: "0.0.0.0:0".to_string(),
        preview_uri: None,
    })
    .err()
    .expect("wildcard bind should be rejected");
    assert!(err.contains("loopback"));
}

#[test]
fn rfc6455_accept_key_matches_standard_vector() {
    assert_eq!(
        compute_accept_key("dGhlIHNhbXBsZSBub25jZQ=="),
        "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
    );
}

#[test]
fn serves_html_7_panel_snapshot_actions_and_live_websocket_updates() {
    clear_reactivity_graph();
    clear_cache_metrics();
    clear_storage_providers();
    clear_network_traces();

    record_reactivity_write(42, 3);
    record_reactivity_recompute(ReactivityNodeKind::Memo, 43, &[42]);
    record_cache_metric(CacheMetric {
        name: "GlyphAtlas".to_string(),
        category: "gpu".to_string(),
        entries: 128,
        used_bytes: 1024 * 1024,
        capacity_bytes: 4 * 1024 * 1024,
        hits: 95,
        misses: 5,
        evictions: 0,
    });
    register_storage_provider(Arc::new(TestStorage));
    record_network_trace(NetworkTraceEntry {
        id: "sse-1".to_string(),
        method: "POST".to_string(),
        url: "https://api.example.com/stream".to_string(),
        protocol: NetworkProtocol::Sse,
        status: Some(200),
        duration_ms: 120.0,
        request_bytes: 128,
        response_bytes: 2048,
        streaming_chunks: 12,
        error: None,
        timestamp_us: 1000,
    });

    let mut server = DevToolsWebServer::start(DevToolsWebConfig {
        bind_addr: "127.0.0.1:0".to_string(),
        preview_uri: Some("ironside-dev://127.0.0.1:9001?token=abc".to_string()),
    })
    .expect("start devtools server");
    let port = server.local_port();
    assert!(server.url().starts_with("http://127.0.0.1:"));

    // 1. HTML SPA endpoint
    let html_resp = http_exchange(port, "GET / HTTP/1.1\r\nHost: localhost\r\n\r\n");
    assert!(html_resp.starts_with("HTTP/1.1 200 OK"));
    for panel in DEVTOOLS_PANELS {
        assert!(
            html_resp.contains(&format!("data-tab=\"{panel}\"")),
            "missing panel tab {panel}"
        );
    }

    // 2. REST 7-panel JSON snapshot
    let json_resp = http_exchange(
        port,
        "GET /api/snapshot HTTP/1.1\r\nHost: localhost\r\n\r\n",
    );
    let body = json_resp.split("\r\n\r\n").nth(1).expect("http body");
    let parsed: Value = serde_json::from_str(body).expect("valid snapshot json");
    assert_eq!(parsed["reactivity"]["nodes"].as_array().unwrap().len(), 2);
    assert_eq!(parsed["cache"].as_array().unwrap().len(), 1);
    assert_eq!(parsed["storage"].as_array().unwrap().len(), 1);
    assert_eq!(parsed["network"].as_array().unwrap().len(), 1);

    // 3. Real RFC 6455 WebSocket upgrade + initial push + live hot-reload push
    let mut ws = TcpStream::connect(("127.0.0.1", port)).expect("connect ws");
    ws.set_read_timeout(Some(Duration::from_secs(3)))
        .expect("ws timeout");
    let upgrade = "GET /ws HTTP/1.1\r\n\
                   Host: 127.0.0.1\r\n\
                   Upgrade: websocket\r\n\
                   Connection: Upgrade\r\n\
                   Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
                   Sec-WebSocket-Version: 13\r\n\r\n";
    ws.write_all(upgrade.as_bytes()).expect("write ws upgrade");
    ws.flush().expect("flush ws");

    let mut header_buf = Vec::new();
    let mut byte = [0u8; 1];
    while !header_buf.ends_with(b"\r\n\r\n") {
        ws.read_exact(&mut byte).expect("read upgrade header");
        header_buf.push(byte[0]);
    }
    let header_str = String::from_utf8(header_buf).expect("utf8 header");
    assert!(header_str.contains("101 Switching Protocols"));
    assert!(header_str.contains("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="));

    let first = read_ws_server_frame(&mut ws)
        .expect("read initial frame")
        .expect("frame present");
    let WsFrame::Text(first_json) = first else {
        panic!("expected text frame");
    };
    let first_val: Value = serde_json::from_str(&first_json).expect("ws json");
    assert_eq!(first_val["reload_state"], "ready");

    server.notify_reload_status("rebuilding", "Compiling Rust changes...");
    let second = read_ws_server_frame(&mut ws)
        .expect("read reload frame")
        .expect("reload frame present");
    let WsFrame::Text(second_json) = second else {
        panic!("expected reload text frame");
    };
    let second_val: Value = serde_json::from_str(&second_json).expect("ws reload json");
    assert_eq!(second_val["reload_state"], "rebuilding");
    assert_eq!(second_val["reload_message"], "Compiling Rust changes...");
    drop(ws);

    // 4. POST /api/action clears network traces
    let action_body = r#"{"action":"clear_network"}"#;
    let action_req = format!(
        "POST /api/action HTTP/1.1\r\nHost: localhost\r\nContent-Length: {}\r\n\r\n{action_body}",
        action_body.len()
    );
    let action_resp = http_exchange(port, &action_req);
    assert!(action_resp.contains("\"ok\":true"));

    server.stop();
    clear_reactivity_graph();
    clear_cache_metrics();
    clear_storage_providers();
    clear_network_traces();
}

fn build_client_frame(fin: bool, rsv: u8, opcode: u8, masked: bool, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let b0 = (if fin { 0x80 } else { 0 }) | (rsv & 0x70) | (opcode & 0x0F);
    out.push(b0);
    let mask_bit = if masked { 0x80 } else { 0 };
    if payload.len() <= 125 {
        out.push(mask_bit | payload.len() as u8);
    } else {
        out.push(mask_bit | 126);
        out.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    }
    if masked {
        let key = [0x37, 0xFA, 0x21, 0x3D];
        out.extend_from_slice(&key);
        for (i, &b) in payload.iter().enumerate() {
            out.push(b ^ key[i % 4]);
        }
    } else {
        out.extend_from_slice(payload);
    }
    out
}

fn ws_upgrade_connect(port: u16, origin: Option<&str>) -> (TcpStream, String) {
    let mut ws = TcpStream::connect(("127.0.0.1", port)).expect("connect ws");
    ws.set_read_timeout(Some(Duration::from_secs(3)))
        .expect("ws timeout");
    let origin_line = origin
        .map(|o| format!("Origin: {o}\r\n"))
        .unwrap_or_default();
    let req = format!(
        "GET /ws HTTP/1.1\r\n\
         Host: 127.0.0.1:{port}\r\n\
         Upgrade: WebSocket\r\n\
         Connection: keep-alive, Upgrade\r\n\
         {origin_line}\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Version: 13\r\n\r\n"
    );
    ws.write_all(req.as_bytes()).expect("write ws upgrade");
    ws.flush().expect("flush ws");

    let mut header_buf = Vec::new();
    let mut byte = [0u8; 1];
    while !header_buf.ends_with(b"\r\n\r\n") {
        ws.read_exact(&mut byte).expect("read upgrade header");
        header_buf.push(byte[0]);
    }
    (ws, String::from_utf8(header_buf).expect("utf8 header"))
}

#[test]
fn validates_loopback_origins_and_ws_keys() {
    for valid in [
        "http://127.0.0.1",
        "http://127.0.0.1:9229",
        "https://127.0.0.1:8443",
        "http://localhost",
        "http://localhost:3000",
        "https://localhost:3000",
        "http://[::1]",
        "http://[::1]:9229",
        "https://[::1]:9229",
    ] {
        assert!(is_loopback_origin(valid), "expected loopback: {valid}");
    }
    for invalid in [
        "https://evil.example",
        "http://localhost.evil.com",
        "http://127.0.0.1.evil.com",
        "http://localhost@evil.com",
        "http://127.0.0.1:99999",
        "http://localhost/path",
        "ws://127.0.0.1:9229",
        "null",
        "",
    ] {
        assert!(!is_loopback_origin(invalid), "expected rejected: {invalid}");
    }

    assert!(is_valid_ws_key("dGhlIHNhbXBsZSBub25jZQ=="));
    assert!(!is_valid_ws_key("not-base64"));
    assert!(!is_valid_ws_key("AAAA"));
    assert!(!is_valid_ws_key("dGhlIHNhbXBsZSBub25jZR==")); // non-zero trailing bits
}

#[test]
fn rejects_invalid_ws_handshake_headers_and_allows_loopback_origin() {
    let mut server = DevToolsWebServer::start(DevToolsWebConfig::default()).expect("start server");
    let port = server.local_port();

    // Missing Upgrade header -> 400
    let resp = http_exchange(
        port,
        "GET /ws HTTP/1.1\r\nHost: 127.0.0.1\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
    );
    assert!(resp.starts_with("HTTP/1.1 400 Bad Request"), "got: {resp}");

    // Missing Connection: Upgrade -> 400
    let resp = http_exchange(
        port,
        "GET /ws HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
    );
    assert!(resp.starts_with("HTTP/1.1 400 Bad Request"), "got: {resp}");

    // Invalid Sec-WebSocket-Key -> 400
    let resp = http_exchange(
        port,
        "GET /ws HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: invalid-key\r\nSec-WebSocket-Version: 13\r\n\r\n",
    );
    assert!(resp.starts_with("HTTP/1.1 400 Bad Request"), "got: {resp}");

    // Wrong Sec-WebSocket-Version -> 426 with Sec-WebSocket-Version: 13
    let resp = http_exchange(
        port,
        "GET /ws HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 8\r\n\r\n",
    );
    assert!(
        resp.starts_with("HTTP/1.1 426 Upgrade Required"),
        "got: {resp}"
    );
    assert!(
        resp.contains("Sec-WebSocket-Version: 13\r\n"),
        "missing version header: {resp}"
    );

    // Non-loopback Origin -> 403
    let resp = http_exchange(
        port,
        "GET /ws HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://attacker.example\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
    );
    assert!(resp.starts_with("HTTP/1.1 403 Forbidden"), "got: {resp}");

    // Oversized HTTP headers (> 64 lines) -> 431
    let mut many_headers = String::from("GET / HTTP/1.1\r\nHost: 127.0.0.1\r\n");
    for i in 0..70 {
        many_headers.push_str(&format!("X-Test-{i}: value\r\n"));
    }
    many_headers.push_str("\r\n");
    let resp = http_exchange(port, &many_headers);
    assert!(
        resp.starts_with("HTTP/1.1 431 Request Header Fields Too Large"),
        "got: {resp}"
    );

    // Valid loopback Origin -> 101 Switching Protocols
    let (mut ws, headers) = ws_upgrade_connect(port, Some("http://localhost:9229"));
    assert!(headers.starts_with("HTTP/1.1 101 Switching Protocols"));
    let _ = read_ws_server_frame(&mut ws).expect("initial snapshot");

    // Client Close frame -> server echoes Close frame
    let close_payload = [0x03, 0xE8]; // 1000 Normal Closure
    let close_frame = build_client_frame(true, 0, 0x8, true, &close_payload);
    ws.write_all(&close_frame).expect("write close");
    ws.flush().expect("flush close");
    let echoed = read_ws_server_frame(&mut ws)
        .expect("read close echo")
        .expect("close frame present");
    assert_eq!(
        echoed,
        WsFrame::Close {
            code: Some(1000),
            reason: String::new(),
        }
    );

    server.stop();
}

#[test]
fn enforces_rfc6455_framing_rules_and_fragmentation() {
    // 1. Unmasked client frame rejected with protocol error (1002)
    let unmasked = build_client_frame(true, 0, 0x1, false, b"hello");
    let err = read_ws_frame(&mut Cursor::new(unmasked)).expect_err("unmasked must fail");
    assert_eq!(err.close_code(), Some(1002));

    // 2. Non-zero RSV bits rejected with protocol error (1002)
    let rsv_frame = build_client_frame(true, 0x40, 0x1, true, b"hello");
    let err = read_ws_frame(&mut Cursor::new(rsv_frame)).expect_err("RSV1 must fail");
    assert_eq!(err.close_code(), Some(1002));

    // 3. Oversized control frame (> 125 bytes) rejected with protocol error (1002)
    let big_ping = build_client_frame(true, 0, 0x9, true, &[0u8; 126]);
    let err = read_ws_frame(&mut Cursor::new(big_ping)).expect_err("oversized ping must fail");
    assert_eq!(err.close_code(), Some(1002));

    // 4. Fragmented control frame (FIN=0) rejected with protocol error (1002)
    let frag_ping = build_client_frame(false, 0, 0x9, true, b"hi");
    let err = read_ws_frame(&mut Cursor::new(frag_ping)).expect_err("fragmented ping must fail");
    assert_eq!(err.close_code(), Some(1002));

    // 5. 64-bit length with MSB set rejected with protocol error (1002)
    let mut msb_len = vec![0x81, 0x80 | 127];
    msb_len.extend_from_slice(&(1u64 << 63).to_be_bytes());
    msb_len.extend_from_slice(&[0u8; 4]);
    let err = read_ws_frame(&mut Cursor::new(msb_len)).expect_err("MSB len must fail");
    assert_eq!(err.close_code(), Some(1002));

    // 6. Unknown opcode rejected with protocol error (1002)
    let unknown_op = build_client_frame(true, 0, 0x3, true, b"");
    let err = read_ws_frame(&mut Cursor::new(unknown_op)).expect_err("unknown opcode must fail");
    assert_eq!(err.close_code(), Some(1002));

    // 7. Fragmented text reassembly across 3 frames
    let mut stream = Vec::new();
    stream.extend_from_slice(&build_client_frame(false, 0, 0x1, true, b"{\"action\":"));
    stream.extend_from_slice(&build_client_frame(false, 0, 0x0, true, b"\"ref"));
    stream.extend_from_slice(&build_client_frame(true, 0, 0x0, true, b"resh\"}"));
    let msg = read_ws_frame(&mut Cursor::new(stream))
        .expect("fragmented text should decode")
        .expect("frame present");
    assert_eq!(msg, WsFrame::Text(r#"{"action":"refresh"}"#.to_string()));

    // 8. write_ws_close_frame roundtrip
    let mut close_buf = Vec::new();
    write_ws_close_frame(&mut close_buf, 1002, "protocol error").expect("write close");
    let parsed = read_ws_server_frame(&mut Cursor::new(close_buf))
        .expect("decode close")
        .expect("close present");
    assert_eq!(
        parsed,
        WsFrame::Close {
            code: Some(1002),
            reason: "protocol error".to_string(),
        }
    );

    // 9. Verify WsError::Protocol maps to 1002
    assert_eq!(WsError::Protocol("bad").close_code(), Some(1002));
}

#[test]
fn caps_concurrent_websocket_connections_with_503() {
    let mut server = DevToolsWebServer::start(DevToolsWebConfig::default()).expect("start server");
    let port = server.local_port();

    let mut held = Vec::with_capacity(MAX_WS_CONNECTIONS);
    for _ in 0..MAX_WS_CONNECTIONS {
        let (ws, headers) = ws_upgrade_connect(port, Some("http://127.0.0.1"));
        assert!(headers.starts_with("HTTP/1.1 101 Switching Protocols"));
        held.push(ws);
    }

    let overflow = http_exchange(
        port,
        "GET /ws HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n\r\n",
    );
    assert!(
        overflow.starts_with("HTTP/1.1 503 Service Unavailable"),
        "expected 503 on overflow, got: {overflow}"
    );

    drop(held);
    server.stop();
}
