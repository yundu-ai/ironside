//! WHATWG MIME Sniffing §3 (`#binary-data-byte`) & §4.4–§4.5 (`#parse-a-mime-type`,
//! `#serialize-a-mime-type`) WPT-grade conformance test vectors.

/// WHATWG MIME Sniffing §4.4 `#parse-a-mime-type`: HTTP whitespace (`0x09`/`0x0A`/`0x0D`/`0x20`)
/// and HTTP token code point boundary vectors.
#[test]
#[ignore = "spec gap: WHATWG MIME Sniffing §4.4 — parse_mime_type HTTP whitespace & token boundaries not yet implemented"]
fn mimesniff_4_4_parse_whitespace_and_token_boundaries() {
    #[derive(Debug)]
    struct TokenBoundaryCase {
        label: &'static str,
        input: &'static str,
        expected_essence: Option<&'static str>,
    }

    const fn tc(
        label: &'static str,
        input: &'static str,
        expected_essence: Option<&'static str>,
    ) -> TokenBoundaryCase {
        TokenBoundaryCase {
            label,
            input,
            expected_essence,
        }
    }

    let cases: &[TokenBoundaryCase] = &[
        tc("minimal lowercase essence", "text/html", Some("text/html")),
        tc("ASCII uppercase normalized", "TEXT/HTML", Some("text/html")),
        tc(
            "leading/trailing HTTP whitespace (HTAB/LF/CR/SP)",
            "\t\n\r text/plain \r\n\t",
            Some("text/plain"),
        ),
        tc(
            "trailing HTTP whitespace before semicolon stripped",
            "text/html \t\r\n;charset=utf-8",
            Some("text/html"),
        ),
        tc(
            "leading VT (0x0B) is NOT HTTP whitespace",
            "\x0Btext/html",
            None,
        ),
        tc(
            "leading FF (0x0C) is NOT HTTP whitespace",
            "\x0Ctext/html",
            None,
        ),
        tc(
            "trailing VT (0x0B) is NOT HTTP whitespace",
            "text/html\x0B",
            None,
        ),
        tc(
            "leading NBSP (U+00A0) is NOT HTTP whitespace",
            "\u{00A0}text/html",
            None,
        ),
        tc(
            "all valid HTTP token punctuation symbols",
            "!#$%&'*+-.^_`|~/0123456789AZaz",
            Some("!#$%&'*+-.^_`|~/0123456789azaz"),
        ),
        tc(
            "structured syntax suffix +json with vendor prefix",
            "application/vnd.api+json",
            Some("application/vnd.api+json"),
        ),
        tc("missing slash rejected", "text", None),
        tc("empty type rejected", "/html", None),
        tc("empty subtype rejected", "text/", None),
        tc("whitespace-only subtype rejected", "text/ \t;a=b", None),
        tc("space inside type rejected", "te xt/html", None),
        tc("space inside subtype rejected", "text/ht ml", None),
        tc("extra slash in subtype rejected", "text/html/extra", None),
        tc("paren delimiter in type rejected", "text(a)/html", None),
        tc("angle bracket in subtype rejected", "text/<html", None),
        tc("at-sign in subtype rejected", "text/a@b", None),
        tc("comma in subtype rejected", "text/a,b", None),
        tc("colon in type rejected", "te:xt/html", None),
        tc("backslash in subtype rejected", "text/a\\b", None),
        tc("quote in subtype rejected", "text/a\"b", None),
        tc("square bracket in subtype rejected", "text/a[b]", None),
        tc("question mark in subtype rejected", "text/a?b", None),
        tc("equals in subtype rejected", "text/a=b", None),
        tc("curly brace in subtype rejected", "text/a{b}", None),
        tc("DEL (0x7F) in subtype rejected", "text/html\x7F", None),
        tc("NUL (0x00) in type rejected", "te\x00xt/html", None),
        tc(
            "non-ASCII code point in subtype rejected",
            "text/café",
            None,
        ),
    ];

    if let Some(case) = cases.first() {
        let _ = (case.label, case.input, case.expected_essence);
        unimplemented!(
            "WHATWG §4.4 parse_mime_type token boundary: {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG MIME Sniffing §4.4 `#parse-a-mime-type`: parameter parsing, unclosed quotes,
/// trailing backslash escapes, duplicate keys (first wins), and empty value handling.
#[test]
#[ignore = "spec gap: WHATWG MIME Sniffing §4.4 — parse_mime_type parameter & quoted-string rules not yet implemented"]
fn mimesniff_4_4_parse_parameters_quoting_and_escapes() {
    #[derive(Debug)]
    struct ParamParseCase {
        label: &'static str,
        input: &'static str,
        expected_essence: &'static str,
        expected_params: &'static [(&'static str, &'static str)],
    }

    const fn pc(
        label: &'static str,
        input: &'static str,
        expected_essence: &'static str,
        expected_params: &'static [(&'static str, &'static str)],
    ) -> ParamParseCase {
        ParamParseCase {
            label,
            input,
            expected_essence,
            expected_params,
        }
    }

    let cases: &[ParamParseCase] = &[
        pc(
            "quoted value preserves case while param name lowercased",
            "  Text/HTML ; Charset=\"UTF-8\" ",
            "text/html",
            &[("charset", "UTF-8")],
        ),
        pc(
            "duplicate parameter name keeps first value",
            "text/plain; charset=utf-8; charset=latin1",
            "text/plain",
            &[("charset", "utf-8")],
        ),
        pc(
            "case-insensitive duplicate key keeps first value",
            "text/plain; Charset=UTF-8; CHARSET=iso-8859-1",
            "text/plain",
            &[("charset", "UTF-8")],
        ),
        pc(
            "escaped quote and escaped backslash inside quoted string",
            "text/plain; foo=\"a\\\"b\\\\c\"",
            "text/plain",
            &[("foo", "a\"b\\c")],
        ),
        pc(
            "unclosed quoted string yields remaining text",
            "text/plain; a=\"unclosed value",
            "text/plain",
            &[("a", "unclosed value")],
        ),
        pc(
            "trailing lone backslash in unclosed quoted string yields literal backslash",
            "text/plain; a=\"trailing\\",
            "text/plain",
            &[("a", "trailing\\")],
        ),
        pc(
            "escaped arbitrary ASCII char inside quoted string",
            "text/plain; a=\"\\x\\y\"",
            "text/plain",
            &[("a", "xy")],
        ),
        pc(
            "semicolon inside quoted string does not split parameter",
            "text/plain; a=\"x;y=z\"; b=2",
            "text/plain",
            &[("a", "x;y=z"), ("b", "2")],
        ),
        pc(
            "garbage after closing quote ignored up to next semicolon",
            "text/plain; a=\"val\"trailing-junk; b=ok",
            "text/plain",
            &[("a", "val"), ("b", "ok")],
        ),
        pc(
            "unquoted empty parameter value dropped",
            "text/plain; empty=",
            "text/plain",
            &[],
        ),
        pc(
            "unquoted whitespace-only parameter value dropped",
            "text/plain; blank= \t\r\n ; valid=1",
            "text/plain",
            &[("valid", "1")],
        ),
        pc(
            "quoted empty string parameter value preserved",
            "text/plain; empty=\"\"",
            "text/plain",
            &[("empty", "")],
        ),
        pc(
            "empty parameter name dropped while subsequent valid param kept",
            "text/plain; =empty-name; valid=ok",
            "text/plain",
            &[("valid", "ok")],
        ),
        pc(
            "parameter without equals sign dropped",
            "text/plain; baretoken; valid=ok",
            "text/plain",
            &[("valid", "ok")],
        ),
        pc(
            "invalid token char in parameter name drops only that param",
            "text/plain; bad name=1; good=2",
            "text/plain",
            &[("good", "2")],
        ),
        pc(
            "invalid quoted-string char (0x00 NUL) drops only that param",
            "text/plain; bad=\"a\x00b\"; good=2",
            "text/plain",
            &[("good", "2")],
        ),
        pc(
            "invalid quoted-string char (0x7F DEL) drops only that param",
            "text/plain; bad=\"a\x7Fb\"; good=2",
            "text/plain",
            &[("good", "2")],
        ),
        pc(
            "unquoted value trims trailing HTTP whitespace only",
            "text/plain; a=hello \t ; b=world",
            "text/plain",
            &[("a", "hello"), ("b", "world")],
        ),
    ];

    if let Some(case) = cases.first() {
        let _ = (
            case.label,
            case.input,
            case.expected_essence,
            case.expected_params,
        );
        unimplemented!(
            "WHATWG §4.4 parse_mime_type parameter rule: {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG MIME Sniffing §4.5 `#serialize-a-mime-type`: canonical serialization and
/// parse-serialize roundtrip vectors.
#[test]
#[ignore = "spec gap: WHATWG MIME Sniffing §4.5 — serialize_mime_type roundtrip not yet implemented"]
fn mimesniff_4_5_serialize_roundtrip_vectors() {
    #[derive(Debug)]
    struct SerializeCase {
        label: &'static str,
        input: &'static str,
        expected_serialized: &'static str,
    }

    const fn sc(
        label: &'static str,
        input: &'static str,
        expected_serialized: &'static str,
    ) -> SerializeCase {
        SerializeCase {
            label,
            input,
            expected_serialized,
        }
    }

    let cases: &[SerializeCase] = &[
        sc("essence only normalized", "  Text/HTML  ", "text/html"),
        sc(
            "pure HTTP token param serialized unquoted",
            "text/plain; charset=\"utf-8\"",
            "text/plain;charset=utf-8",
        ),
        sc(
            "param value containing space requires quoting",
            "text/plain; a=\"hello world\"",
            "text/plain;a=\"hello world\"",
        ),
        sc(
            "param value containing quotes and backslashes escaped",
            "text/plain; a=\"x\\\"y\\\\z\"",
            "text/plain;a=\"x\\\"y\\\\z\"",
        ),
        sc(
            "empty quoted param value serialized as empty quotes",
            "text/plain; a=\"\"",
            "text/plain;a=\"\"",
        ),
        sc(
            "param value containing semicolon requires quoting",
            "text/plain; a=\"1;2\"",
            "text/plain;a=\"1;2\"",
        ),
        sc(
            "multiple params preserve insertion order without extra spaces",
            "application/json ; charset=utf-8 ; profile=\"https://example.com/p\"",
            "application/json;charset=utf-8;profile=\"https://example.com/p\"",
        ),
        sc(
            "dropped invalid/duplicate params omitted from serialization",
            "text/plain; a=1; a=2; empty=; =noname; b=3",
            "text/plain;a=1;b=3",
        ),
    ];

    if let Some(case) = cases.first() {
        let _ = (case.label, case.input, case.expected_serialized);
        unimplemented!(
            "WHATWG §4.5 serialize_mime_type roundtrip: {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG MIME Sniffing §3 `#binary-data-byte`: complete 256-byte (`0x00..=0xFF`)
/// normative truth table.
#[test]
#[ignore = "spec gap: WHATWG MIME Sniffing §3 — binary_data_byte 256-byte classifier not yet implemented"]
fn mimesniff_3_binary_data_byte_full_256_table() {
    #[derive(Debug)]
    struct BinaryByteCase {
        byte: u8,
        expected_binary: bool,
    }

    // Normative §3: 0x00..=0x08, 0x0B, 0x0E..=0x1A, 0x1C..=0x1F are binary (27 bytes).
    // 0x09 (HTAB), 0x0A (LF), 0x0C (FF), 0x0D (CR), 0x1B (ESC), 0x20..=0xFF (incl. 0x7F) are NOT.
    let cases: Vec<BinaryByteCase> = (0u8..=0xFF)
        .map(|byte| BinaryByteCase {
            byte,
            expected_binary: matches!(byte, 0x00..=0x08 | 0x0B | 0x0E..=0x1A | 0x1C..=0x1F),
        })
        .collect();

    assert_eq!(cases.len(), 256);
    assert_eq!(cases.iter().filter(|c| c.expected_binary).count(), 27);

    if let Some(case) = cases.first() {
        let _ = (case.byte, case.expected_binary);
        unimplemented!(
            "WHATWG §3 is_binary_data_byte full table: {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG MIME Sniffing §3 UTF-8 multibyte sequences and text-vs-binary byte stream vectors.
#[test]
#[ignore = "spec gap: WHATWG MIME Sniffing §3 — UTF-8 multibyte & binary stream classification not yet implemented"]
fn mimesniff_3_utf8_multibyte_and_binary_stream_vectors() {
    #[derive(Debug)]
    struct StreamBinaryCase {
        label: &'static str,
        bytes: &'static [u8],
        contains_binary_data_byte: bool,
    }

    const fn sb(
        label: &'static str,
        bytes: &'static [u8],
        contains_binary_data_byte: bool,
    ) -> StreamBinaryCase {
        StreamBinaryCase {
            label,
            bytes,
            contains_binary_data_byte,
        }
    }

    let cases: &[StreamBinaryCase] = &[
        sb("empty stream has no binary data bytes", b"", false),
        sb(
            "ASCII with HTAB/LF/FF/CR whitespace",
            b"hello\t\n\x0C\rworld",
            false,
        ),
        sb(
            "ISO-2022 ESC (0x1B) sequence is NOT binary",
            b"\x1B$B$3$s$K$A$O\x1B(B",
            false,
        ),
        sb(
            "DEL (0x7F) is NOT a binary data byte in §3",
            b"abc\x7Fdef",
            false,
        ),
        sb(
            "UTF-8 2-byte sequence (U+00E9 'é')",
            "café".as_bytes(),
            false,
        ),
        sb(
            "UTF-8 3-byte CJK sequence ('中文')",
            "中文测试".as_bytes(),
            false,
        ),
        sb(
            "UTF-8 4-byte emoji sequence (U+1F600)",
            "hi 😀".as_bytes(),
            false,
        ),
        sb(
            "UTF-8 BOM followed by multibyte text",
            b"\xEF\xBB\xBF\xE4\xB8\xAD\xE6\x96\x87",
            false,
        ),
        sb(
            "high-byte Latin-1 sequence (0x80..=0xFF) has no §3 binary bytes",
            &[0x80, 0xA0, 0xC0, 0xFE, 0xFF],
            false,
        ),
        sb(
            "UTF-8 text with embedded NUL (0x00) is binary",
            b"\xE4\xB8\xAD\x00\xE6\x96\x87",
            true,
        ),
        sb("text with VT (0x0B) is binary", b"line1\x0Bline2", true),
        sb("text with SUB (0x1A) is binary", b"eof\x1A", true),
        sb("text with US (0x1F) is binary", b"rec\x1Fsep", true),
    ];

    if let Some(case) = cases.first() {
        let _ = (case.label, case.bytes, case.contains_binary_data_byte);
        unimplemented!(
            "WHATWG §3 stream binary classification: {case:?} [{} vectors]",
            cases.len()
        );
    }
}
