//! WHATWG WebSockets §3 client `WebSocket` API WPT-grade conformance vectors
//! (Option A `#[ignore]` spec-gap matrices).

/// WHATWG WebSockets §3.1: Constructor URL parsing, scheme normalization (`http:`->`ws:`,
/// `https:`->`wss:`), fragment rejection, and mixed-content `SecurityError` rules.
#[test]
#[ignore = "spec gap: WHATWG WebSockets §3.1 — WebSocket constructor URL parsing, normalization & mixed-content checks not yet implemented"]
fn whatwg_3_1_constructor_url_parsing_and_normalization() {
    #[derive(Debug)]
    struct UrlCase(
        &'static str,
        &'static str,
        &'static str,
        Result<&'static str, &'static str>,
    );

    let cases: &[UrlCase] = &[
        UrlCase(
            "canonical ws:// URL preserved",
            "ws://example.com/chat",
            "http://example.com/",
            Ok("ws://example.com/chat"),
        ),
        UrlCase(
            "canonical wss:// URL preserved",
            "wss://example.com/chat",
            "https://example.com/",
            Ok("wss://example.com/chat"),
        ),
        UrlCase(
            "http: normalized to ws:",
            "http://example.com/chat",
            "http://example.com/",
            Ok("ws://example.com/chat"),
        ),
        UrlCase(
            "HTTPS: case-insensitively normalized to wss:",
            "HTTPS://EXAMPLE.COM/chat?room=1",
            "https://example.com/",
            Ok("wss://example.com/chat?room=1"),
        ),
        UrlCase(
            "default port 80 stripped for ws:",
            "ws://example.com:80/chat",
            "http://example.com/",
            Ok("ws://example.com/chat"),
        ),
        UrlCase(
            "default port 443 stripped for wss:",
            "wss://example.com:443/chat",
            "https://example.com/",
            Ok("wss://example.com/chat"),
        ),
        UrlCase(
            "non-default port preserved",
            "ws://example.com:8080/chat",
            "http://example.com/",
            Ok("ws://example.com:8080/chat"),
        ),
        UrlCase(
            "relative path resolved against https: base -> wss:",
            "/live",
            "https://example.com/app/index.html",
            Ok("wss://example.com/live"),
        ),
        UrlCase(
            "relative path resolved against http: base -> ws:",
            "stream",
            "http://example.com/dir/page",
            Ok("ws://example.com/dir/stream"),
        ),
        UrlCase(
            "ftp: scheme rejected -> SyntaxError",
            "ftp://example.com/chat",
            "http://example.com/",
            Err("SyntaxError"),
        ),
        UrlCase(
            "file: scheme rejected -> SyntaxError",
            "file:///tmp/ws",
            "http://example.com/",
            Err("SyntaxError"),
        ),
        UrlCase(
            "data: scheme rejected -> SyntaxError",
            "data:text/plain,hello",
            "http://example.com/",
            Err("SyntaxError"),
        ),
        UrlCase(
            "non-empty fragment rejected -> SyntaxError",
            "wss://example.com/chat#frag",
            "https://example.com/",
            Err("SyntaxError"),
        ),
        UrlCase(
            "empty fragment '#' rejected -> SyntaxError",
            "ws://example.com/chat#",
            "http://example.com/",
            Err("SyntaxError"),
        ),
        UrlCase(
            "malformed host/port rejected -> SyntaxError",
            "wss://example.com:99999/chat",
            "https://example.com/",
            Err("SyntaxError"),
        ),
        UrlCase(
            "mixed-content ws: from https: context -> SecurityError",
            "ws://example.com/chat",
            "https://app.example/",
            Err("SecurityError"),
        ),
        UrlCase(
            "mixed-content http: normalized to ws: from https: -> SecurityError",
            "http://example.com/chat",
            "https://app.example/",
            Err("SecurityError"),
        ),
        UrlCase(
            "blocked bad port 25 (SMTP) -> SecurityError",
            "ws://example.com:25/chat",
            "http://example.com/",
            Err("SecurityError"),
        ),
    ];

    if let Some(c) = cases.first() {
        let _ = (c.0, c.1, c.2, c.3);
        unimplemented!(
            "WHATWG §3.1 WebSocket URL constructor matrix: {} vectors",
            cases.len()
        );
    }
}

