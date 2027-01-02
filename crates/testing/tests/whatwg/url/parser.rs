//! WHATWG URL §4.3 Basic URL Parser & `file:` URL WPT acceptance vectors.
//!
//! Aligned with WPT `url/resources/urltestdata.json`.

/// WHATWG URL §4.3 C0/Tab/LF/CR stripping, special schemes, default ports,
/// and full relative URL resolution matrix (24 vectors).
#[test]
#[ignore = "spec gap: WHATWG URL §4.3 — C0/Tab/LF/CR stripping, special-scheme default-port elision, and relative URL resolution matrix"]
fn url_4_3_c0_whitespace_and_relative_resolution_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct UrlParseCase {
        input: &'static str,
        base: Option<&'static str>,
        expected_href: Option<&'static str>,
    }

    let cases: &[UrlParseCase] = &[
        // Leading/trailing C0 control and space stripping + internal Tab/LF/CR removal.
        UrlParseCase {
            input: "\x00\x1f https://example.com/ok \x1f\x00",
            base: None,
            expected_href: Some("https://example.com/ok"),
        },
        UrlParseCase {
            input: "\tht\ntp://ex\rample.com/a\tb\nc?k\r=v#f\tg",
            base: None,
            expected_href: Some("http://example.com/abc?k=v#fg"),
        },
        // Special schemes & default port elision.
        UrlParseCase {
            input: "HTTP://Example.COM:80/a/b",
            base: None,
            expected_href: Some("http://example.com/a/b"),
        },
        UrlParseCase {
            input: "https://example.com:443/a/b/../c/%2e/d/%2e%2e/e?x='1'#top",
            base: None,
            expected_href: Some("https://example.com/a/c/e?x=%271%27#top"),
        },
        UrlParseCase {
            input: "ws://[::1]:80/chat/./room/..",
            base: None,
            expected_href: Some("ws://[::1]/chat/"),
        },
        UrlParseCase {
            input: "wss://example.com:443/",
            base: None,
            expected_href: Some("wss://example.com/"),
        },
        UrlParseCase {
            input: "ftp://example.com:21/pub/file",
            base: None,
            expected_href: Some("ftp://example.com/pub/file"),
        },
        UrlParseCase {
            input: r"https://example.com\foo\bar",
            base: None,
            expected_href: Some("https://example.com/foo/bar"),
        },
        // Scheme-relative resolution (including special-scheme backslash equivalent).
        UrlParseCase {
            input: "//other.example/x/y",
            base: Some("https://example.com/a/b?q=1#f"),
            expected_href: Some("https://other.example/x/y"),
        },
        UrlParseCase {
            input: r"\\other.example\x\y",
            base: Some("http://example.com/a/b"),
            expected_href: Some("http://other.example/x/y"),
        },
        UrlParseCase {
            input: "//other.example:80/chat",
            base: Some("ws://example.com/old"),
            expected_href: Some("ws://other.example/chat"),
        },
        // Path-absolute resolution.
        UrlParseCase {
            input: "/root/item",
            base: Some("https://example.com/a/b/c?q=1#f"),
            expected_href: Some("https://example.com/root/item"),
        },
        UrlParseCase {
            input: "/./a/../b/%2e%2e/c",
            base: Some("https://example.com/x/y"),
            expected_href: Some("https://example.com/c"),
        },
        // Path-relative resolution & encoded dot-segments.
        UrlParseCase {
            input: "sub/file.html",
            base: Some("https://example.com/a/b/c"),
            expected_href: Some("https://example.com/a/b/sub/file.html"),
        },
        UrlParseCase {
            input: "./sub/file.html",
            base: Some("https://example.com/a/b/"),
            expected_href: Some("https://example.com/a/b/sub/file.html"),
        },
        UrlParseCase {
            input: "../sibling/.%2e/target?q=1",
            base: Some("https://example.com/a/b/c"),
            expected_href: Some("https://example.com/target?q=1"),
        },
        UrlParseCase {
            input: "../../../../clamped",
            base: Some("https://example.com/a/b"),
            expected_href: Some("https://example.com/clamped"),
        },
        UrlParseCase {
            input: "",
            base: Some("https://example.com/a/b?q=1#old"),
            expected_href: Some("https://example.com/a/b?q=1"),
        },
        // Query-only & fragment-only resolution.
        UrlParseCase {
            input: "?k=2",
            base: Some("https://example.com/a/b?k=1#old"),
            expected_href: Some("https://example.com/a/b?k=2"),
        },
        UrlParseCase {
            input: "?",
            base: Some("https://example.com/a/b?k=1"),
            expected_href: Some("https://example.com/a/b?"),
        },
        UrlParseCase {
            input: "#section-2",
            base: Some("https://example.com/a/b?k=1#old"),
            expected_href: Some("https://example.com/a/b?k=1#section-2"),
        },
        UrlParseCase {
            input: "#",
            base: Some("https://example.com/a/b?k=1#old"),
            expected_href: Some("https://example.com/a/b?k=1#"),
        },
        // Invalid port / missing base failures.
        UrlParseCase {
            input: "http://example.com:65536/",
            base: None,
            expected_href: None,
        },
        UrlParseCase {
            input: "relative/without/base",
            base: None,
            expected_href: None,
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG URL §4.3 basic URL parser: {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG URL §4.3 opaque path URLs (`mailto:`, `data:`, `javascript:`, `about:blank`)
/// and non-special vs special scheme divergence (14 vectors).
#[test]
#[ignore = "spec gap: WHATWG URL §4.3 — opaque path URLs and non-special vs special scheme parsing rules"]
fn url_4_3_opaque_path_and_non_special_scheme_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct SchemeDiffCase {
        label: &'static str,
        input: &'static str,
        base: Option<&'static str>,
        expected_href: Option<&'static str>,
    }

    let cases: &[SchemeDiffCase] = &[
        SchemeDiffCase {
            label: "opaque-mailto",
            input: "mailto:dev@ironside.rs?subject=hi",
            base: None,
            expected_href: Some("mailto:dev@ironside.rs?subject=hi"),
        },
        SchemeDiffCase {
            label: "opaque-data",
            input: "data:text/plain;base64,SGVsbG8=",
            base: None,
            expected_href: Some("data:text/plain;base64,SGVsbG8="),
        },
        SchemeDiffCase {
            label: "opaque-javascript",
            input: "javascript:void(0)",
            base: None,
            expected_href: Some("javascript:void(0)"),
        },
        SchemeDiffCase {
            label: "opaque-about-blank",
            input: "about:blank",
            base: None,
            expected_href: Some("about:blank"),
        },
        SchemeDiffCase {
            label: "opaque-about-query-fragment",
            input: "about:blank?x=1#top",
            base: None,
            expected_href: Some("about:blank?x=1#top"),
        },
        SchemeDiffCase {
            label: "opaque-base-fragment-allowed",
            input: "#sec",
            base: Some("about:blank"),
            expected_href: Some("about:blank#sec"),
        },
        SchemeDiffCase {
            label: "opaque-base-relative-rejected",
            input: "child",
            base: Some("mailto:dev@ironside.rs"),
            expected_href: None,
        },
        SchemeDiffCase {
            label: "non-special-preserves-backslash",
            input: r"foo://host/a\b\c",
            base: None,
            expected_href: Some(r"foo://host/a\b\c"),
        },
        SchemeDiffCase {
            label: "non-special-keeps-port-80",
            input: "custom://host:80/path",
            base: None,
            expected_href: Some("custom://host:80/path"),
        },
        SchemeDiffCase {
            label: "non-special-opaque-no-dot-collapse",
            input: "git:repo/a/../b",
            base: None,
            expected_href: Some("git:repo/a/../b"),
        },
        SchemeDiffCase {
            label: "non-special-authority-collapses-dots",
            input: "git://host/a/b/../c",
            base: None,
            expected_href: Some("git://host/a/c"),
        },
        SchemeDiffCase {
            label: "non-special-empty-host-allowed",
            input: "git:///a/b",
            base: None,
            expected_href: Some("git:///a/b"),
        },
        SchemeDiffCase {
            label: "non-special-opaque-c0-encoded",
            input: "sc:a\u{007F}b",
            base: None,
            expected_href: Some("sc:a%7Fb"),
        },
        SchemeDiffCase {
            label: "special-empty-host-rejected",
            input: "https:///a/b",
            base: None,
            expected_href: Some("https://a/b"),
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG URL §4.3 opaque path & non-special scheme parser: {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG URL §4.3 `file:` URL specialization: Windows drive letters, UNC paths,
/// backslash normalization, and dot-segments clamped at drive root (16 vectors).
#[test]
#[ignore = "spec gap: WHATWG URL §4.3 — file: URL Windows drive letters, UNC paths, backslash normalization, and drive-root dot-segment clamping"]
fn url_4_3_file_scheme_windows_unc_and_dot_segments_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct FileUrlCase {
        input: &'static str,
        base: Option<&'static str>,
        expected_href: Option<&'static str>,
    }

    let cases: &[FileUrlCase] = &[
        // Windows drive letters & normalized drive forms.
        FileUrlCase {
            input: "file:///C:/Users/Alice/doc.txt",
            base: None,
            expected_href: Some("file:///C:/Users/Alice/doc.txt"),
        },
        FileUrlCase {
            input: "file:///C|/foo",
            base: None,
            expected_href: Some("file:///C:/foo"),
        },
        FileUrlCase {
            input: "file://C|/work/a.txt",
            base: None,
            expected_href: Some("file:///C:/work/a.txt"),
        },
        FileUrlCase {
            input: "file://localhost/C:/dir/a.txt",
            base: None,
            expected_href: Some("file:///C:/dir/a.txt"),
        },
        FileUrlCase {
            input: "file://LOCALHOST/tmp/demo.txt",
            base: None,
            expected_href: Some("file:///tmp/demo.txt"),
        },
        FileUrlCase {
            input: "file:///c:",
            base: None,
            expected_href: Some("file:///c:"),
        },
        // Backslash normalization in file: URLs.
        FileUrlCase {
            input: r"file:///C:\Users\Alice\doc.txt",
            base: None,
            expected_href: Some("file:///C:/Users/Alice/doc.txt"),
        },
        FileUrlCase {
            input: r"file:\a\b\c.txt",
            base: None,
            expected_href: Some("file:///a/b/c.txt"),
        },
        // UNC paths (host + share).
        FileUrlCase {
            input: "file://fileserver/share/dir/report.pdf",
            base: None,
            expected_href: Some("file://fileserver/share/dir/report.pdf"),
        },
        FileUrlCase {
            input: r"\\fileserver\share\a.txt",
            base: Some("file:///C:/dir/x.txt"),
            expected_href: Some("file://fileserver/share/a.txt"),
        },
        // Dot-segments must not escape Windows drive root or POSIX root.
        FileUrlCase {
            input: "file:///C:/a/../../b",
            base: None,
            expected_href: Some("file:///C:/b"),
        },
        FileUrlCase {
            input: "file:///C:/..",
            base: None,
            expected_href: Some("file:///C:/"),
        },
        FileUrlCase {
            input: "file:///C:/a/../..",
            base: None,
            expected_href: Some("file:///C:/"),
        },
        FileUrlCase {
            input: "file:///a/../../b",
            base: None,
            expected_href: Some("file:///b"),
        },
        // Relative resolution against Windows drive file: base preserves or switches drive.
        FileUrlCase {
            input: "/other/file.txt",
            base: Some("file:///C:/dir/sub/f.txt"),
            expected_href: Some("file:///C:/other/file.txt"),
        },
        FileUrlCase {
            input: "/D:/other/file.txt",
            base: Some("file:///C:/dir/sub/f.txt"),
            expected_href: Some("file:///D:/other/file.txt"),
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG URL §4.3 file: URL parser: {case:?} [{} vectors]",
            cases.len()
        );
    }
}
