//! Active WHATWG URL conformance tests against shipped Ironside production APIs.

use std::path::PathBuf;

use ironside_core::component::{DropPayload, DroppedFile};
use ironside_core::os_capabilities::OsCapabilityError;
use ironside_platform::desktop_services::deep_link::percent_decode;
use ironside_platform::os_capabilities::deeplink::validate_outbound_url;
use ironside_platform::{
    DeepLinkUri, DragSourcePayload, classify_dropped_text, decode_uri_list,
    encode_drag_source_payload, encode_uri_list, parse_launch_deep_links,
};

#[test]
fn url_active_deep_link_uri_parsing_matrix() {
    struct ValidCase {
        input: &'static str,
        scheme: &'static str,
        host: Option<&'static str>,
        path: &'static str,
        first_query: Option<(&'static str, &'static str)>,
        fragment: Option<&'static str>,
    }

    const VALID: &[ValidCase] = &[
        ValidCase {
            input: "HTTPS://Example.COM/a/b?k=v#frag",
            scheme: "https",
            host: Some("example.com"),
            path: "/a/b",
            first_query: Some(("k", "v")),
            fragment: Some("frag"),
        },
        ValidCase {
            input: "https://user:pass@API.Ironside.RS:8443/v1/items",
            scheme: "https",
            host: Some("api.ironside.rs"),
            path: "/v1/items",
            first_query: None,
            fragment: None,
        },
        ValidCase {
            input: "http://[2001:0db8::1]:8080/status",
            scheme: "http",
            host: Some("[2001:db8::1]"),
            path: "/status",
            first_query: None,
            fragment: None,
        },
        ValidCase {
            input: "ironside://open/doc%201?name=%E4%B8%AD%E6%96%87&flag#sec%201",
            scheme: "ironside",
            host: Some("open"),
            path: "/doc 1",
            first_query: Some(("name", "中文")),
            fragment: Some("sec 1"),
        },
        ValidCase {
            input: "mailto:dev@ironside.rs",
            scheme: "mailto",
            host: None,
            path: "dev@ironside.rs",
            first_query: None,
            fragment: None,
        },
        ValidCase {
            input: "magnet:?xt=urn:btih:abcdef",
            scheme: "magnet",
            host: None,
            path: "",
            first_query: Some(("xt", "urn:btih:abcdef")),
            fragment: None,
        },
        ValidCase {
            input: "file:///tmp/demo.txt",
            scheme: "file",
            host: None,
            path: "/tmp/demo.txt",
            first_query: None,
            fragment: None,
        },
        ValidCase {
            input: "  http://example.com:/  ",
            scheme: "http",
            host: Some("example.com"),
            path: "/",
            first_query: None,
            fragment: None,
        },
    ];

    for case in VALID {
        let parsed = DeepLinkUri::parse(case.input)
            .unwrap_or_else(|err| panic!("expected valid URI `{}`: {err}", case.input));
        assert_eq!(parsed.scheme, case.scheme, "input={}", case.input);
        assert_eq!(parsed.host.as_deref(), case.host, "input={}", case.input);
        assert_eq!(parsed.path, case.path, "input={}", case.input);
        if let Some((k, v)) = case.first_query {
            assert_eq!(parsed.query_param(k), Some(v), "input={}", case.input);
        }
        assert_eq!(
            parsed.fragment.as_deref(),
            case.fragment,
            "input={}",
            case.input
        );
    }

    const INVALID: &[&str] = &[
        "",
        "   ",
        "http://example.com/\x00bad",
        "missing-scheme",
        "1http://example.com/",
        "http://[::1/unclosed",
        "http://example.com:70000/",
        "http://example.com/%2",
        "http://example.com/%ZZ",
    ];
    for raw in INVALID {
        assert!(
            DeepLinkUri::parse(raw).is_err(),
            "expected invalid URI to fail: `{raw}`"
        );
    }

    assert_eq!(
        percent_decode("hello%20%E4%B8%96%E7%95%8C"),
        Ok("hello 世界".into())
    );
    assert!(percent_decode("%2").is_err());
    assert!(percent_decode("%FF%FE").is_err());
}

