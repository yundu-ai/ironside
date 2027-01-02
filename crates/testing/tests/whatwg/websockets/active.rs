//! Active RFC 6455 WebSocket server conformance tests over real loopback TCP sockets.
//!
//! Drives `ironside_devtools::{DevToolsWebServer, DevToolsWebConfig}` end-to-end:
//! - Loopback bind policy enforcement
//! - RFC 6455 §1.3 / §4.2.2 opening handshake (`Sec-WebSocket-Key` -> `Sec-WebSocket-Accept`)
//! - Handshake rejection matrix (`403` non-loopback Origin, `426` version != 13, `400` bad headers)
//! - Masked client-to-server Ping/Pong, fragmented Text frames, and graceful Close (`1000`)
//! - Protocol error detection and close codes (`1002` unmasked/RSV/fragmented-control/1-byte-close,
//!   `1007` invalid UTF-8)
//! - Server shutdown Close frame (`1001` Going Away)

use std::io::{Read, Write};
use std::net::TcpStream;
use std::time::{Duration, Instant};

use ironside_devtools::{DevToolsWebConfig, DevToolsWebServer};

/// Reads the HTTP/1.1 response header block terminated by `\r\n\r\n` plus any unread prefix bytes.
fn read_http_headers(stream: &mut TcpStream) -> (String, Vec<u8>) {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 512];
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        match stream.read(&mut chunk) {
            Ok(0) => break,
            Ok(n) => {
                buf.extend_from_slice(&chunk[..n]);
                if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                    let header = String::from_utf8_lossy(&buf[..pos + 4]).into_owned();
                    let leftover = buf[pos + 4..].to_vec();
                    return (header, leftover);
                }
            }
            Err(e)
                if matches!(
                    e.kind(),
                    std::io::ErrorKind::WouldBlock
                        | std::io::ErrorKind::TimedOut
                        | std::io::ErrorKind::Interrupted
                ) => {}
            Err(_) => break,
        }
    }
    (String::from_utf8_lossy(&buf).into_owned(), Vec::new())
}

/// Wire helper to encode a single client-to-server RFC 6455 frame for testing the real server.
fn encode_client_frame(fin: bool, opcode: u8, masked: bool, rsv: u8, payload: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(14 + payload.len());
    out.push((if fin { 0x80 } else { 0x00 }) | (rsv & 0x70) | (opcode & 0x0F));
    let mask_bit = if masked { 0x80 } else { 0x00 };
    if payload.len() <= 125 {
        out.push(mask_bit | (payload.len() as u8));
    } else if payload.len() <= u16::MAX as usize {
        out.push(mask_bit | 126);
        out.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    } else {
        out.push(mask_bit | 127);
        out.extend_from_slice(&(payload.len() as u64).to_be_bytes());
    }
    if masked {
        let mask_key = [0x37u8, 0xFA, 0x21, 0x3D];
        out.extend_from_slice(&mask_key);
        for (i, &b) in payload.iter().enumerate() {
            out.push(b ^ mask_key[i % 4]);
        }
    } else {
        out.extend_from_slice(payload);
    }
    out
}

