//! WHATWG URLPattern §1.2–§1.6 WPT acceptance vectors: 8-component matching,
//! default port elision, IPv6/opaque paths, `baseURL` inheritance, and `URLPatternOptions`.

/// WHATWG URLPattern §1.2–§1.4 full 8-component matching & default wildcard inheritance (12 vectors).
#[test]
#[ignore = "spec gap: WHATWG URLPattern §1.2–§1.4 full 8-component matching and default wildcard inheritance not yet implemented"]
fn urlpattern_gap_eight_component_matching_and_wildcard_inheritance() {
    #[derive(Debug)]
    struct ComponentMatchCase {
        pattern: &'static str,
        input: &'static str,
        should_match: bool,
        expected_groups: &'static [(&'static str, &'static str, Option<&'static str>)],
    }

    let cases: &[ComponentMatchCase] = &[
        ComponentMatchCase {
            pattern: "https://:sub.example.com/books/:id/files/*?lang=:lang#sec-:sec",
            input: "https://api.example.com/books/42/files/a/b.pdf?lang=zh#sec-3",
            should_match: true,
            expected_groups: &[
                ("hostname", "sub", Some("api")),
                ("pathname", "id", Some("42")),
                ("pathname", "0", Some("a/b.pdf")),
                ("search", "lang", Some("zh")),
                ("hash", "sec", Some("3")),
            ],
        },
        ComponentMatchCase {
            pattern: "https://:user\\::pass@example.com:8443/v1",
            input: "https://alice:secret@example.com:8443/v1",
            should_match: true,
            expected_groups: &[
                ("username", "user", Some("alice")),
                ("password", "pass", Some("secret")),
            ],
        },
        ComponentMatchCase {
            pattern: "http{s}?://example.com/api",
            input: "http://example.com/api",
            should_match: true,
            expected_groups: &[],
        },
        // Omitted username/password/search/hash default to wildcard "*".
        ComponentMatchCase {
            pattern: "https://example.com/v1",
            input: "https://user:pw@example.com/v1?debug=1#top",
            should_match: true,
            expected_groups: &[
                ("username", "0", Some("user")),
                ("password", "0", Some("pw")),
                ("search", "0", Some("debug=1")),
                ("hash", "0", Some("top")),
            ],
        },
        // Empty search/hash explicitly matches only empty component (not wildcard).
        ComponentMatchCase {
            pattern: "https://example.com/v1?#",
            input: "https://example.com/v1?a=1",
            should_match: false,
            expected_groups: &[],
        },
        ComponentMatchCase {
            pattern: "https://example.com/files/*/meta/*",
            input: "https://example.com/files/a/b/meta/c.json",
            should_match: true,
            expected_groups: &[
                ("pathname", "0", Some("a/b")),
                ("pathname", "1", Some("c.json")),
            ],
        },
        ComponentMatchCase {
            pattern: "https://example.com/v1?a=1&*",
            input: "https://example.com/v1?a=1&b=2",
            should_match: true,
            expected_groups: &[("search", "0", Some("b=2"))],
        },
        // URLPatternInit `{ pathname: "/books/:id" }` defaults all other 7 components to "*".
        ComponentMatchCase {
            pattern: "{pathname:/books/:id}",
            input: "http://any.host:9090/books/7?q=rust#ch1",
            should_match: true,
            expected_groups: &[
                ("protocol", "0", Some("http")),
                ("hostname", "0", Some("any.host")),
                ("port", "0", Some("9090")),
                ("pathname", "id", Some("7")),
                ("search", "0", Some("q=rust")),
                ("hash", "0", Some("ch1")),
            ],
        },
        // Protocol pattern capture.
        ComponentMatchCase {
            pattern: ":proto://example.com/:page",
            input: "wss://example.com/stream",
            should_match: true,
            expected_groups: &[
                ("protocol", "proto", Some("wss")),
                ("pathname", "page", Some("stream")),
            ],
        },
        ComponentMatchCase {
            pattern: "https://:sub.example.com/books/:id",
            input: "https://a.b.example.com/books/42",
            should_match: false,
            expected_groups: &[],
        },
        ComponentMatchCase {
            pattern: "https://example.com/books/:id",
            input: "https://example.com/books/42/extra",
            should_match: false,
            expected_groups: &[],
        },
        ComponentMatchCase {
            pattern: "https://example.com:8443/v1",
            input: "https://example.com:9000/v1",
            should_match: false,
            expected_groups: &[],
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG URLPattern §1.2–§1.4 8-component match {:?} on {:?} -> match={} groups={:?} [{} vectors]",
            case.pattern,
            case.input,
            case.should_match,
            case.expected_groups,
            cases.len()
        );
    }
}

