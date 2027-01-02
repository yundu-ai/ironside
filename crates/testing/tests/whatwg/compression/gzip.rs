//! WHATWG Compression §3 `CompressionFormat` enum and RFC 1952 `gzip` WPT-level
//! spec-gap conformance matrices (Option A `#[ignore]`).

/// Minimal valid RFC 1952 gzip of empty payload:
/// header(10) + empty fixed-Huffman deflate(2: 0x03 0x00) + crc32(0) + isize(0).
const EMPTY_GZIP: &[u8] = &[
    0x1F, 0x8B, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00,
];

/// Valid RFC 1952 gzip of `b"hi"` using RFC 1951 stored block (CRC32=0xD8932AAC, ISIZE=2).
const HI_GZIP: &[u8] = &[
    0x1F, 0x8B, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x01, 0x02, 0x00, 0xFD, 0xFF, b'h',
    b'i', 0xAC, 0x2A, 0x93, 0xD8, 0x02, 0x00, 0x00, 0x00,
];

/// Valid RFC 1952 gzip of `b"ex"` with `FEXTRA` (0x04) subfield `AB` + 2 bytes `xy`.
const FEXTRA_GZIP: &[u8] = &[
    0x1F, 0x8B, 0x08, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x06, 0x00, 0x41, 0x42, 0x02, 0x00,
    0x78, 0x79, 0x4B, 0xAD, 0x00, 0x00, 0x13, 0x74, 0x8D, 0x07, 0x02, 0x00, 0x00, 0x00,
];

/// Valid RFC 1952 gzip of `b"fn"` with `FNAME` (0x08) `"test.txt\0"`.
const FNAME_GZIP: &[u8] = &[
    0x1F, 0x8B, 0x08, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x74, 0x65, 0x73, 0x74, 0x2E, 0x74,
    0x78, 0x74, 0x00, 0x4B, 0xCB, 0x03, 0x00, 0x81, 0x92, 0x74, 0xD8, 0x02, 0x00, 0x00, 0x00,
];

/// Valid RFC 1952 gzip of `b"fc"` with `FCOMMENT` (0x10) `"wpt-note\0"`.
const FCOMMENT_GZIP: &[u8] = &[
    0x1F, 0x8B, 0x08, 0x10, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x77, 0x70, 0x74, 0x2D, 0x6E, 0x6F,
    0x74, 0x65, 0x00, 0x4B, 0x4B, 0x06, 0x00, 0x3C, 0xEE, 0xC5, 0xA6, 0x02, 0x00, 0x00, 0x00,
];

/// Valid RFC 1952 gzip of `b"hc"` with `FHCRC` (0x02) header CRC-16 (`0xC990`).
const FHCRC_GZIP: &[u8] = &[
    0x1F, 0x8B, 0x08, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x90, 0xC9, 0xCB, 0x48, 0x06, 0x00,
    0xB2, 0xC3, 0x46, 0x38, 0x02, 0x00, 0x00, 0x00,
];

/// Corrupted `FHCRC` (0x02): header CRC-16 LSB flipped (`0x90` -> `0x91`).
const BAD_FHCRC_GZIP: &[u8] = &[
    0x1F, 0x8B, 0x08, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x91, 0xC9, 0xCB, 0x48, 0x06, 0x00,
    0xB2, 0xC3, 0x46, 0x38, 0x02, 0x00, 0x00, 0x00,
];

/// Valid RFC 1952 gzip of `b"ok"` with all five legal flags (`FLG=0x1F`):
/// `FTEXT` + `FHCRC` + `FEXTRA` + `FNAME` + `FCOMMENT`.
const ALL_OPT_HEADERS_GZIP: &[u8] = &[
    0x1F, 0x8B, 0x08, 0x1F, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x02, 0x00, 0x58, 0x31, 0x61, 0x2E,
    0x62, 0x69, 0x6E, 0x00, 0x63, 0x00, 0x68, 0x6F, 0xCB, 0xCF, 0x06, 0x00, 0x47, 0xDD, 0xDC, 0x79,
    0x02, 0x00, 0x00, 0x00,
];

/// Two concatenated RFC 1952 members: `gzip("hello ") || gzip("world")` -> `b"hello world"`.
const CONCAT_TWO_MEMBERS_GZIP: &[u8] = &[
    0x1F, 0x8B, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xCB, 0x48, 0xCD, 0xC9, 0xC9, 0x57,
    0x00, 0x00, 0xF6, 0xF9, 0x81, 0xED, 0x06, 0x00, 0x00, 0x00, 0x1F, 0x8B, 0x08, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0xFF, 0x2B, 0xCF, 0x2F, 0xCA, 0x49, 0x01, 0x00, 0x43, 0x11, 0x77, 0x3A, 0x05,
    0x00, 0x00, 0x00,
];