/// Wire helper to read one unmasked server-to-client RFC 6455 frame from `buffered` + `stream`.
fn read_server_frame(stream: &mut TcpStream, buffered: &mut Vec<u8>) -> (bool, u8, Vec<u8>) {
    fn fill_at_least(stream: &mut TcpStream, buf: &mut Vec<u8>, need: usize) {
        let mut tmp = [0u8; 1024];
        let deadline = Instant::now() + Duration::from_secs(3);
        while buf.len() < need && Instant::now() < deadline {
            match stream.read(&mut tmp) {
                Ok(0) => break,
                Ok(n) => buf.extend_from_slice(&tmp[..n]),
                Err(e)
                    if matches!(
                        e.kind(),
                        std::io::ErrorKind::WouldBlock | std::io::ErrorKind::TimedOut
                    ) => {}
                Err(e) => panic!("socket read failed: {e}"),
            }
        }
        assert!(
            buf.len() >= need,
            "timed out waiting for {need} frame bytes (got {})",
            buf.len()
        );
    }

    fill_at_least(stream, buffered, 2);
    let fin = (buffered[0] & 0x80) != 0;
    let opcode = buffered[0] & 0x0F;
    let masked = (buffered[1] & 0x80) != 0;
    assert!(!masked, "RFC 6455 §5.1: server frames MUST be unmasked");
    let len7 = (buffered[1] & 0x7F) as usize;

    let (header_len, payload_len) = if len7 <= 125 {
        (2usize, len7)
    } else if len7 == 126 {
        fill_at_least(stream, buffered, 4);
        let len = u16::from_be_bytes([buffered[2], buffered[3]]) as usize;
        (4usize, len)
    } else {
        fill_at_least(stream, buffered, 10);
        let len = u64::from_be_bytes(buffered[2..10].try_into().unwrap()) as usize;
        (10usize, len)
    };

    fill_at_least(stream, buffered, header_len + payload_len);
    let payload = buffered[header_len..header_len + payload_len].to_vec();
    buffered.drain(..header_len + payload_len);
    (fin, opcode, payload)
}

fn connect_ws(port: u16, extra_headers: &str) -> (TcpStream, String, Vec<u8>) {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).expect("connect loopback ws");
    stream
        .set_read_timeout(Some(Duration::from_millis(200)))
        .expect("read timeout");
    stream
        .set_write_timeout(Some(Duration::from_secs(2)))
        .expect("write timeout");
    let req = format!(
        "GET /ws HTTP/1.1\r\n\
         Host: 127.0.0.1:{port}\r\n\
         {extra_headers}\r\n"
    );
    stream.write_all(req.as_bytes()).expect("write handshake");
    stream.flush().expect("flush handshake");
    let (header, leftover) = read_http_headers(&mut stream);
    (stream, header, leftover)
}

fn open_valid_ws(port: u16) -> (TcpStream, String, Vec<u8>) {
    connect_ws(
        port,
        "Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Version: 13\r\n",
    )
}