/// WHATWG URLPattern §1.3–§1.4 special-scheme default ports, IPv6 hostnames, and opaque paths (14 vectors).
#[test]
#[ignore = "spec gap: WHATWG URLPattern §1.3–§1.4 default port elision, IPv6 hostname patterns, and opaque path matching not yet implemented"]
fn urlpattern_gap_default_ports_ipv6_and_opaque_paths() {
    #[derive(Debug)]
    struct SpecialComponentCase {
        pattern: &'static str,
        input: &'static str,
        should_match: bool,
        expected_component_port: &'static str,
        expected_group: Option<(&'static str, &'static str, &'static str)>,
    }

    let cases: &[SpecialComponentCase] = &[
        // Special scheme default ports are normalized to "" on both pattern and input.
        SpecialComponentCase {
            pattern: "https://example.com:443/api",
            input: "https://example.com/api",
            should_match: true,
            expected_component_port: "",
            expected_group: None,
        },
        SpecialComponentCase {
            pattern: "https://example.com/api",
            input: "https://example.com:443/api",
            should_match: true,
            expected_component_port: "",
            expected_group: None,
        },
        SpecialComponentCase {
            pattern: "http://example.com:80/",
            input: "http://example.com/",
            should_match: true,
            expected_component_port: "",
            expected_group: None,
        },
        SpecialComponentCase {
            pattern: "ws://example.com:80/sock",
            input: "ws://example.com/sock",
            should_match: true,
            expected_component_port: "",
            expected_group: None,
        },
        SpecialComponentCase {
            pattern: "wss://example.com:443/sock",
            input: "wss://example.com/sock",
            should_match: true,
            expected_component_port: "",
            expected_group: None,
        },
        SpecialComponentCase {
            pattern: "ftp://files.example.com:21/pub",
            input: "ftp://files.example.com/pub",
            should_match: true,
            expected_component_port: "",
            expected_group: None,
        },
        // Non-default port is preserved and does not match default port.
        SpecialComponentCase {
            pattern: "https://example.com:8443/api",
            input: "https://example.com/api",
            should_match: false,
            expected_component_port: "8443",
            expected_group: None,
        },
        // IPv6 loopback and compressed canonicalization.
        SpecialComponentCase {
            pattern: "https://[::1]:8080/health",
            input: "https://[0:0:0:0:0:0:0:1]:8080/health",
            should_match: true,
            expected_component_port: "8080",
            expected_group: None,
        },
        SpecialComponentCase {
            pattern: "https://[2001:db8::1]/v1/:id",
            input: "https://[2001:0db8::0001]/v1/42",
            should_match: true,
            expected_component_port: "",
            expected_group: Some(("pathname", "id", "42")),
        },
        SpecialComponentCase {
            pattern: "https://[2001:db8::*]/v1",
            input: "https://[2001:db8::ff]/v1",
            should_match: true,
            expected_component_port: "",
            expected_group: Some(("hostname", "0", "ff")),
        },
        // Opaque path schemes (non-special schemes without authority).
        SpecialComponentCase {
            pattern: "data:text/plain;base64,:payload",
            input: "data:text/plain;base64,SGVsbG8=",
            should_match: true,
            expected_component_port: "",
            expected_group: Some(("pathname", "payload", "SGVsbG8=")),
        },
        SpecialComponentCase {
            pattern: "mailto::user@:domain",
            input: "mailto:dev@ironside.rs",
            should_match: true,
            expected_component_port: "",
            expected_group: Some(("pathname", "user", "dev")),
        },
        SpecialComponentCase {
            pattern: "about::page",
            input: "about:blank",
            should_match: true,
            expected_component_port: "",
            expected_group: Some(("pathname", "page", "blank")),
        },
        SpecialComponentCase {
            pattern: "javascript:*",
            input: "javascript:void(0)",
            should_match: true,
            expected_component_port: "",
            expected_group: Some(("pathname", "0", "void(0)")),
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG URLPattern §1.3–§1.4 {:?} on {:?} -> match={} port={:?} group={:?} [{} vectors]",
            case.pattern,
            case.input,
            case.should_match,
            case.expected_component_port,
            case.expected_group,
            cases.len()
        );
    }
}

/// WHATWG URLPattern §1.6 `baseURL` inheritance and `URLPatternInit` override rules (10 vectors).
#[test]
#[ignore = "spec gap: WHATWG URLPattern §1.6 baseURL inheritance and URLPatternInit override rules not yet implemented"]
fn urlpattern_gap_base_url_inheritance_and_init_override() {
    #[derive(Debug)]
    struct BaseUrlCase {
        pattern: &'static str,
        base_url: Option<&'static str>,
        valid: bool,
        sample_input: Option<&'static str>,
        should_match: bool,
    }

    let cases: &[BaseUrlCase] = &[
        BaseUrlCase {
            pattern: "/docs/:slug",
            base_url: Some("https://ironside.dev:8443/base"),
            valid: true,
            sample_input: Some("https://ironside.dev:8443/docs/arch?v=1#top"),
            should_match: true,
        },
        BaseUrlCase {
            pattern: "relative/:id",
            base_url: Some("https://ironside.dev/a/b/c"),
            valid: true,
            sample_input: Some("https://ironside.dev/a/b/relative/42"),
            should_match: true,
        },
        BaseUrlCase {
            pattern: "../sibling/:id",
            base_url: Some("https://ironside.dev/a/b/c"),
            valid: true,
            sample_input: Some("https://ironside.dev/a/sibling/9"),
            should_match: true,
        },
        BaseUrlCase {
            pattern: "?page=:n",
            base_url: Some("https://ironside.dev/list"),
            valid: true,
            sample_input: Some("https://ironside.dev/list?page=2#bottom"),
            should_match: true,
        },
        BaseUrlCase {
            pattern: "#sec-:id",
            base_url: Some("https://ironside.dev/doc?v=1"),
            valid: true,
            sample_input: Some("https://ironside.dev/doc?v=1#sec-9"),
            should_match: true,
        },
        // Scheme-relative pattern inherits protocol from baseURL, overrides hostname/pathname.
        BaseUrlCase {
            pattern: "//cdn.ironside.dev/assets/*",
            base_url: Some("https://ironside.dev/app"),
            valid: true,
            sample_input: Some("https://cdn.ironside.dev/assets/logo.svg"),
            should_match: true,
        },
        // URLPatternInit overrides hostname while clearing more-specific baseURL pathname to "*".
        BaseUrlCase {
            pattern: "{hostname:api.ironside.dev,baseURL:https://ironside.dev/old/path}",
            base_url: None,
            valid: true,
            sample_input: Some("https://api.ironside.dev/new/path"),
            should_match: true,
        },
        // URLPatternInit overriding protocol clears baseURL hostname/port/pathname/search/hash.
        BaseUrlCase {
            pattern: "{protocol:wss,baseURL:https://ironside.dev:8443/old}",
            base_url: None,
            valid: true,
            sample_input: Some("wss://other.example:9000/stream"),
            should_match: true,
        },
        // Relative string without baseURL MUST throw TypeError.
        BaseUrlCase {
            pattern: "/docs/:slug",
            base_url: None,
            valid: false,
            sample_input: None,
            should_match: false,
        },
        // Invalid baseURL MUST throw TypeError.
        BaseUrlCase {
            pattern: "/docs/:slug",
            base_url: Some("not a valid url"),
            valid: false,
            sample_input: None,
            should_match: false,
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG URLPattern §1.6 {:?} base={:?} valid={} sample={:?} match={} [{} vectors]",
            case.pattern,
            case.base_url,
            case.valid,
            case.sample_input,
            case.should_match,
            cases.len()
        );
    }
}

/// WHATWG URLPattern §1.6 `URLPatternOptions` (`ignoreCase`) and `hasRegExpGroups` (9 vectors).
#[test]
#[ignore = "spec gap: WHATWG URLPattern §1.6 URLPatternOptions ignoreCase and hasRegExpGroups not yet implemented"]
fn urlpattern_gap_options_ignore_case_and_has_regexp_groups() {
    #[derive(Debug)]
    struct OptionsCase {
        pattern: &'static str,
        ignore_case: bool,
        input: &'static str,
        should_match: bool,
        expected_has_regexp_groups: bool,
    }

    let cases: &[OptionsCase] = &[
        // pathname/search/hash are case-sensitive by default (ignoreCase: false).
        OptionsCase {
            pattern: "https://example.com/Docs/:Slug?Lang=EN#Sec",
            ignore_case: false,
            input: "https://example.com/docs/intro?lang=en#sec",
            should_match: false,
            expected_has_regexp_groups: false,
        },
        // ignoreCase: true enables case-insensitive matching for pathname, search, and hash.
        OptionsCase {
            pattern: "https://example.com/Docs/:Slug?Lang=EN#Sec",
            ignore_case: true,
            input: "https://example.com/docs/Intro?lang=en#SEC",
            should_match: true,
            expected_has_regexp_groups: false,
        },
        // protocol and hostname are ALWAYS ASCII case-insensitive even when ignoreCase: false.
        OptionsCase {
            pattern: "HTTPS://API.Example.COM/v1",
            ignore_case: false,
            input: "https://api.example.com/v1",
            should_match: true,
            expected_has_regexp_groups: false,
        },
        // username/password remain case-sensitive when ignoreCase: false, insensitive when true.
        OptionsCase {
            pattern: "https://Alice:Secret@example.com/",
            ignore_case: false,
            input: "https://alice:secret@example.com/",
            should_match: false,
            expected_has_regexp_groups: false,
        },
        OptionsCase {
            pattern: "https://Alice:Secret@example.com/",
            ignore_case: true,
            input: "https://alice:secret@example.com/",
            should_match: true,
            expected_has_regexp_groups: false,
        },
        // hasRegExpGroups: false for static, default named group, and wildcard.
        OptionsCase {
            pattern: "https://:sub.example.com/users/:id/*",
            ignore_case: false,
            input: "https://www.example.com/users/42/profile",
            should_match: true,
            expected_has_regexp_groups: false,
        },
        // hasRegExpGroups: true for custom regex on named group.
        OptionsCase {
            pattern: r"https://example.com/books/:id(\d+)",
            ignore_case: false,
            input: "https://example.com/books/123",
            should_match: true,
            expected_has_regexp_groups: true,
        },
        // hasRegExpGroups: true for unnamed regex group.
        OptionsCase {
            pattern: r"https://example.com/items/([a-f0-9]+)",
            ignore_case: true,
            input: "https://example.com/items/DEADbeef",
            should_match: true,
            expected_has_regexp_groups: true,
        },
        // hasRegExpGroups: true when regex group appears in non-pathname component (hostname/search).
        OptionsCase {
            pattern: r"https://(us|eu).example.com/api",
            ignore_case: false,
            input: "https://eu.example.com/api",
            should_match: true,
            expected_has_regexp_groups: true,
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG URLPattern §1.6 {:?} ignoreCase={} on {:?} -> match={} hasRegExpGroups={} [{} vectors]",
            case.pattern,
            case.ignore_case,
            case.input,
            case.should_match,
            case.expected_has_regexp_groups,
            cases.len()
        );
    }
}
