//! WHATWG URLPattern §2 Pattern String grammar and tokenizer WPT acceptance vectors.

/// WHATWG URLPattern §2.1–§2.2 named groups, custom/unnamed regex groups, and wildcard numbering (12 vectors).
#[test]
#[ignore = "spec gap: WHATWG URLPattern §2.1–§2.2 named/unnamed regex groups and sequential group numbering not yet implemented"]
fn urlpattern_gap_named_unnamed_regex_and_wildcard_groups() {
    #[derive(Debug)]
    struct GroupSyntaxCase {
        pattern: &'static str,
        base_url: &'static str,
        input: &'static str,
        should_match: bool,
        expected_groups: &'static [(&'static str, Option<&'static str>)],
    }

    let cases: &[GroupSyntaxCase] = &[
        GroupSyntaxCase {
            pattern: "/books/:id",
            base_url: "https://example.com",
            input: "https://example.com/books/42",
            should_match: true,
            expected_groups: &[("id", Some("42"))],
        },
        GroupSyntaxCase {
            pattern: r"/books/:id(\d+)",
            base_url: "https://example.com",
            input: "https://example.com/books/123",
            should_match: true,
            expected_groups: &[("id", Some("123"))],
        },
        GroupSyntaxCase {
            pattern: r"/books/:id(\d+)",
            base_url: "https://example.com",
            input: "https://example.com/books/abc",
            should_match: false,
            expected_groups: &[],
        },
        // Unnamed regex group receives sequential index "0".
        GroupSyntaxCase {
            pattern: r"/items/(\d+)",
            base_url: "https://example.com",
            input: "https://example.com/items/77",
            should_match: true,
            expected_groups: &[("0", Some("77"))],
        },
        // Multiple unnamed regex groups and wildcards share sequential numbering 0, 1, 2.
        GroupSyntaxCase {
            pattern: r"/([a-z]+)/:mid/(\d+)/*",
            base_url: "https://example.com",
            input: "https://example.com/api/v2/99/a/b",
            should_match: true,
            expected_groups: &[
                ("0", Some("api")),
                ("mid", Some("v2")),
                ("1", Some("99")),
                ("2", Some("a/b")),
            ],
        },
        // Wildcard matches empty string as well as multi-segment paths.
        GroupSyntaxCase {
            pattern: "/static/*",
            base_url: "https://example.com",
            input: "https://example.com/static/",
            should_match: true,
            expected_groups: &[("0", Some(""))],
        },
        GroupSyntaxCase {
            pattern: "/static/*",
            base_url: "https://example.com",
            input: "https://example.com/static/js/app.min.js",
            should_match: true,
            expected_groups: &[("0", Some("js/app.min.js"))],
        },
        // Custom regex with alternation inside named group.
        GroupSyntaxCase {
            pattern: "/lang/:locale(en|zh|ja)/docs",
            base_url: "https://example.com",
            input: "https://example.com/lang/zh/docs",
            should_match: true,
            expected_groups: &[("locale", Some("zh"))],
        },
        GroupSyntaxCase {
            pattern: "/lang/:locale(en|zh|ja)/docs",
            base_url: "https://example.com",
            input: "https://example.com/lang/fr/docs",
            should_match: false,
            expected_groups: &[],
        },
        // Non-capturing regex group (?:...) inside custom regex does not shift numbering.
        GroupSyntaxCase {
            pattern: r"/v(?:1|2)/(\d+)",
            base_url: "https://example.com",
            input: "https://example.com/v2/404",
            should_match: true,
            expected_groups: &[("0", Some("404"))],
        },
        // Identifier characters allowed in group names: $, _, and Unicode ID_Start/ID_Continue.
        GroupSyntaxCase {
            pattern: "/:$id/:_rev",
            base_url: "https://example.com",
            input: "https://example.com/abc/3",
            should_match: true,
            expected_groups: &[("$id", Some("abc")), ("_rev", Some("3"))],
        },
        GroupSyntaxCase {
            pattern: "/:café",
            base_url: "https://example.com",
            input: "https://example.com/espresso",
            should_match: true,
            expected_groups: &[("café", Some("espresso"))],
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG URLPattern §2.1–§2.2 {:?} base={:?} on {:?} -> match={} groups={:?} [{} vectors]",
            case.pattern,
            case.base_url,
            case.input,
            case.should_match,
            case.expected_groups,
            cases.len()
        );
    }
}

