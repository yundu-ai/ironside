//! WHATWG / W3C Web NFC §5 (`NDEFRecord` / `NDEFMessage`) and §6 (`NDEFReader`)
//! WPT-grade conformance vectors (Option A `#[ignore]` spec-gap matrices).

/// WHATWG Web NFC §5: Built-in record types (TNF 0..=5) and `NDEFMessage` validation.
#[test]
#[ignore = "spec gap: WHATWG Web NFC §5 — NDEFRecord built-in TNF 0..=5 and NDEFMessage validation not yet implemented"]
fn whatwg_5_ndef_record_builtin_types_and_message_validation() {
    // (record_type, parent_type, has_data, expected_tnf_or_err)
    // TNF: 0=Empty, 1=WellKnown, 2=MimeMedia, 3=AbsoluteUri, 4=External, 5=Unknown.
    type Row = (
        &'static str,
        Option<&'static str>,
        bool,
        Result<u8, &'static str>,
    );

    let records: &[Row] = &[
        ("empty", None, false, Ok(0)),
        ("text", None, true, Ok(1)),
        ("url", None, true, Ok(1)),
        ("smart-poster", None, true, Ok(1)),
        ("mime", None, true, Ok(2)),
        ("absolute-url", None, true, Ok(3)),
        ("example.com:sensor", None, true, Ok(4)),
        ("unknown", None, true, Ok(5)),
        (":act", Some("smart-poster"), true, Ok(1)),
        (":meta", Some("example.com:sensor"), true, Ok(1)),
        (":act", None, true, Err("TypeError")), // local type forbidden at top level
        ("", None, false, Err("TypeError")),
        ("binary", None, true, Err("TypeError")),
        ("TEXT", None, true, Err("TypeError")), // built-in keywords are case-sensitive
    ];

    // (label, record_count, smart_poster_url_count, expected)
    type MsgRow = (&'static str, usize, Option<usize>, Result<(), &'static str>);
    let messages: &[MsgRow] = &[
        ("0 records rejected", 0, None, Err("TypeError")),
        ("1 record accepted", 1, None, Ok(())),
        ("3 records accepted", 3, None, Ok(())),
        ("smart-poster 1 url", 1, Some(1), Ok(())),
        ("smart-poster 0 urls", 1, Some(0), Err("TypeError")),
        ("smart-poster 2 urls", 2, Some(2), Err("TypeError")),
    ];

    if let (Some(r), Some(m)) = (records.first(), messages.first()) {
        let _ = (r, m);
        unimplemented!(
            "WHATWG Web NFC §5 built-in types & NDEFMessage: {} + {} vectors",
            records.len(),
            messages.len()
        );
    }
}

/// WHATWG Web NFC §5: External type (`<domain>:<type>`, max 255 bytes) and
/// local type (`:<type>`, valid only inside `smart-poster` or external records).
#[test]
#[ignore = "spec gap: WHATWG Web NFC §5 — external type and local type grammar validation not yet implemented"]
fn whatwg_5_external_and_local_record_type_grammar() {
    // (external_type, expected_valid)
    let external: &[(&str, bool)] = &[
        ("example.com:sensor", true),
        ("sub-1.example-2.org:v1_read.out", true),
        ("example.com:a/b-c_d.e~f", true),
        ("Example.com:sensor", false), // uppercase domain
        ("example.COM:sensor", false), // uppercase TLD
        ("example.com:", false),       // empty type
        (":sensor", false),            // missing domain
        ("-bad.com:foo", false),       // leading hyphen
        ("bad-.com:foo", false),       // trailing hyphen
        ("a..b.com:foo", false),       // empty domain label
        ("example.com:non ascii", false),
        ("example.com:bad\x07", false),
        ("example.com:传感", false),
        ("例子.测试:foo", false),
    ];

    // Max length boundary: 255 ASCII bytes valid, 256 bytes rejected.
    let ext_255 = format!("example.com:{}", "a".repeat(255 - "example.com:".len()));
    let ext_256 = format!("example.com:{}", "a".repeat(256 - "example.com:".len()));
    assert_eq!(ext_255.len(), 255);
    assert_eq!(ext_256.len(), 256);

    // (local_type, parent_record_type, expected_valid)
    let local: &[(&str, Option<&str>, bool)] = &[
        (":act", Some("smart-poster"), true),
        (":custom-1_2.3", Some("example.com:pkg"), true),
        (":act", None, false),              // top-level forbidden
        (":act", Some("text"), false),      // non-container parent forbidden
        (":", Some("smart-poster"), false), // empty local name
        (":bad space", Some("smart-poster"), false),
        (":bad\n", Some("smart-poster"), false),
        (":类型", Some("smart-poster"), false),
        ("act", Some("smart-poster"), false), // missing leading colon
    ];

    if let (Some(e), Some(l)) = (external.first(), local.first()) {
        let _ = (e, l, ext_255.as_str(), ext_256.as_str());
        unimplemented!(
            "WHATWG Web NFC §5 external/local type grammar: {} + {} vectors (+ 255/256 len)",
            external.len(),
            local.len()
        );
    }
}