fn wait_until_clients(server: &DevToolsWebServer, expected: usize) {
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
        if server.connected_clients() == expected {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(server.connected_clients(), expected);
}

#[test]
fn server_enforces_loopback_only_binding() {
    assert!(
        DevToolsWebServer::start(DevToolsWebConfig {
            bind_addr: "0.0.0.0:0".to_string(),
            preview_uri: None,
        })
        .is_err()
    );
    assert!(
        DevToolsWebServer::start(DevToolsWebConfig {
            bind_addr: "192.0.2.1:9229".to_string(),
            preview_uri: None,
        })
        .is_err()
    );
    assert!(
        DevToolsWebServer::start(DevToolsWebConfig {
            bind_addr: "not-a-socket-addr".to_string(),
            preview_uri: None,
        })
        .is_err()
    );

    let mut server =
        DevToolsWebServer::start(DevToolsWebConfig::default()).expect("loopback bind succeeds");
    assert!(server.url().starts_with("http://127.0.0.1:"));
    assert_ne!(server.local_port(), 0);
    assert_eq!(server.connected_clients(), 0);
    server.stop();
}

#[test]
fn rfc6455_opening_handshake_accept_vector_and_initial_snapshot_frame() {
    let mut server =
        DevToolsWebServer::start(DevToolsWebConfig::default()).expect("start ws server");
    let (mut stream, header, mut buf) = open_valid_ws(server.local_port());

    // RFC 6455 §1.3 normative handshake vector:
    // Sec-WebSocket-Key "dGhlIHNhbXBsZSBub25jZQ==" -> "s3pPLMBiTxaQ9kYGzzhZRbK+xOo="
    assert!(
        header.starts_with("HTTP/1.1 101 Switching Protocols\r\n"),
        "expected 101 handshake, got: {header:?}"
    );
    assert!(header.contains("Upgrade: websocket\r\n"));
    assert!(header.contains("Connection: Upgrade\r\n"));
    assert!(header.contains("Sec-WebSocket-Accept: s3pPLMBiTxaQ9kYGzzhZRbK+xOo=\r\n"));

    wait_until_clients(&server, 1);

    let (fin, opcode, payload) = read_server_frame(&mut stream, &mut buf);
    assert!(fin);
    assert_eq!(opcode, 0x1, "initial frame must be Text (0x1)");
    let parsed: serde_json::Value =
        serde_json::from_slice(&payload).expect("initial push must be valid JSON");
    assert!(parsed["server_revision"].as_u64().unwrap_or(0) >= 1);

    // Send graceful Close (1000) and verify server echoes Close and decrements client count.
    let close_frame = encode_client_frame(true, 0x8, true, 0, &1000u16.to_be_bytes());
    stream.write_all(&close_frame).expect("send close");
    let (_, close_op, close_payload) = read_server_frame(&mut stream, &mut buf);
    assert_eq!(close_op, 0x8);
    assert_eq!(&close_payload[..2], &1000u16.to_be_bytes());

    drop(stream);
    wait_until_clients(&server, 0);
    server.stop();
}

#[test]
fn handshake_rejection_matrix_for_origin_version_and_malformed_headers() {
    let mut server =
        DevToolsWebServer::start(DevToolsWebConfig::default()).expect("start ws server");
    let port = server.local_port();

    // Non-loopback Origin -> 403 Forbidden
    let (_, h_origin, _) = connect_ws(
        port,
        "Origin: https://evil.example\r\n\
         Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Version: 13\r\n",
    );
    assert!(h_origin.starts_with("HTTP/1.1 403 Forbidden\r\n"));

    // Valid loopback Origins (localhost, 127.0.0.1, [::1]) -> 101 Switching Protocols
    for origin in [
        "http://localhost:3000",
        "http://127.0.0.1:9229",
        "http://[::1]:8080",
    ] {
        let (stream, hdr, _) = connect_ws(
            port,
            &format!(
                "Origin: {origin}\r\n\
                 Upgrade: websocket\r\n\
                 Connection: Upgrade\r\n\
                 Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
                 Sec-WebSocket-Version: 13\r\n"
            ),
        );
        assert!(
            hdr.starts_with("HTTP/1.1 101 Switching Protocols\r\n"),
            "loopback origin `{origin}` must be accepted"
        );
        drop(stream);
    }

    // Wrong Sec-WebSocket-Version -> 426 Upgrade Required with Sec-WebSocket-Version: 13
    let (_, h_ver, _) = connect_ws(
        port,
        "Upgrade: websocket\r\n\
         Connection: Upgrade\r\n\
         Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\
         Sec-WebSocket-Version: 8\r\n",
    );
    assert!(h_ver.starts_with("HTTP/1.1 426 Upgrade Required\r\n"));
    assert!(h_ver.contains("Sec-WebSocket-Version: 13\r\n"));

    // Missing Upgrade / Connection / invalid Sec-WebSocket-Key -> 400 Bad Request
    let bad_handshakes = [
        "Connection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n",
        "Upgrade: websocket\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nSec-WebSocket-Version: 13\r\n",
        "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: short==\r\nSec-WebSocket-Version: 13\r\n",
        "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZR==\r\nSec-WebSocket-Version: 13\r\n",
    ];
    for headers in bad_handshakes {
        let (_, resp, _) = connect_ws(port, headers);
        assert!(
            resp.starts_with("HTTP/1.1 400 Bad Request\r\n"),
            "bad handshake must return 400, got: {resp}"
        );
    }

    server.stop();
}

#[test]
fn ping_pong_fragmented_text_and_server_shutdown_close_1001() {
    let mut server =
        DevToolsWebServer::start(DevToolsWebConfig::default()).expect("start ws server");
    let (mut stream, header, mut buf) = open_valid_ws(server.local_port());
    assert!(
        header.starts_with("HTTP/1.1 101 Switching Protocols\r\n"),
        "expected 101 handshake, got: {header:?}"
    );

    // Consume initial snapshot push.
    let (_, op0, _) = read_server_frame(&mut stream, &mut buf);
    assert_eq!(op0, 0x1);

    // Send masked Ping and expect unmasked Pong echoing exact payload.
    let ping = encode_client_frame(true, 0x9, true, 0, b"whatwg-ping");
    stream.write_all(&ping).expect("send ping");
    let (pong_fin, pong_op, pong_data) = read_server_frame(&mut stream, &mut buf);
    assert!(pong_fin);
    assert_eq!(pong_op, 0xA);
    assert_eq!(pong_data, b"whatwg-ping");

    // Send fragmented masked Text frame: {"action": + "refresh"} -> triggers new snapshot frame.
    let frag1 = encode_client_frame(false, 0x1, true, 0, br#"{"action":"#);
    let frag2 = encode_client_frame(true, 0x0, true, 0, br#""refresh"}"#);
    stream.write_all(&frag1).expect("send frag1");
    stream.write_all(&frag2).expect("send frag2");
    let (snap_fin, snap_op, snap_data) = read_server_frame(&mut stream, &mut buf);
    assert!(snap_fin);
    assert_eq!(snap_op, 0x1);
    let parsed: serde_json::Value = serde_json::from_slice(&snap_data).expect("valid json");
    assert!(parsed["server_revision"].as_u64().unwrap_or(0) >= 2);

    // Server stop sends Close 1001 (Going Away) to connected sessions.
    server.stop();
    let (_, close_op, close_payload) = read_server_frame(&mut stream, &mut buf);
    assert_eq!(close_op, 0x8);
    assert_eq!(&close_payload[..2], &1001u16.to_be_bytes());
}

#[test]
fn protocol_violation_frames_trigger_normative_rfc6455_close_codes() {
    let mut server =
        DevToolsWebServer::start(DevToolsWebConfig::default()).expect("start ws server");
    let port = server.local_port();

    let violation_cases: [(&str, Vec<u8>, u16); 5] = [
        ("unmasked client text frame", vec![0x81, 0x00], 1002),
        ("non-zero RSV1 bit", vec![0x81 | 0x40, 0x80], 1002),
        ("fragmented Ping control frame", vec![0x09, 0x80], 1002),
        (
            "1-byte Close frame payload",
            encode_client_frame(true, 0x8, true, 0, &[0x03]),
            1002,
        ),
        (
            "invalid UTF-8 text payload",
            encode_client_frame(true, 0x1, true, 0, &[0xFF, 0xFE]),
            1007,
        ),
    ];

    for (label, bad_frame, expected_code) in violation_cases {
        let (mut stream, header, mut buf) = open_valid_ws(port);
        assert!(
            header.starts_with("HTTP/1.1 101 Switching Protocols\r\n"),
            "expected 101 handshake, got: {header:?}"
        );
        // Drain initial snapshot frame.
        let (_, op0, _) = read_server_frame(&mut stream, &mut buf);
        assert_eq!(op0, 0x1);

        stream.write_all(&bad_frame).expect("send violation frame");
        let (_, close_op, close_payload) = read_server_frame(&mut stream, &mut buf);
        assert_eq!(close_op, 0x8, "{label} must elicit Close frame");
        assert!(
            close_payload.len() >= 2,
            "{label} Close frame must include 2-byte status code"
        );
        let code = u16::from_be_bytes([close_payload[0], close_payload[1]]);
        assert_eq!(
            code, expected_code,
            "{label} must close with RFC 6455 code {expected_code}"
        );
    }

    server.stop();
}