#[test]
fn url_active_uri_list_and_outbound_url_validation() {
    // RFC 2483 text/uri-list decoding: comments, case-insensitive file://localhost, Windows drives,
    // non-UTF-8 percent-encoded bytes replaced with U+FFFD, and URL fallback.
    let decoded_files = decode_uri_list(
        "# comment\r\nFILE://LOCALHOST/tmp/my%20doc.txt\r\n\
         File://LocalHost/C:/Users/Alice/report%201.txt\n\
         file:///D%3A/work/a.txt\n\
         file:///tmp/bad%FF%FE.bin\n",
        10,
    )
    .expect("expected file drop payload");
    assert_eq!(
        decoded_files,
        DropPayload::Files(vec![
            DroppedFile {
                name: "my doc.txt".into(),
                path: Some(PathBuf::from("/tmp/my doc.txt")),
                size: None,
                handle: 10,
            },
            DroppedFile {
                name: "report 1.txt".into(),
                path: Some(PathBuf::from("C:/Users/Alice/report 1.txt")),
                size: None,
                handle: 11,
            },
            DroppedFile {
                name: "a.txt".into(),
                path: Some(PathBuf::from("D:/work/a.txt")),
                size: None,
                handle: 12,
            },
            DroppedFile {
                name: "bad\u{FFFD}\u{FFFD}.bin".into(),
                path: Some(PathBuf::from("/tmp/bad\u{FFFD}\u{FFFD}.bin")),
                size: None,
                handle: 13,
            },
        ])
    );

    // Outbound Windows + POSIX path encoding roundtrip.
    let encoded = encode_uri_list(&[
        PathBuf::from("/tmp/ironside demo.txt"),
        PathBuf::from(r"C:\foo bar\report #1.pdf"),
    ]);
    assert_eq!(
        encoded,
        "file:///tmp/ironside%20demo.txt\r\nfile:///C:/foo%20bar/report%20%231.pdf\r\n"
    );
    let url_drag =
        encode_drag_source_payload(&DragSourcePayload::Url("https://ironside.rs/dl".into()))
            .expect("valid drag URL");
    assert_eq!(url_drag.mime_type, "text/uri-list");
    assert!(encode_drag_source_payload(&DragSourcePayload::Url("not-a-url".into())).is_err());

    // classify_dropped_text matrix.
    const TEXT_CASES: &[(&str, Option<bool>)] = &[
        ("  https://ironside.rs/a  ", Some(true)),
        ("magnet:?xt=urn:btih:1234", Some(true)),
        ("hello world", Some(false)),
        ("https://a.com https://b.com", Some(false)),
        ("   ", None),
    ];
    for &(raw, is_url) in TEXT_CASES {
        match (classify_dropped_text(raw), is_url) {
            (Some(DropPayload::Url(_)), Some(true))
            | (Some(DropPayload::Text(_)), Some(false))
            | (None, None) => {}
            (other, expected) => panic!("raw={raw:?}: got {other:?}, expected is_url={expected:?}"),
        }
    }

    // Outbound URL validation blocks script/data schemes and allows safe schemes.
    assert!(validate_outbound_url("https://ironside.rs/docs").is_ok());
    assert!(validate_outbound_url("ironside://workspace/open").is_ok());
    for forbidden in [
        "javascript:alert(1)",
        "JAVASCRIPT:void(0)",
        "vbscript:msgbox(1)",
        "data:text/html,hi",
    ] {
        assert_eq!(
            validate_outbound_url(forbidden),
            Err(OsCapabilityError::Denied),
            "forbidden={forbidden}"
        );
    }

    // Launch argument extraction skips Windows drive paths and filters by allowed schemes.
    let argv: Vec<String> = vec![
        r"C:\app\ironside.exe".into(),
        "--flag".into(),
        "IRONSIDE://open/note?id=7".into(),
        "https://ignored.example/".into(),
    ];
    let links = parse_launch_deep_links(&argv, &["ironside"]);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].scheme, "ironside");
    assert_eq!(links[0].query_param("id"), Some("7"));
}