/// Two concatenated RFC 1952 members where the first member is empty and the second is `b"hi"`.
const CONCAT_EMPTY_THEN_HI_GZIP: &[u8] = &[
    0x1F, 0x8B, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00,
    0x00, 0x00, 0x00, 0x00, 0x1F, 0x8B, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x01, 0x02,
    0x00, 0xFD, 0xFF, b'h', b'i', 0xAC, 0x2A, 0x93, 0xD8, 0x02, 0x00, 0x00, 0x00,
];

/// WHATWG Compression §3 `CompressionFormat` enum validation matrix (20 vectors).
#[test]
#[ignore = "spec gap: WHATWG Compression §3 CompressionFormat enum & constructor validation not yet implemented"]
fn compression_3_format_enum_validation_vectors() {
    #[derive(Debug)]
    struct FormatCase {
        label: &'static str,
        valid: bool,
        note: &'static str,
    }

    let cases: &[FormatCase] = &[
        FormatCase {
            label: "gzip",
            valid: true,
            note: "RFC 1952 gzip member stream",
        },
        FormatCase {
            label: "deflate",
            valid: true,
            note: "RFC 1950 zlib-wrapped DEFLATE",
        },
        FormatCase {
            label: "deflate-raw",
            valid: true,
            note: "RFC 1951 raw DEFLATE stream",
        },
        FormatCase {
            label: "brotli",
            valid: true,
            note: "RFC 7932 Brotli compressed stream",
        },
        FormatCase {
            label: "",
            valid: false,
            note: "empty string MUST throw TypeError",
        },
        FormatCase {
            label: " gzip",
            valid: false,
            note: "leading ASCII space MUST NOT be trimmed -> TypeError",
        },
        FormatCase {
            label: "gzip ",
            valid: false,
            note: "trailing ASCII space MUST NOT be trimmed -> TypeError",
        },
        FormatCase {
            label: "\tdeflate\n",
            valid: false,
            note: "surrounding ASCII tab/LF whitespace MUST throw TypeError",
        },
        FormatCase {
            label: "\u{00A0}gzip",
            valid: false,
            note: "leading U+00A0 NBSP MUST throw TypeError",
        },
        FormatCase {
            label: "GZIP",
            valid: false,
            note: "WebIDL enum values are case-sensitive -> TypeError",
        },
        FormatCase {
            label: "Deflate",
            valid: false,
            note: "mixed-case label MUST throw TypeError",
        },
        FormatCase {
            label: "DEFLATE-RAW",
            valid: false,
            note: "uppercase deflate-raw MUST throw TypeError",
        },
        FormatCase {
            label: "Brotli",
            valid: false,
            note: "capitalized brotli MUST throw TypeError",
        },
        FormatCase {
            label: "gz\u{0130}p",
            valid: false,
            note: "non-ASCII Turkish dotted I MUST throw TypeError",
        },
        FormatCase {
            label: "\u{FF47}\u{FF5A}\u{FF49}\u{FF50}",
            valid: false,
            note: "fullwidth ASCII lookalike 'ｇｚｉｐ' MUST throw TypeError",
        },
        FormatCase {
            label: "gzip\u{200B}",
            valid: false,
            note: "trailing zero-width space U+200B MUST throw TypeError",
        },
        FormatCase {
            label: "deflate_raw",
            valid: false,
            note: "underscore instead of hyphen MUST throw TypeError",
        },
        FormatCase {
            label: "br",
            valid: false,
            note: "HTTP Content-Encoding token 'br' is NOT a CompressionFormat",
        },
        FormatCase {
            label: "x-gzip",
            valid: false,
            note: "legacy HTTP token 'x-gzip' MUST throw TypeError",
        },
        FormatCase {
            label: "zstd",
            valid: false,
            note: "unsupported algorithm (zstd/lz4/bzip2/identity) MUST throw TypeError",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "validate CompressionStream/DecompressionStream format {:?} (valid={}, {}) [{} vectors]",
            case.label,
            case.valid,
            case.note,
            cases.len()
        );
    }
}

