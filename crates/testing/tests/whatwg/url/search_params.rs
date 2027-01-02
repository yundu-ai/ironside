//! WHATWG URL §1.3 Percent-encoding & §5–§6.2 `URLSearchParams` WPT acceptance vectors.

/// WHATWG URL §1.3 all 7 percent-encode sets boundary byte matrix
/// plus `application/x-www-form-urlencoded` and lenient percent-decode (16 vectors).
#[test]
#[ignore = "spec gap: WHATWG URL §1.3 — all 7 percent-encode sets boundary byte table and lenient percent-decode"]
fn url_1_3_all_seven_percent_encode_sets_boundary_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct EncodeSetCase {
        set: &'static str,
        input: &'static str,
        expected: &'static str,
    }

    let cases: &[EncodeSetCase] = &[
        // 1. C0 control percent-encode set: 0x00..=0x1F and > 0x7E; 0x20 and 0x7E stay unencoded.
        EncodeSetCase {
            set: "c0-control",
            input: "\x00\x1F ~\x7F",
            expected: "%00%1F ~%7F",
        },
        EncodeSetCase {
            set: "c0-control-utf8",
            input: "A中",
            expected: "A%E4%B8%AD",
        },
        // 2. fragment percent-encode set: C0 + SP, ", <, >, `.
        EncodeSetCase {
            set: "fragment",
            input: "a b\"c<d>e`f#'?",
            expected: "a%20b%22c%3Cd%3Ee%60f#'?",
        },
        // 3. query percent-encode set: C0 + SP, ", #, <, >; ' and ` stay unencoded.
        EncodeSetCase {
            set: "query",
            input: "a b\"c#d<e>f'g`h",
            expected: "a%20b%22c%23d%3Ce%3Ef'g`h",
        },
        // 4. special-query percent-encode set: query set + '.
        EncodeSetCase {
            set: "special-query",
            input: "a'b#c<d>`",
            expected: "a%27b%23c%3Cd%3E`",
        },
        // 5. path percent-encode set: query set + ?, `, {, }; / and : stay unencoded.
        EncodeSetCase {
            set: "path",
            input: "a/b:c?d`e{f}g",
            expected: "a/b:c%3Fd%60e%7Bf%7Dg",
        },
        // 6. userinfo percent-encode set: path set + /, :, ;, =, @, [..^, |.
        EncodeSetCase {
            set: "userinfo",
            input: "u:p@h/a;b=c[d]\\e^f|g",
            expected: "u%3Ap%40h%2Fa%3Bb%3Dc%5Bd%5D%5Ce%5Ef%7Cg",
        },
        EncodeSetCase {
            set: "userinfo-keeps-component-chars",
            input: "a$b%c&d+e,f",
            expected: "a$b%c&d+e,f",
        },
        // 7. component percent-encode set: userinfo set + $, %, &, +, ,.
        EncodeSetCase {
            set: "component",
            input: "a$b%c&d+e,f=g",
            expected: "a%24b%25c%26d%2Be%2Cf%3Dg",
        },
        EncodeSetCase {
            set: "component-keeps-unreserved",
            input: "Az09-._~!'()*",
            expected: "Az09-._~!'()*",
        },
        // application/x-www-form-urlencoded byte serializer.
        EncodeSetCase {
            set: "form-urlencoded",
            input: "a b*.-_~!'()",
            expected: "a+b*.-_%7E%21%27%28%29",
        },
        EncodeSetCase {
            set: "form-urlencoded-utf8",
            input: "中文 & +",
            expected: "%E4%B8%AD%E6%96%87+%26+%2B",
        },
        // Lenient percent-decode: valid hex decoded, invalid escapes preserved verbatim.
        EncodeSetCase {
            set: "percent-decode-lenient",
            input: "%2F%ZZ%2%20",
            expected: "/%ZZ%2 ",
        },
        EncodeSetCase {
            set: "percent-decode-lowercase-hex",
            input: "%61%62%63",
            expected: "abc",
        },
        EncodeSetCase {
            set: "percent-decode-invalid-utf8",
            input: "%FF%FEok",
            expected: "\u{FFFD}\u{FFFD}ok",
        },
        EncodeSetCase {
            set: "percent-decode-plus-preserved",
            input: "a+b%20c",
            expected: "a+b c",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG URL §1.3 percent-encode sets & lenient decode: {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG URL §5–§6.2 `URLSearchParams` construction (string / sequence / record),
/// `+` vs `%20` handling, and `application/x-www-form-urlencoded` serialization (12 vectors).
#[test]
#[ignore = "spec gap: WHATWG URL §5–§6.2 — URLSearchParams string/sequence/record constructors and serializer"]
fn url_5_6_search_params_construction_and_serialization_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct SearchParamsInitCase {
        kind: &'static str,
        init: &'static str,
        expected_serialized: Option<&'static str>,
    }

    let cases: &[SearchParamsInitCase] = &[
        SearchParamsInitCase {
            kind: "string-leading-qmark-single",
            init: "?a=hello+world&b=1",
            expected_serialized: Some("a=hello+world&b=1"),
        },
        SearchParamsInitCase {
            kind: "string-double-qmark-keeps-second",
            init: "??a=1",
            expected_serialized: Some("%3Fa=1"),
        },
        SearchParamsInitCase {
            kind: "string-percent20-normalizes-to-plus",
            init: "msg=hello%20world+ok",
            expected_serialized: Some("msg=hello+world+ok"),
        },
        SearchParamsInitCase {
            kind: "string-empty-segments-skipped",
            init: "&a=1&&b=2&",
            expected_serialized: Some("a=1&b=2"),
        },
        SearchParamsInitCase {
            kind: "string-flag-without-equals",
            init: "flag&k=v",
            expected_serialized: Some("flag=&k=v"),
        },
        SearchParamsInitCase {
            kind: "string-extra-equals-in-value",
            init: "expr=a=b=c",
            expected_serialized: Some("expr=a%3Db%3Dc"),
        },
        SearchParamsInitCase {
            kind: "string-empty-name",
            init: "=val",
            expected_serialized: Some("=val"),
        },
        SearchParamsInitCase {
            kind: "sequence-preserves-duplicates",
            init: r#"[["a","1"],["b","2"],["a","3"]]"#,
            expected_serialized: Some("a=1&b=2&a=3"),
        },
        SearchParamsInitCase {
            kind: "sequence-arity-mismatch-throws",
            init: r#"[["a","1","extra"]]"#,
            expected_serialized: None,
        },
        SearchParamsInitCase {
            kind: "sequence-singleton-throws",
            init: r#"[["only-key"]]"#,
            expected_serialized: None,
        },
        SearchParamsInitCase {
            kind: "record-basic",
            init: r#"{"a":"1","b":"hello world"}"#,
            expected_serialized: Some("a=1&b=hello+world"),
        },
        SearchParamsInitCase {
            kind: "record-special-bytes",
            init: r#"{"k":"a&b c*.-_~"}"#,
            expected_serialized: Some("k=a%26b+c*.-_%7E"),
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG URL §5–§6.2 URLSearchParams constructors & serializer: {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG URL §6.2 `URLSearchParams` methods: `size`, `append`, `set`,
/// `delete(name)` / `delete(name, value)`, `has(name)` / `has(name, value)`,
/// and UTF-16 code-unit `sort()` (14 vectors).
#[test]
#[ignore = "spec gap: WHATWG URL §6.2 — URLSearchParams size, delete(name, value), has(name, value), and UTF-16 code-unit sort()"]
fn url_6_2_search_params_mutations_size_delete_has_and_utf16_sort_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct SearchParamsOpCase {
        initial: &'static str,
        op: &'static str,
        expected: &'static str,
    }

    let cases: &[SearchParamsOpCase] = &[
        // size getter (counts duplicate names).
        SearchParamsOpCase {
            initial: "",
            op: "size",
            expected: "0",
        },
        SearchParamsOpCase {
            initial: "a=1&a=2&b=3",
            op: "size",
            expected: "3",
        },
        // append & set.
        SearchParamsOpCase {
            initial: "a=1",
            op: "append(a,2)",
            expected: "a=1&a=2",
        },
        SearchParamsOpCase {
            initial: "a=1&b=2&a=3",
            op: "set(a,x)",
            expected: "a=x&b=2",
        },
        SearchParamsOpCase {
            initial: "b=2",
            op: "set(a,x)",
            expected: "b=2&a=x",
        },
        // delete(name) vs delete(name, value).
        SearchParamsOpCase {
            initial: "a=1&b=2&a=3",
            op: "delete(a)",
            expected: "b=2",
        },
        SearchParamsOpCase {
            initial: "a=1&a=2&a=1&b=1",
            op: "delete(a,1)",
            expected: "a=2&b=1",
        },
        SearchParamsOpCase {
            initial: "a=1&a=2",
            op: "delete(a,9)",
            expected: "a=1&a=2",
        },
        // has(name) vs has(name, value).
        SearchParamsOpCase {
            initial: "a=1&a=2",
            op: "has(a)",
            expected: "true",
        },
        SearchParamsOpCase {
            initial: "a=1&a=2",
            op: "has(a,2)",
            expected: "true",
        },
        SearchParamsOpCase {
            initial: "a=1&a=2",
            op: "has(a,3)",
            expected: "false",
        },
        // sort() stability and UTF-16 code unit ordering (U+1F600 -> 0xD83D 0xDE00 < 0xFFFD).
        SearchParamsOpCase {
            initial: "b=1&a=2&a=1",
            op: "sort()",
            expected: "a=2&a=1&b=1",
        },
        SearchParamsOpCase {
            initial: "\u{FFFD}=1&\u{1F600}=2",
            op: "sort()",
            expected: "%F0%9F%98%80=2&%EF%BF%BD=1",
        },
        SearchParamsOpCase {
            initial: "\u{FEFF}=a&\u{10000}=b&\u{E000}=c",
            op: "sort()",
            expected: "%F0%90%80%80=b&%EE%80%80=c&%EF%BB%BF=a",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG URL §6.2 URLSearchParams mutations & UTF-16 sort: {case:?} [{} vectors]",
            cases.len()
        );
    }
}