/// WHATWG WebSockets §3.1: Subprotocol HTTP token grammar, duplicate rejection,
/// and server `Sec-WebSocket-Protocol` selection verification.
#[test]
#[ignore = "spec gap: WHATWG WebSockets §3.1 — subprotocol token validation, deduplication & handshake negotiation not yet implemented"]
fn whatwg_3_1_subprotocol_validation_and_negotiation() {
    #[derive(Debug)]
    struct SubprotoValid(
        &'static str,
        &'static [&'static str],
        Result<&'static [&'static str], &'static str>,
    );

    #[derive(Debug)]
    struct ServerSelect(
        &'static str,
        &'static [&'static str],
        Option<&'static str>,
        Result<&'static str, &'static str>,
    );

    let validation_cases: &[SubprotoValid] = &[
        SubprotoValid("empty protocol list allowed", &[], Ok(&[])),
        SubprotoValid("single valid token", &["chat"], Ok(&["chat"])),
        SubprotoValid(
            "multiple distinct valid HTTP tokens",
            &["chat", "superchat", "v1.0-alpha+meta_!#$%&'*^`|~"],
            Ok(&["chat", "superchat", "v1.0-alpha+meta_!#$%&'*^`|~"]),
        ),
        SubprotoValid(
            "case-sensitive distinct tokens allowed",
            &["chat", "CHAT"],
            Ok(&["chat", "CHAT"]),
        ),
        SubprotoValid(
            "exact duplicate protocol -> SyntaxError",
            &["chat", "chat"],
            Err("SyntaxError"),
        ),
        SubprotoValid(
            "non-adjacent duplicate protocol -> SyntaxError",
            &["a", "b", "a"],
            Err("SyntaxError"),
        ),
        SubprotoValid(
            "empty string protocol -> SyntaxError",
            &[""],
            Err("SyntaxError"),
        ),
        SubprotoValid(
            "space inside protocol -> SyntaxError",
            &["bad proto"],
            Err("SyntaxError"),
        ),
        SubprotoValid(
            "comma separator inside protocol -> SyntaxError",
            &["chat,superchat"],
            Err("SyntaxError"),
        ),
        SubprotoValid(
            "slash HTTP tspecial -> SyntaxError",
            &["chat/v1"],
            Err("SyntaxError"),
        ),
        SubprotoValid(
            "DEL (0x7F) control char -> SyntaxError",
            &["chat\x7F"],
            Err("SyntaxError"),
        ),
        SubprotoValid(
            "non-ASCII code point -> SyntaxError",
            &["café"],
            Err("SyntaxError"),
        ),
    ];

    let selection_cases: &[ServerSelect] = &[
        ServerSelect(
            "server selects offered protocol",
            &["chat", "superchat"],
            Some("superchat"),
            Ok("superchat"),
        ),
        ServerSelect("none offered and none returned -> empty", &[], None, Ok("")),
        ServerSelect(
            "server returns unrequested subprotocol -> fail",
            &["chat"],
            Some("other"),
            Err("FailConnection"),
        ),
        ServerSelect(
            "none offered, server returns one -> fail",
            &[],
            Some("chat"),
            Err("FailConnection"),
        ),
        ServerSelect(
            "offered protocol, server omits header -> fail",
            &["chat"],
            None,
            Err("FailConnection"),
        ),
    ];

    if let (Some(v), Some(s)) = (validation_cases.first(), selection_cases.first()) {
        let _ = (v.0, v.1, v.2);
        let _ = (s.0, s.1, s.2, s.3);
        unimplemented!(
            "WHATWG §3.1 subprotocols: {} validation + {} selection vectors",
            validation_cases.len(),
            selection_cases.len()
        );
    }
}

/// WHATWG WebSockets §3.1: `readyState` constants/transitions, `bufferedAmount` accounting,
/// `binaryType` setter semantics, and `send()` state-dependent behavior.
#[test]
#[ignore = "spec gap: WHATWG WebSockets §3.1 — client readyState, bufferedAmount, binaryType & send() state machine not yet implemented"]
fn whatwg_3_1_ready_state_buffered_amount_binary_type_and_send() {
    #[derive(Debug)]
    struct BinaryTypeCase(&'static str, &'static str, &'static str, &'static str);

    #[derive(Debug)]
    struct SendStateCase(&'static str, u16, usize, Option<&'static str>, usize);

    let ready_state_constants: [(&str, u16); 4] = [
        ("CONNECTING", 0),
        ("OPEN", 1),
        ("CLOSING", 2),
        ("CLOSED", 3),
    ];

    let binary_type_cases: &[BinaryTypeCase] = &[
        BinaryTypeCase(
            "default blob -> arraybuffer",
            "blob",
            "arraybuffer",
            "arraybuffer",
        ),
        BinaryTypeCase("arraybuffer -> blob", "arraybuffer", "blob", "blob"),
        BinaryTypeCase(
            "unknown value ignored (retains blob)",
            "blob",
            "uint8array",
            "blob",
        ),
        BinaryTypeCase(
            "case-sensitive 'ArrayBuffer' ignored",
            "blob",
            "ArrayBuffer",
            "blob",
        ),
        BinaryTypeCase(
            "empty string ignored (retains arraybuffer)",
            "arraybuffer",
            "",
            "arraybuffer",
        ),
    ];

    let send_cases: &[SendStateCase] = &[
        SendStateCase(
            "send() in CONNECTING (0) throws InvalidStateError",
            0,
            5,
            Some("InvalidStateError"),
            0,
        ),
        SendStateCase(
            "send() ASCII text in OPEN (1) adds exact byte count",
            1,
            12,
            None,
            12,
        ),
        SendStateCase(
            "send() multi-byte UTF-8 ('€' x 4 = 12 bytes) in OPEN (1)",
            1,
            "€€€€".len(),
            None,
            12,
        ),
        SendStateCase(
            "send() in CLOSING (2) does not throw, updates bufferedAmount",
            2,
            8,
            None,
            8,
        ),
        SendStateCase(
            "send() in CLOSED (3) does not throw, updates bufferedAmount",
            3,
            4,
            None,
            4,
        ),
    ];

    if let (Some(bt), Some(sc)) = (binary_type_cases.first(), send_cases.first()) {
        let _ = ready_state_constants;
        let _ = (bt.0, bt.1, bt.2, bt.3);
        let _ = (sc.0, sc.1, sc.2, sc.3, sc.4);
        unimplemented!(
            "WHATWG §3.1 state/send: {} constants + {} binaryType + {} send vectors",
            ready_state_constants.len(),
            binary_type_cases.len(),
            send_cases.len()
        );
    }
}

