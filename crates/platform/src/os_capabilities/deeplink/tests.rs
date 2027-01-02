use ironside_core::os_capabilities::{OsCapabilityError, SchemeRegistrationRequest};

use crate::desktop_services::DeepLinkUri;

use super::linux::{encode_portal_open_uri_body, update_mimeapps_list_content};
use super::{
    InboundDeepLinkQueue, deeplink_open_url, deeplink_register_scheme,
    drain_global_inbound_deep_links, extract_deep_link_records, format_deep_link_uri,
    push_inbound_deep_link,
};

#[test]
fn inbound_queue_and_argv_parser_filter_schemes_and_reject_unsafe_uris() {
    let queue = InboundDeepLinkQueue::new();
    let allowed = vec!["ironside".to_string(), "https".to_string()];

    let rec = queue
        .push_raw("ironside://workspace/doc?id=7#sec", &allowed)
        .expect("allowed custom scheme");
    assert_eq!(rec.scheme, "ironside");
    assert!(!rec.is_universal);

    let univ = queue
        .push_raw("https://ironside.dev/open/42", &allowed)
        .expect("allowed universal link");
    assert_eq!(univ.scheme, "https");
    assert!(univ.is_universal);

    assert_eq!(
        queue.push_raw("ftp://disallowed.example/file", &allowed),
        Err(OsCapabilityError::Denied)
    );
    assert_eq!(
        queue.push_raw("javascript:alert(1)", &allowed),
        Err(OsCapabilityError::Denied)
    );
    assert_eq!(
        queue.push_raw("not a valid uri", &allowed),
        Err(OsCapabilityError::InvalidInput)
    );

    assert_eq!(queue.len(), 2);
    let drained = queue.drain();
    assert_eq!(drained.len(), 2);
    assert!(queue.is_empty());

    // Process-wide queue roundtrip filtered by scheme.
    let pushed = push_inbound_deep_link("ironside-test-global://open/1").expect("push global");
    assert_eq!(pushed.scheme, "ironside-test-global");
    let taken = drain_global_inbound_deep_links(&["ironside-test-global"]);
    assert_eq!(taken.len(), 1);
    assert_eq!(taken[0].url, "ironside-test-global://open/1");

    // Launch argv extraction.
    let args = vec![
        "ironside".to_string(),
        "ironside://workspace/item?id=42#top".to_string(),
        "https://example.com/open".to_string(),
        "ftp://ignored.example/file".to_string(),
    ];
    let links = extract_deep_link_records(&args, &["ironside", "https"]);
    assert_eq!(links.len(), 2);
    assert_eq!(links[0].scheme, "ironside");
    assert!(!links[0].is_universal);
    assert_eq!(links[1].scheme, "https");
    assert!(links[1].is_universal);
}

#[test]
fn outbound_url_validation_scheme_registration_and_linux_codecs_work() {
    assert_eq!(
        deeplink_open_url("javascript:alert(1)"),
        Err(OsCapabilityError::Denied)
    );
    assert_eq!(
        deeplink_open_url("data:text/html,hi"),
        Err(OsCapabilityError::Denied)
    );
    assert_eq!(
        deeplink_open_url("not a valid uri"),
        Err(OsCapabilityError::InvalidInput)
    );
    assert_eq!(
        deeplink_register_scheme(&SchemeRegistrationRequest {
            scheme: "".into(),
            display_name: "Ironside".into(),
            bundle_id: None,
        }),
        Err(OsCapabilityError::InvalidInput)
    );
    assert_eq!(
        deeplink_register_scheme(&SchemeRegistrationRequest {
            scheme: "javascript".into(),
            display_name: "Bad".into(),
            bundle_id: None,
        }),
        Err(OsCapabilityError::Denied)
    );

    let body_plain = encode_portal_open_uri_body("", "https://example.com", false);
    let body_ask = encode_portal_open_uri_body("", "https://example.com", true);
    assert!(body_ask.len() > body_plain.len());

    let updated = update_mimeapps_list_content(
        "[Default Applications]\ntext/plain=gedit.desktop\n",
        "ironside",
        "ironside-scheme-ironside.desktop",
    );
    assert!(updated.contains("x-scheme-handler/ironside=ironside-scheme-ironside.desktop"));
    let updated_again =
        update_mimeapps_list_content(&updated, "ironside", "ironside-scheme-ironside-v2.desktop");
    assert!(updated_again.contains("ironside-scheme-ironside-v2.desktop"));
    assert!(!updated_again.contains("ironside-scheme-ironside.desktop"));
}

#[test]
fn format_deep_link_uri_prevents_injection_preserves_empty_values_and_file_triple_slash() {
    // Query parameter injection round-trip: reserved chars in path/query/fragment must stay encoded.
    let crafted = DeepLinkUri {
        scheme: "ironside".into(),
        host: Some("workspace".into()),
        path: "/docs/a?b#c d".into(),
        query: vec![
            (
                "next".into(),
                "https://evil.test?x=1&admin=true#frag 1".into(),
            ),
            ("k&1=2".into(), "v=3&4".into()),
            ("empty".into(), String::new()),
        ],
        fragment: Some("sec#1?a=b c".into()),
    };
    let serialized = format_deep_link_uri(&crafted);
    assert!(
        serialized.contains("/docs/a%3Fb%23c%20d?"),
        "path must percent-encode ?, #, and spaces: {serialized}"
    );
    assert!(
        serialized.contains("&empty=#"),
        "empty query value must preserve `=`: {serialized}"
    );
    let reparsed = DeepLinkUri::parse(&serialized).expect("reparse serialized URI");
    assert_eq!(reparsed, crafted);

    // Inbound queue must also preserve percent-encoding across parse -> format -> reparse.
    let queue = InboundDeepLinkQueue::new();
    let rec = queue
        .push_raw(
            "ironside://open/item?redirect=a%26admin%3D1%23top&empty=",
            &["ironside".into()],
        )
        .expect("enqueue");
    assert_eq!(
        rec.url,
        "ironside://open/item?redirect=a%26admin%3D1%23top&empty="
    );
    let reparsed_rec = DeepLinkUri::parse(&rec.url).expect("reparse record url");
    assert_eq!(reparsed_rec.query.len(), 2);
    assert_eq!(reparsed_rec.query_param("redirect"), Some("a&admin=1#top"));
    assert_eq!(reparsed_rec.query_param("empty"), Some(""));
    assert_eq!(reparsed_rec.query_param("admin"), None);

    // `file:///` triple slashes must be preserved when host is None.
    let file_uri = DeepLinkUri::parse("file:///tmp/my%20file.txt").expect("parse file uri");
    assert_eq!(format_deep_link_uri(&file_uri), "file:///tmp/my%20file.txt");

    let file_root = DeepLinkUri::parse("file:///").expect("parse file root");
    assert_eq!(format_deep_link_uri(&file_root), "file:///");

    // IPv6 host brackets must not be percent-encoded.
    let ipv6_uri = DeepLinkUri::parse("https://[::1]:8443/ping").expect("parse ipv6 uri");
    assert_eq!(format_deep_link_uri(&ipv6_uri), "https://[::1]/ping");
}
