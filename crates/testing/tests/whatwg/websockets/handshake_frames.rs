//! RFC 6455 §4 / §5 / §7.4 & RFC 7692 wire-protocol WPT-grade conformance vectors
//! (Option A `#[ignore]` spec-gap matrices).

/// RFC 6455 §4.1 / §4.2.2: `Sec-WebSocket-Accept` SHA-1 + Base64 derivation and
/// opening handshake header validation vectors.
#[test]
#[ignore = "spec gap: WHATWG WebSockets §2 / RFC 6455 §4 — standalone client/server opening handshake & Sec-WebSocket-Accept validator not yet exposed"]
fn rfc6455_4_opening_handshake_accept_and_headers() {
    #[derive(Debug)]
    struct AcceptVec(&'static str, &'static str, Option<&'static str>);

    #[derive(Debug)]
    struct HeaderCase(&'static str, &'static str, &'static str, u16);

    let accept_vectors: &[AcceptVec] = &[
        AcceptVec(
            "RFC 6455 §1.3 normative example",
            "dGhlIHNhbXBsZSBub25jZQ==",
            Some("s3pPLMBiTxaQ9kYGzzhZRbK+xOo="),
        ),
        AcceptVec(
            "RFC 6455 §4.2.2 normative example",
            "x3JJHMbDL1EzLkh9GBhXDw==",
            Some("HSmrc0sMlYUkAGmm5OPpG2HaGWk="),
        ),
        AcceptVec(
            "all-zero 16-byte nonce",
            "AAAAAAAAAAAAAAAAAAAAAA==",
            Some("ICX+Yqv66kxgM0FcWaLWlFLwTAI="),
        ),
        AcceptVec(
            "all-0xFF 16-byte nonce",
            "/////////////////////w==",
            Some("XXpj4jYzLM2yUE0C7TIgMwTQh2g="),
        ),
        AcceptVec(
            "sequential 1..=16 nonce",
            "AQIDBAUGBwgJCgsMDQ4PEA==",
            Some("C/0nmHhBztSRGR1CwL6Tf4ZjwpY="),
        ),
        AcceptVec("too-short 12-byte decoded key", "AQIDBAUGBwgJCgsM", None),
        AcceptVec(
            "non-canonical trailing bits",
            "dGhlIHNhbXBsZSBub25jZR==",
            None,
        ),
        AcceptVec("invalid base64 alphabet", "!!!!IHNhbXBsZSBub25jZQ==", None),
    ];

    let header_cases: &[HeaderCase] = &[
        HeaderCase(
            "canonical HTTP/1.1 upgrade",
            "GET /ws HTTP/1.1",
            "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\n",
            101,
        ),
        HeaderCase(
            "case-insensitive Upgrade + multi-token Connection",
            "GET /ws HTTP/1.1",
            "Upgrade: WebSocket\r\nConnection: keep-alive, upgrade\r\nSec-WebSocket-Version: 13\r\n",
            101,
        ),
        HeaderCase(
            "unsupported Sec-WebSocket-Version 8 -> 426",
            "GET /ws HTTP/1.1",
            "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 8\r\n",
            426,
        ),
        HeaderCase(
            "missing Sec-WebSocket-Version -> 400",
            "GET /ws HTTP/1.1",
            "Upgrade: websocket\r\nConnection: Upgrade\r\n",
            400,
        ),
        HeaderCase(
            "missing Upgrade header -> 400",
            "GET /ws HTTP/1.1",
            "Connection: Upgrade\r\nSec-WebSocket-Version: 13\r\n",
            400,
        ),
        HeaderCase(
            "Connection without Upgrade token -> 400",
            "GET /ws HTTP/1.1",
            "Upgrade: websocket\r\nConnection: keep-alive\r\nSec-WebSocket-Version: 13\r\n",
            400,
        ),
        HeaderCase(
            "HTTP/1.0 request rejected -> 400",
            "GET /ws HTTP/1.0",
            "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\n",
            400,
        ),
        HeaderCase(
            "non-GET method POST rejected -> 405",
            "POST /ws HTTP/1.1",
            "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\n",
            405,
        ),
    ];

    if let (Some(a), Some(h)) = (accept_vectors.first(), header_cases.first()) {
        let _ = (a.0, a.1, a.2);
        let _ = (h.0, h.1, h.2, h.3);
        unimplemented!(
            "RFC 6455 §4 opening handshake: {} accept vectors + {} header cases",
            accept_vectors.len(),
            header_cases.len()
        );
    }
}

/// RFC 6455 §4.1 / RFC 7692: `Sec-WebSocket-Extensions` (`permessage-deflate`) negotiation.
#[test]
#[ignore = "spec gap: WHATWG WebSockets §2 / RFC 7692 — permessage-deflate extension negotiation not yet implemented"]
fn rfc6455_4_extension_negotiation_permessage_deflate() {
    #[derive(Debug)]
    struct ExtCase(&'static str, &'static str, Option<&'static str>, bool);

    let cases: &[ExtCase] = &[
        ExtCase(
            "basic permessage-deflate accepted",
            "permessage-deflate",
            Some("permessage-deflate"),
            true,
        ),
        ExtCase(
            "client & server no_context_takeover + max_window_bits=15",
            "permessage-deflate; client_no_context_takeover; client_max_window_bits",
            Some("permessage-deflate; server_no_context_takeover; client_max_window_bits=15"),
            true,
        ),
        ExtCase(
            "valid minimum client_max_window_bits=8",
            "permessage-deflate; client_max_window_bits",
            Some("permessage-deflate; client_max_window_bits=8"),
            true,
        ),
        ExtCase(
            "out-of-range client_max_window_bits=7 fails",
            "permessage-deflate; client_max_window_bits",
            Some("permessage-deflate; client_max_window_bits=7"),
            false,
        ),
        ExtCase(
            "out-of-range server_max_window_bits=16 fails",
            "permessage-deflate",
            Some("permessage-deflate; server_max_window_bits=16"),
            false,
        ),
        ExtCase(
            "duplicate extension parameter fails",
            "permessage-deflate",
            Some("permessage-deflate; server_no_context_takeover; server_no_context_takeover"),
            false,
        ),
        ExtCase(
            "unrequested extension returned by server fails",
            "",
            Some("permessage-deflate"),
            false,
        ),
        ExtCase(
            "server declines extension offer cleanly",
            "permessage-deflate; client_max_window_bits",
            None,
            true,
        ),
    ];

    if let Some(c) = cases.first() {
        let _ = (c.0, c.1, c.2, c.3);
        unimplemented!(
            "RFC 7692 permessage-deflate negotiation: {} vectors",
            cases.len()
        );
    }
}

/// RFC 6455 §5.2: All 16 opcodes (`0x0..=0xF`) and RSV1–RSV3 bit enforcement.
#[test]
#[ignore = "spec gap: WHATWG WebSockets §2 / RFC 6455 §5.2 — full opcode & RSV1-RSV3 frame validator not yet exposed"]
fn rfc6455_5_opcodes_and_rsv_bits_wire_matrix() {
    #[derive(Debug)]
    struct OpcodeRsv(&'static str, u8, bool, Option<u16>);

    let cases: &[OpcodeRsv] = &[
        OpcodeRsv("0x0 continuation (FIN=1)", 0x80, false, None),
        OpcodeRsv("0x1 text (FIN=1)", 0x81, false, None),
        OpcodeRsv("0x2 binary (FIN=1)", 0x82, false, None),
        OpcodeRsv("0x3 reserved non-control -> 1002", 0x83, false, Some(1002)),
        OpcodeRsv("0x4 reserved non-control -> 1002", 0x84, false, Some(1002)),
        OpcodeRsv("0x5 reserved non-control -> 1002", 0x85, false, Some(1002)),
        OpcodeRsv("0x6 reserved non-control -> 1002", 0x86, false, Some(1002)),
        OpcodeRsv("0x7 reserved non-control -> 1002", 0x87, false, Some(1002)),
        OpcodeRsv("0x8 close (FIN=1)", 0x88, false, None),
        OpcodeRsv("0x9 ping (FIN=1)", 0x89, false, None),
        OpcodeRsv("0xA pong (FIN=1)", 0x8A, false, None),
        OpcodeRsv("0xB reserved control -> 1002", 0x8B, false, Some(1002)),
        OpcodeRsv("0xC reserved control -> 1002", 0x8C, false, Some(1002)),
        OpcodeRsv("0xD reserved control -> 1002", 0x8D, false, Some(1002)),
        OpcodeRsv("0xE reserved control -> 1002", 0x8E, false, Some(1002)),
        OpcodeRsv("0xF reserved control -> 1002", 0x8F, false, Some(1002)),
        OpcodeRsv(
            "RSV1 set without extension -> 1002",
            0xC1,
            false,
            Some(1002),
        ),
        OpcodeRsv(
            "RSV2 set without extension -> 1002",
            0xA1,
            false,
            Some(1002),
        ),
        OpcodeRsv(
            "RSV3 set without extension -> 1002",
            0x91,
            false,
            Some(1002),
        ),
        OpcodeRsv(
            "RSV1 allowed on Text when permessage-deflate active",
            0xC1,
            true,
            None,
        ),
        OpcodeRsv(
            "RSV1 forbidden on Ping even with permessage-deflate -> 1002",
            0xC9,
            true,
            Some(1002),
        ),
    ];

    if let Some(c) = cases.first() {
        let _ = (c.0, c.1, c.2, c.3);
        unimplemented!("RFC 6455 §5.2 opcode & RSV matrix: {} vectors", cases.len());
    }
}

/// RFC 6455 §5.1–§5.5: Payload length encoding (7/16/64-bit, MSB=0, minimal length),
/// masking directionality, and control frame FIN/length rules.
#[test]
#[ignore = "spec gap: WHATWG WebSockets §2 / RFC 6455 §5 — wire length, masking & control-frame parser matrix not yet exposed"]
fn rfc6455_5_payload_length_masking_and_control_limits() {
    #[derive(Debug)]
    struct WireCase(&'static str, bool, &'static [u8], Option<u64>, Option<u16>);

    let cases: &[WireCase] = &[
        WireCase(
            "7-bit length 0 (server->client unmasked)",
            false,
            &[0x81, 0x00],
            Some(0),
            None,
        ),
        WireCase(
            "7-bit max length 125 (server->client unmasked)",
            false,
            &[0x82, 0x7D],
            Some(125),
            None,
        ),
        WireCase(
            "16-bit extended min length 126",
            false,
            &[0x82, 126, 0x00, 126],
            Some(126),
            None,
        ),
        WireCase(
            "16-bit extended max length 65535",
            false,
            &[0x82, 126, 0xFF, 0xFF],
            Some(65_535),
            None,
        ),
        WireCase(
            "64-bit extended min length 65536 (MSB=0)",
            false,
            &[0x82, 127, 0, 0, 0, 0, 0, 1, 0, 0],
            Some(65_536),
            None,
        ),
        WireCase(
            "64-bit MSB=1 rejected -> 1002",
            false,
            &[0x82, 127, 0x80, 0, 0, 0, 0, 0, 0, 0],
            None,
            Some(1002),
        ),
        WireCase(
            "non-minimal 16-bit encoding of length 125 -> 1002",
            false,
            &[0x82, 126, 0x00, 125],
            None,
            Some(1002),
        ),
        WireCase(
            "non-minimal 64-bit encoding of length 65535 -> 1002",
            false,
            &[0x82, 127, 0, 0, 0, 0, 0, 0, 0xFF, 0xFF],
            None,
            Some(1002),
        ),
        WireCase(
            "client->server unmasked frame -> 1002",
            true,
            &[0x81, 0x05],
            None,
            Some(1002),
        ),
        WireCase(
            "server->client masked frame -> 1002",
            false,
            &[0x81, 0x85, 0x37, 0xFA, 0x21, 0x3D],
            None,
            Some(1002),
        ),
        WireCase(
            "RFC 6455 §5.7 masked 'Hello' XOR vector",
            true,
            &[
                0x81, 0x85, 0x37, 0xFA, 0x21, 0x3D, 0x7F, 0x9F, 0x4D, 0x51, 0x58,
            ],
            Some(5),
            None,
        ),
        WireCase(
            "control frame Ping payload 125 bytes allowed",
            false,
            &[0x89, 125],
            Some(125),
            None,
        ),
        WireCase(
            "control frame Ping payload 126 bytes rejected -> 1002",
            false,
            &[0x89, 126, 0x00, 126],
            None,
            Some(1002),
        ),
        WireCase(
            "fragmented Pong control frame (FIN=0) -> 1002",
            false,
            &[0x0A, 0x00],
            None,
            Some(1002),
        ),
    ];

    if let Some(c) = cases.first() {
        let _ = (c.0, c.1, c.2, c.3, c.4);
        unimplemented!("RFC 6455 §5 wire frame rules: {} vectors", cases.len());
    }
}

/// RFC 6455 §5.6 & §7.4: Fragmentation interleaving, UTF-8 validation, and Close status codes.
#[test]
#[ignore = "spec gap: WHATWG WebSockets §2 / RFC 6455 §5.6 & §7.4 — fragmentation interleaving, UTF-8 & close code validator not yet exposed"]
fn rfc6455_5_6_and_7_4_fragmentation_utf8_and_close_codes() {
    #[derive(Debug)]
    struct FragCase(
        &'static str,
        &'static [(bool, u8, &'static [u8])],
        Option<u16>,
    );

    #[derive(Debug)]
    struct ClosePayload(&'static str, &'static [u8], Option<u16>);

    let frag_cases: &[FragCase] = &[
        FragCase(
            "Ping interleaved inside fragmented Text message",
            &[
                (false, 0x1, b"hel"),
                (true, 0x9, b"mid-ping"),
                (true, 0x0, b"lo"),
            ],
            None,
        ),
        FragCase(
            "3-byte UTF-8 '€' split across continuation boundary",
            &[(false, 0x1, &[0xE2]), (true, 0x0, &[0x82, 0xAC])],
            None,
        ),
        FragCase(
            "4-byte UTF-8 emoji split 2+2 across fragments",
            &[(false, 0x1, &[0xF0, 0x9F]), (true, 0x0, &[0x98, 0x80])],
            None,
        ),
        FragCase(
            "unexpected Continuation with no open message -> 1002",
            &[(true, 0x0, b"orphan")],
            Some(1002),
        ),
        FragCase(
            "new Text frame started before previous FIN=1 -> 1002",
            &[(false, 0x1, b"a"), (true, 0x1, b"b")],
            Some(1002),
        ),
        FragCase(
            "overlong UTF-8 sequence in Text frame -> 1007",
            &[(true, 0x1, &[0xC0, 0xAF])],
            Some(1007),
        ),
        FragCase(
            "UTF-16 surrogate U+D800 in Text frame -> 1007",
            &[(true, 0x1, &[0xED, 0xA0, 0x80])],
            Some(1007),
        ),
        FragCase(
            "truncated UTF-8 sequence at FIN=1 -> 1007",
            &[(false, 0x1, &[0xE2]), (true, 0x0, &[0x82])],
            Some(1007),
        ),
    ];

    let close_cases: &[ClosePayload] = &[
        ClosePayload("empty Close payload valid", &[], None),
        ClosePayload("1-byte Close payload -> 1002", &[0x03], Some(1002)),
        ClosePayload(
            "1000 Normal Closure + UTF-8 reason valid",
            &[0x03, 0xE8, b'b', b'y', b'e'],
            None,
        ),
        ClosePayload(
            "1000 + invalid UTF-8 reason -> 1007",
            &[0x03, 0xE8, 0xFF, 0xFE],
            Some(1007),
        ),
        ClosePayload("reserved wire code 1004 -> 1002", &[0x03, 0xEC], Some(1002)),
        ClosePayload(
            "reserved wire code 1005 (No Status Rcvd) -> 1002",
            &[0x03, 0xED],
            Some(1002),
        ),
        ClosePayload(
            "reserved wire code 1006 (Abnormal Closure) -> 1002",
            &[0x03, 0xEE],
            Some(1002),
        ),
        ClosePayload(
            "reserved wire code 1015 (TLS Handshake) -> 1002",
            &[0x03, 0xF7],
            Some(1002),
        ),
        ClosePayload(
            "out-of-range wire code 999 -> 1002",
            &[0x03, 0xE7],
            Some(1002),
        ),
        ClosePayload(
            "out-of-range wire code 5000 -> 1002",
            &[0x13, 0x88],
            Some(1002),
        ),
        ClosePayload("private-use wire code 4000 valid", &[0x0F, 0xA0], None),
    ];

    if let (Some(f), Some(c)) = (frag_cases.first(), close_cases.first()) {
        let _ = (f.0, f.1, f.2);
        let _ = (c.0, c.1, c.2);
        unimplemented!(
            "RFC 6455 §5.6 & §7.4: {} fragmentation + {} close payload vectors",
            frag_cases.len(),
            close_cases.len()
        );
    }
}