/// WHATWG Web NFC §5: Record field constraints for `"empty"`, `"text"`,
/// `"mime"`, `"url"`, `"absolute-url"`, and `"unknown"`.
#[test]
#[ignore = "spec gap: WHATWG Web NFC §5 — record field constraints (empty/text/mime/url/absolute-url) not yet implemented"]
fn whatwg_5_record_field_constraints() {
    // (record_type, media_type, encoding, lang, payload, expected)
    #[derive(Debug)]
    struct FieldRow(
        &'static str,
        Option<&'static str>,
        Option<&'static str>,
        Option<&'static str>,
        Option<&'static str>,
        Result<(), &'static str>,
    );

    const OK: Result<(), &str> = Ok(());
    const TE: Result<(), &str> = Err("TypeError");

    let cases: &[FieldRow] = &[
        // "empty": MUST have no data, mediaType, encoding, or lang.
        FieldRow("empty", None, None, None, None, OK),
        FieldRow("empty", None, None, None, Some("x"), TE),
        FieldRow("empty", Some("text/plain"), None, None, None, TE),
        FieldRow("empty", None, Some("utf-8"), None, None, TE),
        FieldRow("empty", None, None, Some("en"), None, TE),
        // "text": utf-8/utf-16/utf-16be/utf-16le + BCP 47 lang; mediaType forbidden.
        FieldRow("text", None, None, None, Some("hello"), OK),
        FieldRow("text", None, Some("utf-8"), Some("zh-CN"), Some("你好"), OK),
        FieldRow("text", None, Some("utf-16"), Some("en"), Some("hi"), OK),
        FieldRow(
            "text",
            None,
            Some("utf-16be"),
            Some("sr-Latn-RS"),
            Some("ok"),
            OK,
        ),
        FieldRow("text", None, Some("utf-16le"), Some("ja"), Some("ok"), OK),
        FieldRow("text", None, Some("latin1"), Some("en"), Some("hi"), TE),
        FieldRow("text", None, Some("utf-32"), Some("en"), Some("hi"), TE),
        FieldRow("text", None, Some("utf-8"), Some("en US"), Some("hi"), TE),
        FieldRow("text", None, Some("utf-8"), Some(""), Some("hi"), TE),
        FieldRow(
            "text",
            Some("text/plain"),
            Some("utf-8"),
            Some("en"),
            Some("hi"),
            TE,
        ),
        // "mime": requires valid mediaType; rejects non-empty encoding or lang.
        FieldRow("mime", Some("application/json"), None, None, Some("{}"), OK),
        FieldRow(
            "mime",
            Some("text/plain;charset=utf-8"),
            None,
            None,
            Some("ok"),
            OK,
        ),
        FieldRow("mime", None, None, None, Some("{}"), TE),
        FieldRow("mime", Some("not-a-mime"), None, None, Some("{}"), TE),
        FieldRow(
            "mime",
            Some("application/json"),
            Some("utf-8"),
            None,
            Some("{}"),
            TE,
        ),
        FieldRow(
            "mime",
            Some("application/json"),
            None,
            Some("en"),
            Some("{}"),
            TE,
        ),
        // "url" & "absolute-url": require valid URL; forbid mediaType/encoding/lang.
        FieldRow("url", None, None, None, Some("https://example.com/tag"), OK),
        FieldRow("url", None, None, None, Some("mailto:nfc@example.com"), OK),
        FieldRow("url", None, None, None, Some("/relative/path"), TE),
        FieldRow("url", None, None, None, Some("not a url"), TE),
        FieldRow(
            "url",
            Some("text/uri-list"),
            None,
            None,
            Some("https://a.test/"),
            TE,
        ),
        FieldRow(
            "absolute-url",
            None,
            None,
            None,
            Some("https://a.test/abs"),
            OK,
        ),
        FieldRow("absolute-url", None, None, None, Some("://bad"), TE),
        FieldRow(
            "absolute-url",
            None,
            None,
            Some("en"),
            Some("https://a.test/"),
            TE,
        ),
        // "unknown": forbids mediaType/encoding/lang.
        FieldRow("unknown", None, None, None, Some("raw"), OK),
        FieldRow(
            "unknown",
            Some("application/octet-stream"),
            None,
            None,
            Some("raw"),
            TE,
        ),
    ];

    if let Some(c) = cases.first() {
        let _ = (c.0, c.1, c.2, c.3, c.4, c.5);
        unimplemented!(
            "WHATWG Web NFC §5 record field constraints: {} vectors",
            cases.len()
        );
    }
}

