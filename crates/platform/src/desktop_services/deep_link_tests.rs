use super::deep_link::{
    DeepLinkUri, UrlSchemeRegistration, parse_launch_deep_links, percent_decode,
};

#[test]
fn deep_link_uri_parses_rfc3986_components_and_percent_decodes_utf8() {
    let uri = DeepLinkUri::parse(
        "Ironside+Dev://Workspace.Local:8443/docs/hello%20world/%E4%B8%AD%E6%96%87?tab=diff&note=a%2Bb%20%E2%9C%93&flag#sec%201",
    )
    .expect("valid deep-link URI");

    assert_eq!(uri.scheme, "ironside+dev");
    assert_eq!(uri.host.as_deref(), Some("workspace.local"));
    assert_eq!(uri.path, "/docs/hello world/中文");
    assert_eq!(
        uri.query,
        vec![
            ("tab".to_string(), "diff".to_string()),
            ("note".to_string(), "a+b ✓".to_string()),
            ("flag".to_string(), String::new()),
        ]
    );
    assert_eq!(uri.query_param("tab"), Some("diff"));
    assert_eq!(uri.query_param("missing"), None);
    assert_eq!(uri.fragment.as_deref(), Some("sec 1"));
}

#[test]
fn deep_link_uri_handles_empty_host_opaque_paths_ipv6_and_invalid_inputs() {
    let file_uri = DeepLinkUri::parse("file:///tmp/my%20file.txt").expect("file uri");
    assert_eq!(file_uri.scheme, "file");
    assert_eq!(file_uri.host, None);
    assert_eq!(file_uri.path, "/tmp/my file.txt");

    let opaque = DeepLinkUri::parse("ironside:task/42?open=1").expect("opaque uri");
    assert_eq!(opaque.scheme, "ironside");
    assert_eq!(opaque.host, None);
    assert_eq!(opaque.path, "task/42");
    assert_eq!(opaque.query_param("open"), Some("1"));

    let ipv6 = DeepLinkUri::parse("ironside://[::1]:9000/ping").expect("ipv6 uri");
    assert_eq!(ipv6.host.as_deref(), Some("[::1]"));
    assert_eq!(ipv6.path, "/ping");

    assert!(DeepLinkUri::parse("").is_err());
    assert!(DeepLinkUri::parse("no-scheme").is_err());
    assert!(DeepLinkUri::parse("1bad://host").is_err());
    assert!(DeepLinkUri::parse("ironside://host/%ZZ").is_err());
    assert!(DeepLinkUri::parse("ironside://host/%E0").is_err());
    assert!(DeepLinkUri::parse("ironside://host/a\nb").is_err());
    assert!(percent_decode("abc%2").is_err());
}

#[test]
fn deep_link_uri_validates_ipv6_ports_and_control_characters() {
    // Valid IPv6 normalization and boundary ports.
    let v6 = DeepLinkUri::parse("https://[2001:DB8::1]:65535/api").expect("valid ipv6");
    assert_eq!(v6.host.as_deref(), Some("[2001:db8::1]"));
    assert_eq!(v6.path, "/api");

    let empty_port = DeepLinkUri::parse("ironside://example.com:/ok").expect("empty port");
    assert_eq!(empty_port.host.as_deref(), Some("example.com"));

    let zero_port = DeepLinkUri::parse("ironside://[::1]:0/ok").expect("port 0");
    assert_eq!(zero_port.host.as_deref(), Some("[::1]"));

    // Leading/trailing ASCII whitespace is trimmed cleanly.
    let padded = DeepLinkUri::parse("  ironside://open/doc  \r\n").expect("padded uri");
    assert_eq!(padded.scheme, "ironside");
    assert_eq!(padded.host.as_deref(), Some("open"));
    assert_eq!(padded.path, "/doc");

    // Malformed IPv6 hosts (including percent-encoded literals) must be rejected.
    assert!(DeepLinkUri::parse("https://[not-ipv6]/path").is_err());
    assert!(DeepLinkUri::parse("https://[::1%25eth0]/path").is_err());
    assert!(DeepLinkUri::parse("https://[1:2:3:4:5:6:7:8:9]/path").is_err());
    assert!(DeepLinkUri::parse("https://[::1/path").is_err());
    assert!(DeepLinkUri::parse("https://host]/path").is_err());
    assert!(DeepLinkUri::parse("https://[::1]extra/path").is_err());

    // Overflowing or non-numeric ports must be rejected.
    assert!(DeepLinkUri::parse("https://example.com:65536/path").is_err());
    assert!(DeepLinkUri::parse("https://example.com:9999999999/path").is_err());
    assert!(DeepLinkUri::parse("https://[::1]:65536/path").is_err());
    assert!(DeepLinkUri::parse("https://[::1]:9999999999/path").is_err());
    assert!(DeepLinkUri::parse("https://example.com:abc/path").is_err());
    assert!(DeepLinkUri::parse("https://example.com:+80/path").is_err());
    assert!(DeepLinkUri::parse("https://example.com:80:90/path").is_err());

    // Control characters (interior or non-stripped C0/C1) must be rejected.
    assert!(DeepLinkUri::parse("ironside://host/a\tb").is_err());
    assert!(DeepLinkUri::parse("ironside://host/a\rb").is_err());
    assert!(DeepLinkUri::parse("\0ironside://host/ok").is_err());
    assert!(DeepLinkUri::parse("ironside://host/ok\0").is_err());
    assert!(DeepLinkUri::parse("\u{0085}ironside://host/ok").is_err());
}

