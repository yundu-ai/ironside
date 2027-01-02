//! WHATWG URL §3.5 Host & IDNA/Punycode WPT acceptance vectors.
//!
//! Aligned with WPT `url/resources/toascii.json` and host parser conformance vectors.

/// WHATWG URL §3.5 IPv4 parser: mixed radix (decimal/hex/octal), shorthand,
/// overflow, empty parts, and single vs double trailing dot (20 vectors).
#[test]
#[ignore = "spec gap: WHATWG URL §3.5 — IPv4 parser mixed radix, shorthand, overflow, empty segments, and trailing-dot rules"]
fn url_3_5_ipv4_parser_radix_overflow_and_trailing_dot_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct Ipv4Case {
        input: &'static str,
        expected: Option<&'static str>,
    }

    let cases: &[Ipv4Case] = &[
        // Shorthand & mixed radix (decimal, hex, octal).
        Ipv4Case {
            input: "127.1",
            expected: Some("127.0.0.1"),
        },
        Ipv4Case {
            input: "0x7f.0.0.01",
            expected: Some("127.0.0.1"),
        },
        Ipv4Case {
            input: "0177.0.0.1",
            expected: Some("127.0.0.1"),
        },
        Ipv4Case {
            input: "2130706433",
            expected: Some("127.0.0.1"),
        },
        Ipv4Case {
            input: "0x7f000001",
            expected: Some("127.0.0.1"),
        },
        Ipv4Case {
            input: "0X10.020.30",
            expected: Some("16.16.0.30"),
        },
        Ipv4Case {
            input: "1.2.65535",
            expected: Some("1.2.255.255"),
        },
        Ipv4Case {
            input: "0",
            expected: Some("0.0.0.0"),
        },
        Ipv4Case {
            input: "0xffffffff",
            expected: Some("255.255.255.255"),
        },
        // Single trailing dot is accepted; double trailing dot is rejected.
        Ipv4Case {
            input: "127.0.0.1.",
            expected: Some("127.0.0.1"),
        },
        Ipv4Case {
            input: "0x7f.1.",
            expected: Some("127.0.0.1"),
        },
        Ipv4Case {
            input: "127.0.0.1..",
            expected: None,
        },
        // Empty segments rejected.
        Ipv4Case {
            input: "127..0.1",
            expected: None,
        },
        Ipv4Case {
            input: ".127.0.0.1",
            expected: None,
        },
        // Overflow, >4 parts, and invalid octal/hex digits rejected.
        Ipv4Case {
            input: "256.0.0.1",
            expected: None,
        },
        Ipv4Case {
            input: "1.2.65536",
            expected: None,
        },
        Ipv4Case {
            input: "4294967296",
            expected: None,
        },
        Ipv4Case {
            input: "1.2.3.4.5",
            expected: None,
        },
        Ipv4Case {
            input: "08.0.0.1",
            expected: None,
        },
        Ipv4Case {
            input: "0xgg.0.0.1",
            expected: None,
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG URL §3.5 IPv4 host parser: {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG URL §3.5 IPv6 parser: longest-leftmost zero compression, embedded IPv4,
/// and invalid syntax/character rejection (17 vectors).
#[test]
#[ignore = "spec gap: WHATWG URL §3.5 — IPv6 parser compression, embedded IPv4, and invalid syntax rejection"]
fn url_3_5_ipv6_parser_compression_embedded_ipv4_and_errors_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct Ipv6Case {
        input: &'static str,
        expected: Option<&'static str>,
    }

    let cases: &[Ipv6Case] = &[
        // Full compression & longest-leftmost run selection.
        Ipv6Case {
            input: "[2001:0db8:0000:0000:0000:0000:0000:0001]",
            expected: Some("[2001:db8::1]"),
        },
        Ipv6Case {
            input: "[0:0:0:0:0:0:0:0]",
            expected: Some("[::]"),
        },
        Ipv6Case {
            input: "[0:0:0:0:0:0:0:1]",
            expected: Some("[::1]"),
        },
        Ipv6Case {
            input: "[1:0:0:2:0:0:0:3]",
            expected: Some("[1:0:0:2::3]"),
        },
        Ipv6Case {
            input: "[1:0:0:2:3:0:0:4]",
            expected: Some("[1::2:3:0:0:4]"),
        },
        Ipv6Case {
            input: "[1:0:2:3:4:5:6:7]",
            expected: Some("[1:0:2:3:4:5:6:7]"),
        },
        // Embedded IPv4 in trailing 32 bits.
        Ipv6Case {
            input: "[::ffff:192.0.2.128]",
            expected: Some("[::ffff:c000:280]"),
        },
        Ipv6Case {
            input: "[64:ff9b::192.0.2.33]",
            expected: Some("[64:ff9b::c000:221]"),
        },
        Ipv6Case {
            input: "[0:0:0:0:0:0:127.0.0.1]",
            expected: Some("[::7f00:1]"),
        },
        // Invalid syntax, zone IDs, illegal characters, and malformed embedded IPv4.
        Ipv6Case {
            input: "[1::2::3]",
            expected: None,
        },
        Ipv6Case {
            input: "[1:2:3:4:5:6:7:8:9]",
            expected: None,
        },
        Ipv6Case {
            input: "[12345::1]",
            expected: None,
        },
        Ipv6Case {
            input: "[::1",
            expected: None,
        },
        Ipv6Case {
            input: "[::g]",
            expected: None,
        },
        Ipv6Case {
            input: "[fe80::1%25eth0]",
            expected: None,
        },
        Ipv6Case {
            input: "[::ffff:256.0.0.1]",
            expected: None,
        },
        Ipv6Case {
            input: "[::ffff:01.0.0.1]",
            expected: None,
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG URL §3.5 IPv6 host parser: {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG URL §3.5 IDNA UTS #46 (`ToASCII`): Punycode roundtrip, `CheckHyphens`,
/// `CheckBidi`, and forbidden domain code points (18 vectors).
#[test]
#[ignore = "spec gap: WHATWG URL §3.5 — IDNA UTS #46 ToASCII, CheckHyphens, CheckBidi, Punycode roundtrip, and forbidden domain code points"]
fn url_3_5_idna_uts46_punycode_and_forbidden_domain_vectors() {
    #[derive(Debug)]
    #[allow(dead_code)]
    struct IdnaCase {
        input: &'static str,
        check_hyphens: bool,
        expected: Option<&'static str>,
    }

    let cases: &[IdnaCase] = &[
        // Case folding, ideographic full stop, and non-transitional UTS #46 Punycode.
        IdnaCase {
            input: "EXAMPLE.COM",
            check_hyphens: false,
            expected: Some("example.com"),
        },
        IdnaCase {
            input: "a\u{3002}b\u{3002}c",
            check_hyphens: false,
            expected: Some("a.b.c"),
        },
        IdnaCase {
            input: "bücher.example",
            check_hyphens: false,
            expected: Some("xn--bcher-kva.example"),
        },
        IdnaCase {
            input: "xn--bcher-kva.example",
            check_hyphens: false,
            expected: Some("xn--bcher-kva.example"),
        },
        IdnaCase {
            input: "例子.测试",
            check_hyphens: false,
            expected: Some("xn--fsqu00a.xn--0zwm56d"),
        },
        IdnaCase {
            input: "straße.de",
            check_hyphens: false,
            expected: Some("xn--strae-oqa.de"),
        },
        IdnaCase {
            input: "faß.de",
            check_hyphens: false,
            expected: Some("xn--fa-hia.de"),
        },
        // CheckHyphens: URL parser uses false; strict ToASCII rejects leading/trailing & 3-4 hyphens.
        IdnaCase {
            input: "-a-.example",
            check_hyphens: false,
            expected: Some("-a-.example"),
        },
        IdnaCase {
            input: "-a.example",
            check_hyphens: true,
            expected: None,
        },
        IdnaCase {
            input: "a-.example",
            check_hyphens: true,
            expected: None,
        },
        IdnaCase {
            input: "ab--cd.example",
            check_hyphens: true,
            expected: None,
        },
        // CheckBidi: valid pure RTL label vs illegal mixed RTL+LTR label.
        IdnaCase {
            input: "\u{05D0}\u{05D1}.example",
            check_hyphens: false,
            expected: Some("xn--4dbc.example"),
        },
        IdnaCase {
            input: "\u{05D0}a.example",
            check_hyphens: false,
            expected: None,
        },
        // Forbidden domain code points & malformed Punycode labels.
        IdnaCase {
            input: "bad host",
            check_hyphens: false,
            expected: None,
        },
        IdnaCase {
            input: "a%20b.example",
            check_hyphens: false,
            expected: None,
        },
        IdnaCase {
            input: "a#b.example",
            check_hyphens: false,
            expected: None,
        },
        IdnaCase {
            input: "a^b|c.example",
            check_hyphens: false,
            expected: None,
        },
        IdnaCase {
            input: "xn--a-.example",
            check_hyphens: false,
            expected: None,
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "WHATWG URL §3.5 IDNA UTS #46 domain-to-ASCII: {case:?} [{} vectors]",
            cases.len()
        );
    }
}