/// WHATWG Web NFC §6: `NDEFReader` lifecycle (`scan`, `write`, `makeReadOnly`),
/// `AbortSignal` pre-aborted & mid-flight abort, visibility/focus foreground
/// requirement, and `reading` / `readingerror` events.
#[test]
#[ignore = "spec gap: WHATWG Web NFC §6 — NDEFReader lifecycle, AbortSignal, visibility & reading/readingerror events not yet implemented"]
fn whatwg_6_ndef_reader_lifecycle_abort_visibility_and_events() {
    #[derive(Debug, Clone, Copy)]
    enum Abort {
        None,
        PreAborted,
        MidFlight,
    }

    // (op, overwrite, abort, foreground_visible, tag_read_only, tag_non_empty, expected_err)
    #[derive(Debug)]
    struct Op(
        &'static str,
        bool,
        Abort,
        bool,
        bool,
        bool,
        Option<&'static str>,
    );

    const ABORT: Option<&str> = Some("AbortError");
    const DENIED: Option<&str> = Some("NotAllowedError");
    const UNSUP: Option<&str> = Some("NotSupportedError");

    let ops: &[Op] = &[
        // scan({ signal })
        Op("scan", true, Abort::None, true, false, false, None),
        Op("scan", true, Abort::PreAborted, true, false, false, ABORT),
        Op("scan", true, Abort::MidFlight, true, false, false, ABORT),
        Op("scan", true, Abort::None, false, false, false, DENIED),
        // write(message, { overwrite, signal })
        Op("write", true, Abort::None, true, false, true, None),
        Op("write", false, Abort::None, true, false, false, None),
        Op("write", false, Abort::None, true, false, true, DENIED),
        Op("write", true, Abort::PreAborted, true, false, false, ABORT),
        Op("write", true, Abort::MidFlight, true, false, false, ABORT),
        Op("write", true, Abort::None, true, true, true, UNSUP),
        Op("write", true, Abort::None, false, false, false, DENIED),
        // makeReadOnly({ signal })
        Op("makeReadOnly", true, Abort::None, true, false, true, None),
        Op(
            "makeReadOnly",
            true,
            Abort::PreAborted,
            true,
            false,
            true,
            ABORT,
        ),
        Op(
            "makeReadOnly",
            true,
            Abort::MidFlight,
            true,
            false,
            true,
            ABORT,
        ),
        Op(
            "makeReadOnly",
            true,
            Abort::None,
            false,
            false,
            true,
            DENIED,
        ),
        Op("makeReadOnly", true, Abort::None, true, true, true, UNSUP),
    ];

    // (document_visible, has_focus, ndef_decodable, expected_event)
    let events: &[(bool, bool, bool, Option<&str>)] = &[
        (true, true, true, Some("reading")),
        (true, true, false, Some("readingerror")),
        (false, false, true, None),  // hidden tab pauses reading dispatch
        (false, false, false, None), // hidden tab pauses readingerror dispatch
        (true, false, true, None),   // unfocused browsing context suppresses dispatch
    ];

    if let (Some(o), Some(e)) = (ops.first(), events.first()) {
        let _ = (o.0, o.1, o.2, o.3, o.4, o.5, o.6, e);
        unimplemented!(
            "WHATWG Web NFC §6 NDEFReader lifecycle & events: {} + {} vectors",
            ops.len(),
            events.len()
        );
    }
}