/// WHATWG URLPattern §2.1–§2.2 separators (`/` vs `.`), braces `{...}`, quantifiers (`?`/`+`/`*`), and escapes (16 vectors).
#[test]
#[ignore = "spec gap: WHATWG URLPattern §2.1–§2.2 component delimiters, braces, quantifiers, and backslash escapes not yet implemented"]
fn urlpattern_gap_separators_braces_quantifiers_and_escapes() {
    #[derive(Debug)]
    struct DelimiterQuantifierCase {
        pattern: &'static str,
        base_url: Option<&'static str>,
        input: &'static str,
        should_match: bool,
        expected_capture: Option<(&'static str, &'static str, Option<&'static str>)>,
    }

    let cases: &[DelimiterQuantifierCase] = &[
        // Hostname default delimiter is '.' — `:sub` matches single label, not `a.b`.
        DelimiterQuantifierCase {
            pattern: "https://:sub.example.com/",
            base_url: None,
            input: "https://api.example.com/",
            should_match: true,
            expected_capture: Some(("hostname", "sub", Some("api"))),
        },
        DelimiterQuantifierCase {
            pattern: "https://:sub.example.com/",
            base_url: None,
            input: "https://a.b.example.com/",
            should_match: false,
            expected_capture: None,
        },
        // Hostname repeated group `:sub+` spans multiple dot-separated labels.
        DelimiterQuantifierCase {
            pattern: "https://:sub+.example.com/",
            base_url: None,
            input: "https://a.b.example.com/",
            should_match: true,
            expected_capture: Some(("hostname", "sub", Some("a.b"))),
        },
        // Hostname optional suffix delimiter `{:sub.}?example.com`.
        DelimiterQuantifierCase {
            pattern: "https://{:sub.}?example.com/",
            base_url: None,
            input: "https://example.com/",
            should_match: true,
            expected_capture: Some(("hostname", "sub", None)),
        },
        // Pathname default delimiter is '/' — optional `:id?` consumes leading '/'.
        DelimiterQuantifierCase {
            pattern: "/users/:id?",
            base_url: Some("https://example.com"),
            input: "https://example.com/users/99",
            should_match: true,
            expected_capture: Some(("pathname", "id", Some("99"))),
        },
        DelimiterQuantifierCase {
            pattern: "/users/:id?",
            base_url: Some("https://example.com"),
            input: "https://example.com/users",
            should_match: true,
            expected_capture: Some(("pathname", "id", None)),
        },
        // Quantifier '+' requires one or more '/'-separated segments.
        DelimiterQuantifierCase {
            pattern: "/segments/:seg+",
            base_url: Some("https://example.com"),
            input: "https://example.com/segments/a/b/c",
            should_match: true,
            expected_capture: Some(("pathname", "seg", Some("a/b/c"))),
        },
        DelimiterQuantifierCase {
            pattern: "/segments/:seg+",
            base_url: Some("https://example.com"),
            input: "https://example.com/segments",
            should_match: false,
            expected_capture: None,
        },
        // Quantifier '*' allows zero or more '/'-separated segments.
        DelimiterQuantifierCase {
            pattern: "/segments/:seg*",
            base_url: Some("https://example.com"),
            input: "https://example.com/segments",
            should_match: true,
            expected_capture: Some(("pathname", "seg", None)),
        },
        // Braced group `{...}` with optional modifier and prefix/suffix literals.
        DelimiterQuantifierCase {
            pattern: "{/books}?/list",
            base_url: Some("https://example.com"),
            input: "https://example.com/list",
            should_match: true,
            expected_capture: None,
        },
        DelimiterQuantifierCase {
            pattern: "/files/{:name}.json",
            base_url: Some("https://example.com"),
            input: "https://example.com/files/config.json",
            should_match: true,
            expected_capture: Some(("pathname", "name", Some("config"))),
        },
        DelimiterQuantifierCase {
            pattern: "/files/:name{.json}?",
            base_url: Some("https://example.com"),
            input: "https://example.com/files/config",
            should_match: true,
            expected_capture: Some(("pathname", "name", Some("config"))),
        },
        // Backslash escapes suppress special token meaning (`:`, `*`, `?`, `{`, `}`, `(`, `\`).
        DelimiterQuantifierCase {
            pattern: r"/items/\:raw/\*",
            base_url: Some("https://example.com"),
            input: "https://example.com/items/:raw/*",
            should_match: true,
            expected_capture: None,
        },
        DelimiterQuantifierCase {
            pattern: r"/items/\:raw/\*",
            base_url: Some("https://example.com"),
            input: "https://example.com/items/123/anything",
            should_match: false,
            expected_capture: None,
        },
        DelimiterQuantifierCase {
            pattern: r"/literal/\{a\}/\(b\)",
            base_url: Some("https://example.com"),
            input: "https://example.com/literal/{a}/(b)",
            should_match: true,
            expected_capture: None,
        },
        DelimiterQuantifierCase {
            pattern: r"/q/\?exact",
            base_url: Some("https://example.com"),
            input: "https://example.com/q/?exact",
            should_match: true,
            expected_capture: None,
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG URLPattern §2.1–§2.2 {:?} base={:?} on {:?} -> match={} capture={:?} [{} vectors]",
            case.pattern,
            case.base_url,
            case.input,
            case.should_match,
            case.expected_capture,
            cases.len()
        );
    }
}

/// WHATWG URLPattern §2.1–§2.2 tokenizer/parser `TypeError` cases and rejected regex features (14 vectors).
#[test]
#[ignore = "spec gap: WHATWG URLPattern §2.1–§2.2 TypeError syntax validation and restricted regex enforcement not yet implemented"]
fn urlpattern_gap_syntax_errors_and_rejected_regex_features() {
    #[derive(Debug)]
    struct InvalidSyntaxCase {
        pattern: &'static str,
        base_url: Option<&'static str>,
        reason: &'static str,
    }

    let cases: &[InvalidSyntaxCase] = &[
        InvalidSyntaxCase {
            pattern: "/dup/:id/:id",
            base_url: Some("https://ironside.dev"),
            reason: "duplicate group name in same component must throw TypeError",
        },
        InvalidSyntaxCase {
            pattern: "{/:id}?/:id",
            base_url: Some("https://ironside.dev"),
            reason: "duplicate group name across optional brace group must throw TypeError",
        },
        InvalidSyntaxCase {
            pattern: r"/trailing\",
            base_url: Some("https://ironside.dev"),
            reason: "dangling escape backslash at end of pattern must throw TypeError",
        },
        InvalidSyntaxCase {
            pattern: "/empty/:",
            base_url: Some("https://ironside.dev"),
            reason: "empty group name after ':' must throw TypeError",
        },
        InvalidSyntaxCase {
            pattern: "/bad/:1abc",
            base_url: Some("https://ironside.dev"),
            reason: "group name starting with digit is not a valid JS identifier",
        },
        InvalidSyntaxCase {
            pattern: r"/unclosed/(\d+",
            base_url: Some("https://ironside.dev"),
            reason: "unclosed regexp group '(' must throw TypeError",
        },
        InvalidSyntaxCase {
            pattern: "/unclosed/{books",
            base_url: Some("https://ironside.dev"),
            reason: "unclosed brace group '{' must throw TypeError",
        },
        InvalidSyntaxCase {
            pattern: "/extra/books}",
            base_url: Some("https://ironside.dev"),
            reason: "unmatched closing brace '}' must throw TypeError",
        },
        InvalidSyntaxCase {
            pattern: "/dangling/?",
            base_url: Some("https://ironside.dev"),
            reason: "modifier '?' without preceding part must throw TypeError",
        },
        InvalidSyntaxCase {
            pattern: "/bad-regex/([a-z)",
            base_url: Some("https://ironside.dev"),
            reason: "malformed regexp character class must throw TypeError",
        },
        InvalidSyntaxCase {
            pattern: "/nested/(a(b))",
            base_url: Some("https://ironside.dev"),
            reason: "nested capturing group inside regexp group is forbidden by §2.2",
        },
        InvalidSyntaxCase {
            pattern: "/lookbehind/((?<=a)b)",
            base_url: Some("https://ironside.dev"),
            reason: "lookbehind assertion is unsupported in URLPattern regexp groups",
        },
        InvalidSyntaxCase {
            pattern: "/neg-lookbehind/((?<!a)b)",
            base_url: Some("https://ironside.dev"),
            reason: "negative lookbehind assertion is unsupported in URLPattern regexp groups",
        },
        InvalidSyntaxCase {
            pattern: "/named-re/((?<foo>a))",
            base_url: Some("https://ironside.dev"),
            reason: "ECMAScript named capturing group (?<name>...) is forbidden inside regexp group",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG URLPattern §2.1–§2.2 invalid syntax {:?} base={:?} ({}) [{} vectors]",
            case.pattern,
            case.base_url,
            case.reason,
            cases.len()
        );
    }
}