/// WHATWG WebSockets §3.1: `close(code, reason)` valid code range (`1000` or `3000..=4999`)
/// and UTF-8 reason byte-length limit (`<= 123` bytes, including multi-byte boundaries).
#[test]
#[ignore = "spec gap: WHATWG WebSockets §3.1 — client close(code, reason) validation not yet implemented"]
fn whatwg_3_1_close_code_range_and_utf8_reason_limits() {
    #[derive(Debug)]
    struct CloseCall(&'static str, Option<u16>, usize, Option<&'static str>);

    let cases: &[CloseCall] = &[
        CloseCall("omitted code & empty reason valid", None, 0, None),
        CloseCall("code 1000 + empty reason valid", Some(1000), 0, None),
        CloseCall("code 3000 (range lower bound) valid", Some(3000), 0, None),
        CloseCall("code 4999 (range upper bound) valid", Some(4999), 0, None),
        CloseCall(
            "code 999 -> InvalidAccessError",
            Some(999),
            0,
            Some("InvalidAccessError"),
        ),
        CloseCall(
            "code 1001 (Going Away disallowed from JS) -> InvalidAccessError",
            Some(1001),
            0,
            Some("InvalidAccessError"),
        ),
        CloseCall(
            "code 1005 (reserved) -> InvalidAccessError",
            Some(1005),
            0,
            Some("InvalidAccessError"),
        ),
        CloseCall(
            "code 1006 (reserved) -> InvalidAccessError",
            Some(1006),
            0,
            Some("InvalidAccessError"),
        ),
        CloseCall(
            "code 2999 -> InvalidAccessError",
            Some(2999),
            0,
            Some("InvalidAccessError"),
        ),
        CloseCall(
            "code 5000 -> InvalidAccessError",
            Some(5000),
            0,
            Some("InvalidAccessError"),
        ),
        CloseCall(
            "123 ASCII bytes reason (exact max) valid",
            Some(1000),
            123,
            None,
        ),
        CloseCall(
            "124 ASCII bytes reason -> SyntaxError",
            Some(1000),
            124,
            Some("SyntaxError"),
        ),
        CloseCall(
            "41 x 3-byte UTF-8 '€' (123 bytes) valid",
            Some(1000),
            "€".repeat(41).len(),
            None,
        ),
        CloseCall(
            "42 x 3-byte UTF-8 '€' (126 bytes) -> SyntaxError",
            Some(1000),
            "€".repeat(42).len(),
            Some("SyntaxError"),
        ),
        CloseCall(
            "30 x 4-byte emoji + 3 ASCII bytes (123 bytes) valid",
            Some(3000),
            "😀".repeat(30).len() + 3,
            None,
        ),
        CloseCall(
            "31 x 4-byte emoji (124 bytes) -> SyntaxError",
            Some(3000),
            "😀".repeat(31).len(),
            Some("SyntaxError"),
        ),
        CloseCall(
            "invalid code checked before overlong reason -> InvalidAccessError",
            Some(1001),
            124,
            Some("InvalidAccessError"),
        ),
    ];

    if let Some(c) = cases.first() {
        let _ = (c.0, c.1, c.2, c.3);
        unimplemented!("WHATWG §3.1 close() validation: {} vectors", cases.len());
    }
}