/// WHATWG Compression §3 `gzip` (RFC 1952) valid optional headers, concatenated
/// members, and ISIZE mod `2^32` boundary vectors (11 vectors).
#[test]
#[ignore = "spec gap: WHATWG Compression §3 gzip RFC 1952 optional headers & multi-member decompression not yet implemented"]
fn compression_3_gzip_rfc1952_optional_headers_and_concat_vectors() {
    #[derive(Debug)]
    struct GzipValidCase {
        name: &'static str,
        compressed: &'static [u8],
        expected_plain: &'static [u8],
        isize_mod_2_32_note: &'static str,
    }

    let cases: &[GzipValidCase] = &[
        GzipValidCase {
            name: "valid empty gzip member",
            compressed: EMPTY_GZIP,
            expected_plain: b"",
            isize_mod_2_32_note: "ISIZE=0",
        },
        GzipValidCase {
            name: "valid stored-block gzip payload 'hi'",
            compressed: HI_GZIP,
            expected_plain: b"hi",
            isize_mod_2_32_note: "ISIZE=2",
        },
        GzipValidCase {
            name: "valid gzip with FTEXT (FLG=0x01) advisory flag",
            compressed: &[
                0x1F, 0x8B, 0x08, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x03, 0x00, 0x00, 0x00,
                0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
            ],
            expected_plain: b"",
            isize_mod_2_32_note: "FTEXT must not alter binary output",
        },
        GzipValidCase {
            name: "valid gzip with FEXTRA (FLG=0x04) subfield",
            compressed: FEXTRA_GZIP,
            expected_plain: b"ex",
            isize_mod_2_32_note: "ISIZE=2 after skipping XLEN+extra",
        },
        GzipValidCase {
            name: "valid gzip with FNAME (FLG=0x08) NUL-terminated string",
            compressed: FNAME_GZIP,
            expected_plain: b"fn",
            isize_mod_2_32_note: "ISIZE=2 after skipping FNAME",
        },
        GzipValidCase {
            name: "valid gzip with FCOMMENT (FLG=0x10) NUL-terminated string",
            compressed: FCOMMENT_GZIP,
            expected_plain: b"fc",
            isize_mod_2_32_note: "ISIZE=2 after skipping FCOMMENT",
        },
        GzipValidCase {
            name: "valid gzip with FHCRC (FLG=0x02) header CRC-16",
            compressed: FHCRC_GZIP,
            expected_plain: b"hc",
            isize_mod_2_32_note: "CRC16(header[0..10]) == 0xC990",
        },
        GzipValidCase {
            name: "valid gzip with all optional headers combined (FLG=0x1F)",
            compressed: ALL_OPT_HEADERS_GZIP,
            expected_plain: b"ok",
            isize_mod_2_32_note: "FEXTRA -> FNAME -> FCOMMENT -> FHCRC order",
        },
        GzipValidCase {
            name: "valid concatenated two non-empty gzip members",
            compressed: CONCAT_TWO_MEMBERS_GZIP,
            expected_plain: b"hello world",
            isize_mod_2_32_note: "each member verifies its own CRC32 & ISIZE",
        },
        GzipValidCase {
            name: "valid concatenated empty member followed by 'hi' member",
            compressed: CONCAT_EMPTY_THEN_HI_GZIP,
            expected_plain: b"hi",
            isize_mod_2_32_note: "member 1 ISIZE=0, member 2 ISIZE=2",
        },
        GzipValidCase {
            name: "RFC 1952 ISIZE modulo 2^32 wraparound semantic boundary (4 GiB stream)",
            compressed: EMPTY_GZIP,
            expected_plain: b"",
            isize_mod_2_32_note: "streaming decompressor MUST compare (uncompressed_bytes % 2^32) == ISIZE without u32 overflow",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "decompress valid gzip vector {:?} ({} bytes -> {} plain, {}) [{} vectors]",
            case.name,
            case.compressed.len(),
            case.expected_plain.len(),
            case.isize_mod_2_32_note,
            cases.len()
        );
    }
}