#[test]
fn parse_launch_deep_links_extracts_only_allowed_schemes_from_argv() {
    let args = vec![
        "/usr/local/bin/ironside".to_string(),
        r"C:\Program Files\Ironside\ironside.exe".to_string(),
        "--profile=prod".to_string(),
        "IRONSIDE://open/doc%201?view=split".to_string(),
        "https://ignored.example.com".to_string(),
        "ironside-beta://workspace/sync".to_string(),
    ];

    let found = parse_launch_deep_links(&args, &["ironside", "ironside-beta"]);
    assert_eq!(found.len(), 2);
    assert_eq!(found[0].scheme, "ironside");
    assert_eq!(found[0].host.as_deref(), Some("open"));
    assert_eq!(found[0].path, "/doc 1");
    assert_eq!(found[0].query_param("view"), Some("split"));
    assert_eq!(found[1].scheme, "ironside-beta");
    assert_eq!(found[1].host.as_deref(), Some("workspace"));
    assert_eq!(found[1].path, "/sync");

    assert!(parse_launch_deep_links(&args, &[]).is_empty());
}

#[test]
fn url_scheme_registration_generates_macos_linux_and_windows_artifacts() {
    let reg = UrlSchemeRegistration::new(
        "Ironside",
        "Ironside Studio",
        "rs.ironside.studio",
        r"C:\Program Files\Ironside\ironside.exe",
    );

    let plist = reg.to_macos_info_plist_fragment();
    assert!(plist.contains("<key>CFBundleURLTypes</key>"));
    assert!(plist.contains("<string>rs.ironside.studio</string>"));
    assert!(plist.contains("<string>ironside</string>"));

    let linux_reg = UrlSchemeRegistration::new(
        "ironside",
        "Ironside Studio",
        "rs.ironside.studio",
        "/opt/Ironside Studio/bin/ironside",
    );
    let desktop = linux_reg.to_linux_desktop_entry();
    assert!(desktop.contains("[Desktop Entry]"));
    assert!(desktop.contains("Name=Ironside Studio"));
    assert!(desktop.contains("Exec=\"/opt/Ironside Studio/bin/ironside\" %u"));
    assert!(desktop.contains("MimeType=x-scheme-handler/ironside;"));

    let win_reg = reg.to_windows_registry_script();
    assert!(win_reg.contains("Windows Registry Editor Version 5.00"));
    assert!(win_reg.contains(r"HKCU\Software\Classes\ironside"));
    assert!(win_reg.contains(r"[HKEY_CURRENT_USER\Software\Classes\ironside]"));
    assert!(win_reg.contains(r#""URL Protocol"="""#));
    assert!(win_reg.contains(r"C:\\Program Files\\Ironside\\ironside.exe"));
    assert!(win_reg.contains(r#"\"%1\""#));
}
