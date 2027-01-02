//! WHATWG Infra §4.4 Byte sequences, §4.5 Code points, §4.6 Strings, and §7 Forgiving base64
//! WPT-grade spec-gap conformance matrices (Option A `#[ignore]`).

/// WHATWG Infra §4.5 Code points: surrogate, scalar value, noncharacter, ASCII, C0 control,
/// control, ASCII whitespace (`\t\n\x0C\r `), and ASCII digit/hex/alpha/alphanumeric predicates.
#[test]
#[ignore = "spec gap: WHATWG Infra §4.5 code point classification predicates not yet implemented in ironside-core"]
fn infra_4_5_code_point_predicates_matrix() {
    const SURR: u16 = 1 << 0;
    const SCALAR: u16 = 1 << 1;
    const NONCHAR: u16 = 1 << 2;
    const ASCII: u16 = 1 << 3;
    const C0: u16 = 1 << 4;
    const WS: u16 = 1 << 5;
    const DIGIT: u16 = 1 << 6;
    const HEX: u16 = 1 << 7;
    const ALPHA: u16 = 1 << 8;
    const ALNUM: u16 = 1 << 9;

    // (code_point, expected_class_mask, normative_note)
    let cases: &[(u32, u16, &str)] = &[
        (
            0x0000,
            SCALAR | ASCII | C0,
            "NUL: C0 control, not whitespace",
        ),
        (0x0009, SCALAR | ASCII | C0 | WS, "HT: ASCII whitespace"),
        (0x000A, SCALAR | ASCII | C0 | WS, "LF: ASCII whitespace"),
        (
            0x000B,
            SCALAR | ASCII | C0,
            "VT: strictly NOT ASCII whitespace",
        ),
        (0x000C, SCALAR | ASCII | C0 | WS, "FF: ASCII whitespace"),
        (0x000D, SCALAR | ASCII | C0 | WS, "CR: ASCII whitespace"),
        (0x001F, SCALAR | ASCII | C0, "US: last C0 control"),
        (
            0x0020,
            SCALAR | ASCII | WS,
            "SPACE: ASCII whitespace, not C0",
        ),
        (
            0x0030,
            SCALAR | ASCII | DIGIT | HEX | ALNUM,
            "'0': ASCII digit/hex/alnum",
        ),
        (
            0x0039,
            SCALAR | ASCII | DIGIT | HEX | ALNUM,
            "'9': ASCII digit/hex/alnum",
        ),
        (
            0x0041,
            SCALAR | ASCII | HEX | ALPHA | ALNUM,
            "'A': ASCII upper hex/alpha",
        ),
        (
            0x0046,
            SCALAR | ASCII | HEX | ALPHA | ALNUM,
            "'F': ASCII upper hex/alpha",
        ),
        (
            0x0047,
            SCALAR | ASCII | ALPHA | ALNUM,
            "'G': ASCII alpha, not hex",
        ),
        (
            0x0066,
            SCALAR | ASCII | HEX | ALPHA | ALNUM,
            "'f': ASCII lower hex/alpha",
        ),
        (
            0x0067,
            SCALAR | ASCII | ALPHA | ALNUM,
            "'g': ASCII alpha, not hex",
        ),
        (0x007F, SCALAR | ASCII, "DEL: ASCII control, not C0"),
        (0x0080, SCALAR, "U+0080: C1 control, not ASCII"),
        (0x00A0, SCALAR, "NBSP: strictly NOT ASCII whitespace"),
        (0xD7FF, SCALAR, "last BMP scalar before surrogates"),
        (0xD800, SURR, "leading surrogate start: NOT scalar value"),
        (0xDBFF, SURR, "leading surrogate end"),
        (0xDC00, SURR, "trailing surrogate start"),
        (0xDFFF, SURR, "trailing surrogate end"),
        (0xE000, SCALAR, "first scalar after surrogates"),
        (
            0xFDD0,
            SCALAR | NONCHAR,
            "noncharacter block start (0xFDD0..=0xFDEF)",
        ),
        (0xFDEF, SCALAR | NONCHAR, "noncharacter block end"),
        (0xFFFE, SCALAR | NONCHAR, "BMP noncharacter U+FFFE"),
        (
            0x10FFFF,
            SCALAR | NONCHAR,
            "plane-16 noncharacter (66 total)",
        ),
    ];

    if let Some(&(cp, mask, note)) = cases.first() {
        unimplemented!(
            "validate WHATWG Infra §4.5 code point U+{cp:04X} (mask=0x{mask:03X}, {note}) [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Infra §4.4 Byte sequences: byte lowercase/uppercase, byte-case-insensitive match,
/// prefix/suffix, byte-less-than comparison, and isomorphic decode.
#[test]
#[ignore = "spec gap: WHATWG Infra §4.4 byte sequence operations not yet implemented in ironside-core"]
fn infra_4_4_byte_sequence_operations_matrix() {
    let case_vectors: &[(&[u8], &[u8], &[u8])] = &[
        (b"", b"", b""),
        (b"Content-Type", b"content-type", b"CONTENT-TYPE"),
        (b"HTTP/1.1 200 OK", b"http/1.1 200 ok", b"HTTP/1.1 200 OK"),
        // Non-ASCII bytes 0x80..=0xFF MUST remain untouched (e.g. Latin-1 0xC9/0xE9).
        (b"Caf\xC9\xE9\xFF", b"caf\xC9\xE9\xFF", b"CAF\xC9\xE9\xFF"),
    ];
    let ci_match_vectors: &[(&[u8], &[u8], bool)] = &[
        (b"Transfer-Encoding", b"transfer-encoding", true),
        (b"CHUNKED", b"chunked", true),
        (b"\xC3\x89", b"\xC3\xA9", false), // UTF-8 É vs é: not ASCII case-folded
        (b"abc", b"abcd", false),
    ];
    let prefix_suffix_vectors: &[(&[u8], &[u8], bool, bool)] = &[
        (b"hello", b"", true, true),
        (b"hello", b"hel", true, false),
        (b"hello", b"llo", false, true),
        (b"hi", b"high", false, false),
    ];
    let byte_lt_vectors: &[(&[u8], &[u8], bool)] = &[
        (b"", b"", false),
        (b"", b"\x00", true),
        (b"a", b"ab", true),
        (b"Z", b"a", true),
        (b"\x7F", b"\x80", true), // unsigned byte order: 0x7F < 0x80
        (b"\x80", b"\xFF", true),
        (b"b", b"a", false),
    ];
    let iso_decode_vectors: &[(&[u8], &str)] = &[
        (&[], ""),
        (&[0x00, 0x41, 0x7F], "\u{0000}A\u{007F}"),
        (&[0x80, 0xA0, 0xFF], "\u{0080}\u{00A0}\u{00FF}"),
    ];

    unimplemented!(
        "validate WHATWG Infra §4.4 byte sequences (case={}, ci={}, affixes={}, lt={}, iso_decode={})",
        case_vectors.len(),
        ci_match_vectors.len(),
        prefix_suffix_vectors.len(),
        byte_lt_vectors.len(),
        iso_decode_vectors.len()
    );
}

/// WHATWG Infra §4.6 Strings: isomorphic encode, ASCII case transforms & matching,
/// byte-less-than vs code-unit-less-than, newline stripping/normalization, whitespace
/// trimming/collapsing, code point collection, splitting, concatenation, and lone-surrogate
/// scalar value string conversion (`U+FFFD`).
#[test]
#[ignore = "spec gap: WHATWG Infra §4.6 string normalization, splitting, and scalar conversion not yet implemented in ironside-core"]
fn infra_4_6_string_transforms_splitting_and_scalar_conversion_matrix() {
    let iso_encode: &[(&str, Option<&[u8]>)] = &[
        ("", Some(&[])),
        ("\u{0000}A\u{00FF}", Some(&[0x00, 0x41, 0xFF])),
        ("\u{0100}", None),
        ("€", None),
        ("😀", None),
    ];
    // ASCII case folding MUST NOT fold Unicode Kelvin sign U+212A ('K') or Latin-1 'É'.
    let ascii_case: &[(&str, &str, &str, bool)] = &[
        ("AbC-123", "abc-123", "ABC-123", true),
        ("\u{212A}", "\u{212A}", "\u{212A}", false), // 'K' != 'k' under ASCII CI match
        ("É", "É", "É", false),
    ];
    // UTF-16 code-unit order: U+10000 (0xD800, 0xDC00) < U+FF00 (0xFF00), opposite of scalar/UTF-8.
    let code_unit_lt: &[(&str, &str, bool)] = &[
        ("A", "a", true),
        ("abc", "abcd", true),
        ("\u{10000}", "\u{FF00}", true),
        ("\u{FF00}", "\u{10000}", false),
    ];
    let newlines: &[(&str, &str, &str)] = &[
        // (input, strip_newlines, normalize_newlines)
        ("a\r\nb\rc\nd", "abcd", "a\nb\nc\nd"),
        ("\r\r\n\n\r", "", "\n\n\n\n"),
        (
            "x\u{0085}y\u{2028}z",
            "x\u{0085}y\u{2028}z",
            "x\u{0085}y\u{2028}z",
        ),
    ];
    let whitespace: &[(&str, &str, &str)] = &[
        // (input, strip_leading_and_trailing, strip_and_collapse)
        ("  \t a \r\n\x0C b  ", "a \r\n\x0C b", "a b"),
        (" \t\r\n\x0C ", "", ""),
        (
            "\u{000B}a  b\u{00A0}",
            "\u{000B}a  b\u{00A0}",
            "\u{000B}a b\u{00A0}",
        ),
    ];
    // Collect a sequence of ASCII digits from start of input: (input, collected, remaining_pos)
    let collect_digits: &[(&str, &str, usize)] =
        &[("12345abc", "12345", 5), ("abc123", "", 0), ("", "", 0)];
    let strictly_split_comma: &[(&str, &[&str])] = &[
        ("", &[""]),
        (",", &["", ""]),
        ("a,,b,", &["a", "", "b", ""]),
    ];
    let split_ws: &[(&str, &[&str])] = &[
        ("", &[]),
        ("  \t\r\n\x0C ", &[]),
        (" a \t\r\n b\x0Cc ", &["a", "b", "c"]),
        ("a\u{000B}b\u{00A0}c", &["a\u{000B}b\u{00A0}c"]),
    ];
    // WHATWG Infra §4.6 split on commas: trailing ',' at EOF does NOT emit a trailing empty token.
    let split_commas: &[(&str, &[&str])] = &[
        ("", &[]),
        (",", &[""]),
        ("a, b,", &["a", "b"]),
        ("a, b, ", &["a", "b", ""]),
        (" , a , , b ", &["", "a", "", "b"]),
    ];
    let concatenate: &[(&[&str], &str, &str)] = &[
        (&[], ",", ""),
        (&["only"], ",", "only"),
        (&["a", "b", "c"], ", ", "a, b, c"),
        (&["a", "", "b"], "-", "a--b"),
    ];
    let scalar_value_string: &[(&[u16], &str)] = &[
        (&[], ""),
        (&[0xD83D, 0xDE00], "😀"),
        (&[0xD800, 0x0041, 0xDC00], "\u{FFFD}A\u{FFFD}"),
        (&[0xDC00, 0xD800], "\u{FFFD}\u{FFFD}"),
        (&[0xD800, 0xD83D, 0xDE00], "\u{FFFD}😀"),
    ];

    unimplemented!(
        "validate WHATWG Infra §4.6 strings (iso={}, case={}, lt={}, nl={}, ws={}, collect={}, strict={}, split_ws={}, commas={}, concat={}, scalar={})",
        iso_encode.len(),
        ascii_case.len(),
        code_unit_lt.len(),
        newlines.len(),
        whitespace.len(),
        collect_digits.len(),
        strictly_split_comma.len(),
        split_ws.len(),
        split_commas.len(),
        concatenate.len(),
        scalar_value_string.len()
    );
}

/// WHATWG Infra §7 Forgiving base64 decode and encode conformance matrix:
/// ASCII whitespace stripping, `=` padding rules, `len % 4 == 1` rejection,
/// non-zero trailing bits discarded per Infra §7 step 9, and invalid character rejection.
#[test]
#[ignore = "spec gap: WHATWG Infra §7 forgiving-base64 decode/encode not yet implemented in ironside-core"]
fn infra_7_forgiving_base64_decode_and_encode_matrix() {
    #[derive(Debug)]
    struct Base64DecodeCase {
        input: &'static str,
        expected: Option<&'static [u8]>,
        note: &'static str,
    }

    let decode_cases: &[Base64DecodeCase] = &[
        Base64DecodeCase {
            input: "",
            expected: Some(b""),
            note: "empty input decodes to empty byte sequence",
        },
        Base64DecodeCase {
            input: " \t\n\x0C\r ",
            expected: Some(b""),
            note: "ASCII whitespace-only input strips to empty",
        },
        Base64DecodeCase {
            input: "SGVs bG8=",
            expected: Some(b"Hello"),
            note: "ASCII spaces stripped before length/padding checks",
        },
        Base64DecodeCase {
            input: "SG\tVs\nbG\x0C8\r=",
            expected: Some(b"Hello"),
            note: "all 5 ASCII whitespace code points stripped",
        },
        Base64DecodeCase {
            input: "SGVsbG8",
            expected: Some(b"Hello"),
            note: "unpadded len % 4 == 3 accepted",
        },
        Base64DecodeCase {
            input: "Zg",
            expected: Some(b"f"),
            note: "unpadded len % 4 == 2 accepted",
        },
        Base64DecodeCase {
            input: "Zg==",
            expected: Some(b"f"),
            note: "padded len % 4 == 0 with '==' stripped",
        },
        Base64DecodeCase {
            input: "AB",
            expected: Some(&[0x00]),
            note: "non-zero trailing 4 bits discarded per Infra §7 step 9",
        },
        Base64DecodeCase {
            input: "AAB",
            expected: Some(&[0x00, 0x00]),
            note: "non-zero trailing 2 bits discarded per Infra §7 step 9",
        },
        Base64DecodeCase {
            input: "A",
            expected: None,
            note: "len % 4 == 1 MUST fail",
        },
        Base64DecodeCase {
            input: "ABCDE",
            expected: None,
            note: "len % 4 == 1 after whitespace strip MUST fail",
        },
        Base64DecodeCase {
            input: "AA=",
            expected: None,
            note: "padding '=' when len % 4 != 0 is NOT stripped and MUST fail",
        },
        Base64DecodeCase {
            input: "A===",
            expected: None,
            note: "3 '=' pads leaves trailing '=' after stripping 2 -> MUST fail",
        },
        Base64DecodeCase {
            input: "====",
            expected: None,
            note: "4 '=' pads leaves '==' -> MUST fail",
        },
        Base64DecodeCase {
            input: "SGVs\u{000B}bG8=",
            expected: None,
            note: "U+000B VT is NOT ASCII whitespace -> MUST fail",
        },
        Base64DecodeCase {
            input: "SGVs\u{00A0}bG8=",
            expected: None,
            note: "U+00A0 NBSP is NOT ASCII whitespace -> MUST fail",
        },
        Base64DecodeCase {
            input: "AB-_",
            expected: None,
            note: "URL-safe base64 '-' and '_' are invalid in Infra §7 -> MUST fail",
        },
    ];

    let encode_cases: &[(&[u8], &str)] = &[
        (b"", ""),
        (b"f", "Zg=="),
        (b"fo", "Zm8="),
        (b"foo", "Zm9v"),
        (b"Hello", "SGVsbG8="),
        (&[0x00, 0xFF, 0x80], "AP+A"),
    ];

    if let Some(c) = decode_cases.first() {
        unimplemented!(
            "validate WHATWG Infra §7 forgiving-base64 decode {:?} -> {:?} ({}) [{} decode, {} encode vectors]",
            c.input,
            c.expected,
            c.note,
            decode_cases.len(),
            encode_cases.len()
        );
    }
}