/// WHATWG Compression §3 `gzip` (RFC 1952) corruption, reserved flags,
/// truncation, and trailing-garbage rejection vectors (15 vectors).
#[test]
#[ignore = "spec gap: WHATWG Compression §3 gzip RFC 1952 error rejection not yet implemented"]
fn compression_3_gzip_rfc1952_corruption_and_truncation_vectors() {
    #[derive(Debug)]
    struct GzipErrorCase {
        name: &'static str,
        compressed: &'static [u8],
        reason: &'static str,
    }

    let cases: &[GzipErrorCase] = &[
        GzipErrorCase {
            name: "bad magic ID1 (0x1E 0x8B)",
            compressed: &[
                0x1E, 0x8B, 0x08, 0x00, 0, 0, 0, 0, 0, 0xFF, 0x03, 0x00, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            reason: "ID1 != 0x1F",
        },
        GzipErrorCase {
            name: "bad magic ID2 (0x1F 0x8C)",
            compressed: &[
                0x1F, 0x8C, 0x08, 0x00, 0, 0, 0, 0, 0, 0xFF, 0x03, 0x00, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            reason: "ID2 != 0x8B",
        },
        GzipErrorCase {
            name: "unsupported CM=9",
            compressed: &[
                0x1F, 0x8B, 0x09, 0x00, 0, 0, 0, 0, 0, 0xFF, 0x03, 0x00, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            reason: "CM != 8 (DEFLATE)",
        },
        GzipErrorCase {
            name: "reserved FLG bit 5 (0x20) set",
            compressed: &[
                0x1F, 0x8B, 0x08, 0x20, 0, 0, 0, 0, 0, 0xFF, 0x03, 0x00, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            reason: "RFC 1952 reserved FLG bit 0x20 MUST be 0",
        },
        GzipErrorCase {
            name: "reserved FLG bit 6 (0x40) set",
            compressed: &[
                0x1F, 0x8B, 0x08, 0x40, 0, 0, 0, 0, 0, 0xFF, 0x03, 0x00, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            reason: "RFC 1952 reserved FLG bit 0x40 MUST be 0",
        },
        GzipErrorCase {
            name: "reserved FLG bit 7 (0x80) set",
            compressed: &[
                0x1F, 0x8B, 0x08, 0x80, 0, 0, 0, 0, 0, 0xFF, 0x03, 0x00, 0, 0, 0, 0, 0, 0, 0, 0,
            ],
            reason: "RFC 1952 reserved FLG bit 0x80 MUST be 0",
        },
        GzipErrorCase {
            name: "corrupted FHCRC header CRC-16",
            compressed: BAD_FHCRC_GZIP,
            reason: "FHCRC mismatch MUST error",
        },
        GzipErrorCase {
            name: "truncated 10-byte header only",
            compressed: &EMPTY_GZIP[..10],
            reason: "missing DEFLATE body and 8-byte trailer",
        },
        GzipErrorCase {
            name: "truncated FEXTRA payload before XLEN bytes",
            compressed: &FEXTRA_GZIP[..14],
            reason: "EOF inside FEXTRA field",
        },
        GzipErrorCase {
            name: "unterminated FNAME string",
            compressed: &FNAME_GZIP[..15],
            reason: "EOF before FNAME NUL terminator",
        },
        GzipErrorCase {
            name: "truncated 8-byte trailer (missing ISIZE)",
            compressed: &EMPTY_GZIP[..16],
            reason: "EOF before ISIZE trailer completes",
        },
        GzipErrorCase {
            name: "flipped single bit in CRC-32 trailer",
            compressed: &[
                0x1F, 0x8B, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x01, 0x02, 0x00, 0xFD,
                0xFF, b'h', b'i', 0xAD, 0x2A, 0x93, 0xD8, 0x02, 0x00, 0x00, 0x00,
            ],
            reason: "CRC32 LSB flipped (0xAC -> 0xAD)",
        },
        GzipErrorCase {
            name: "corrupted ISIZE trailer (off by 1)",
            compressed: &[
                0x1F, 0x8B, 0x08, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xFF, 0x01, 0x02, 0x00, 0xFD,
                0xFF, b'h', b'i', 0xAC, 0x2A, 0x93, 0xD8, 0x03, 0x00, 0x00, 0x00,
            ],
            reason: "ISIZE=3 != uncompressed length 2",
        },
        GzipErrorCase {
            name: "trailing garbage byte after valid member",
            compressed: &[
                0x1F, 0x8B, 0x08, 0x00, 0, 0, 0, 0, 0, 0xFF, 0x03, 0x00, 0, 0, 0, 0, 0, 0, 0, 0,
                0xAA,
            ],
            reason: "non-member trailing byte MUST error",
        },
        GzipErrorCase {
            name: "concatenated stream with truncated second member",
            compressed: &CONCAT_TWO_MEMBERS_GZIP[..34],
            reason: "second member truncated mid-header",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "reject invalid gzip vector {:?} ({} bytes: {}) [{} vectors]",
            case.name,
            case.compressed.len(),
            case.reason,
            cases.len()
        );
    }
}
