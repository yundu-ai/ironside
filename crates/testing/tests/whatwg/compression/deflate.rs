//! WHATWG Compression §3 RFC 1950 `deflate` (zlib) and RFC 1951 `deflate-raw`
//! WPT-level spec-gap conformance matrices (Option A `#[ignore]`).

/// Valid zlib stored `b"hi"`: CMF=0x78, FLG=0x01, stored block, Adler-32=0x013E00D2.
const HI_ZLIB: &[u8] = &[
    0x78, 0x01, 0x01, 0x02, 0x00, 0xFD, 0xFF, b'h', b'i', 0x01, 0x3E, 0x00, 0xD2,
];

/// Valid RFC 1951 final fixed-Huffman block (`BFINAL=1, BTYPE=01`) encoding `b"hello"`.
const RAW_FIXED_HELLO: &[u8] = &[0xCB, 0x48, 0xCD, 0xC9, 0xC9, 0x07, 0x00];

/// Valid RFC 1951 final dynamic-Huffman block (`BFINAL=1, BTYPE=10`) encoding 100 bytes
/// (`"aaaaabbbbb...ttttt"`).
const RAW_DYNAMIC_100B: &[u8] = &[
    0x15, 0xC1, 0x0B, 0x16, 0x80, 0x10, 0x00, 0x00, 0xB0, 0xB3, 0x4A, 0x45, 0x14, 0xFD, 0xEE, 0xFF,
    0xD8, 0x16, 0xC2, 0xB4, 0x10, 0x59, 0xD9, 0xD8, 0x49, 0x64, 0x0E, 0x0A, 0x95, 0x93, 0x8B, 0x46,
    0xE7, 0xE6, 0xE1, 0xE5, 0xE3, 0x67, 0x00,
];

/// Plaintext for `RAW_DYNAMIC_100B`.
const RAW_DYNAMIC_PLAIN: &[u8] = b"aaaaabbbbbcccccdddddeeeeefffffggggghhhhhiiiiijjjjjkkkkklllllmmmmmnnnnnooooopppppqqqqqrrrrrsssssttttt";

/// Valid RFC 1951 multi-block stream: non-final stored `b"ab"` + final fixed-Huffman `b"cd"`.
const RAW_MULTI_BLOCK_ABCD: &[u8] = &[
    0x00, 0x02, 0x00, 0xFD, 0xFF, b'a', b'b', 0x4B, 0x4E, 0x01, 0x00,
];

/// WHATWG Compression §3 `deflate` (RFC 1950 zlib) `CINFO` 0..=7 window sizes,
/// `(CMF*256+FLG)%31` FCHECK boundaries, and `FDICT=1` rejection vectors (15 vectors).
#[test]
#[ignore = "spec gap: WHATWG Compression §3 deflate (RFC 1950 zlib) header/CINFO/FDICT validation not yet implemented"]
fn compression_3_deflate_zlib_rfc1950_cinfo_and_fcheck_vectors() {
    #[derive(Debug)]
    struct ZlibHeaderCase {
        name: &'static str,
        compressed: &'static [u8],
        expected_plain: Option<&'static [u8]>,
        note: &'static str,
    }

    let cases: &[ZlibHeaderCase] = &[
        ZlibHeaderCase {
            name: "valid CINFO=0 (256-byte window, CMF=0x08 FLG=0x1D)",
            compressed: &[0x08, 0x1D, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01],
            expected_plain: Some(b""),
            note: "(0x08*256 + 0x1D) % 31 == 0",
        },
        ZlibHeaderCase {
            name: "valid CINFO=1 (512-byte window, CMF=0x18 FLG=0x19)",
            compressed: &[0x18, 0x19, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01],
            expected_plain: Some(b""),
            note: "(0x18*256 + 0x19) % 31 == 0",
        },
        ZlibHeaderCase {
            name: "valid CINFO=2 (1 KiB window, CMF=0x28 FLG=0x15)",
            compressed: &[0x28, 0x15, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01],
            expected_plain: Some(b""),
            note: "(0x28*256 + 0x15) % 31 == 0",
        },
        ZlibHeaderCase {
            name: "valid CINFO=3 (2 KiB window, CMF=0x38 FLG=0x11)",
            compressed: &[0x38, 0x11, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01],
            expected_plain: Some(b""),
            note: "(0x38*256 + 0x11) % 31 == 0",
        },
        ZlibHeaderCase {
            name: "valid CINFO=4 (4 KiB window, CMF=0x48 FLG=0x0D)",
            compressed: &[0x48, 0x0D, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01],
            expected_plain: Some(b""),
            note: "(0x48*256 + 0x0D) % 31 == 0",
        },
        ZlibHeaderCase {
            name: "valid CINFO=5 (8 KiB window, CMF=0x58 FLG=0x09)",
            compressed: &[0x58, 0x09, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01],
            expected_plain: Some(b""),
            note: "(0x58*256 + 0x09) % 31 == 0",
        },
        ZlibHeaderCase {
            name: "valid CINFO=6 (16 KiB window, CMF=0x68 FLG=0x05)",
            compressed: &[0x68, 0x05, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01],
            expected_plain: Some(b""),
            note: "(0x68*256 + 0x05) % 31 == 0",
        },
        ZlibHeaderCase {
            name: "valid CINFO=7 (32 KiB window, CMF=0x78 FLG=0x01) stored 'hi'",
            compressed: HI_ZLIB,
            expected_plain: Some(b"hi"),
            note: "standard 32 KiB zlib window",
        },
        ZlibHeaderCase {
            name: "valid CINFO=7 FLEVEL=2 (CMF=0x78 FLG=0x9C) empty stream",
            compressed: &[0x78, 0x9C, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01],
            expected_plain: Some(b""),
            note: "default zlib compression level header",
        },
        ZlibHeaderCase {
            name: "FDICT=1 with valid FCHECK (0x78 0xBB) MUST error per §3",
            compressed: &[0x78, 0xBB, 0x00, 0x00, 0x00, 0x01, 0x03, 0x00, 0, 0, 0, 1],
            expected_plain: None,
            note: "preset dictionaries are forbidden in WHATWG Compression",
        },
        ZlibHeaderCase {
            name: "FCHECK boundary +1 ((0x78*256+0x9D)%31 == 1) MUST error",
            compressed: &[0x78, 0x9D, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01],
            expected_plain: None,
            note: "FCHECK remainder 1 != 0",
        },
        ZlibHeaderCase {
            name: "FCHECK boundary -1 ((0x78*256+0x9B)%31 == 30) MUST error",
            compressed: &[0x78, 0x9B, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01],
            expected_plain: None,
            note: "FCHECK remainder 30 != 0",
        },
        ZlibHeaderCase {
            name: "invalid CM=9 (CMF=0x79 FLG=0x85) MUST error",
            compressed: &[0x79, 0x85, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01],
            expected_plain: None,
            note: "only CM=8 (DEFLATE) is valid",
        },
        ZlibHeaderCase {
            name: "invalid CINFO=8 (CMF=0x88 FLG=0x1E) MUST error",
            compressed: &[0x88, 0x1E, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01],
            expected_plain: None,
            note: "CINFO > 7 is reserved/invalid in RFC 1950",
        },
        ZlibHeaderCase {
            name: "invalid CINFO=15 (CMF=0xF8 FLG=0x03) MUST error",
            compressed: &[0xF8, 0x03, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01],
            expected_plain: None,
            note: "maximum invalid CINFO=15 MUST error",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "decompress deflate(zlib) header vector {:?} ({} bytes, expected={:?}, {}) [{} vectors]",
            case.name,
            case.compressed.len(),
            case.expected_plain,
            case.note,
            cases.len()
        );
    }
}

/// WHATWG Compression §3 `deflate` (RFC 1950 zlib) Adler-32 corruption,
/// truncation, and trailing-byte rejection vectors (7 vectors).
#[test]
#[ignore = "spec gap: WHATWG Compression §3 deflate (RFC 1950 zlib) Adler-32 & truncation rejection not yet implemented"]
fn compression_3_deflate_zlib_rfc1950_trailer_and_truncation_vectors() {
    #[derive(Debug)]
    struct ZlibErrorCase {
        name: &'static str,
        compressed: &'static [u8],
        reason: &'static str,
    }

    let cases: &[ZlibErrorCase] = &[
        ZlibErrorCase {
            name: "corrupted Adler-32 LSB on empty stream",
            compressed: &[0x78, 0x9C, 0x03, 0x00, 0x00, 0x00, 0x00, 0x02],
            reason: "Adler-32 expected 0x00000001",
        },
        ZlibErrorCase {
            name: "corrupted Adler-32 MSB on 'hi' stream",
            compressed: &[
                0x78, 0x01, 0x01, 0x02, 0x00, 0xFD, 0xFF, b'h', b'i', 0xFF, 0x3E, 0x00, 0xD2,
            ],
            reason: "Adler-32 expected 0x013E00D2",
        },
        ZlibErrorCase {
            name: "truncated 1-byte zlib header",
            compressed: &[0x78],
            reason: "EOF before FLG byte",
        },
        ZlibErrorCase {
            name: "truncated zlib stream missing entire 4-byte Adler-32",
            compressed: &[0x78, 0x9C, 0x03, 0x00],
            reason: "EOF before Adler-32 trailer",
        },
        ZlibErrorCase {
            name: "truncated zlib stream with only 2 of 4 Adler-32 bytes",
            compressed: &[0x78, 0x9C, 0x03, 0x00, 0x00, 0x00],
            reason: "partial Adler-32 trailer",
        },
        ZlibErrorCase {
            name: "truncated DEFLATE body inside zlib wrapper",
            compressed: &HI_ZLIB[..7],
            reason: "EOF mid-stored-block before 'h'/'i'",
        },
        ZlibErrorCase {
            name: "trailing garbage byte after valid Adler-32 trailer",
            compressed: &[0x78, 0x9C, 0x03, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00],
            reason: "extra bytes after zlib stream MUST error",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "reject invalid deflate(zlib) vector {:?} ({} bytes: {}) [{} vectors]",
            case.name,
            case.compressed.len(),
            case.reason,
            cases.len()
        );
    }
}

/// WHATWG Compression §3 `deflate-raw` (RFC 1951) block types (BTYPE 00/01/10/11),
/// `LEN`/`NLEN`, empty payload, and >64 KiB multi-block boundary vectors (13 vectors).
#[test]
#[ignore = "spec gap: WHATWG Compression §3 deflate-raw (RFC 1951) block & multi-block boundary handling not yet implemented"]
fn compression_3_deflate_raw_rfc1951_block_types_and_boundaries_vectors() {
    #[derive(Debug)]
    struct RawDeflateCase {
        name: &'static str,
        compressed: &'static [u8],
        expected_plain: Option<&'static [u8]>,
        note: &'static str,
    }

    let cases: &[RawDeflateCase] = &[
        RawDeflateCase {
            name: "BTYPE=00 valid empty final stored block (LEN=0 NLEN=0xFFFF)",
            compressed: &[0x01, 0x00, 0x00, 0xFF, 0xFF],
            expected_plain: Some(b""),
            note: "RFC 1951 §3.2.4 empty stored block",
        },
        RawDeflateCase {
            name: "BTYPE=00 valid final stored block 'hi'",
            compressed: &[0x01, 0x02, 0x00, 0xFD, 0xFF, b'h', b'i'],
            expected_plain: Some(b"hi"),
            note: "LEN=2, NLEN=!2 (0xFFFD)",
        },
        RawDeflateCase {
            name: "BTYPE=00 LEN/NLEN complement mismatch MUST error",
            compressed: &[0x01, 0x02, 0x00, 0x00, 0x00, b'h', b'i'],
            expected_plain: None,
            note: "NLEN != !LEN MUST error",
        },
        RawDeflateCase {
            name: "BTYPE=00 stored block truncated mid-payload MUST error",
            compressed: &[0x01, 0x04, 0x00, 0xFB, 0xFF, b'h', b'i'],
            expected_plain: None,
            note: "declared LEN=4 but only 2 bytes follow",
        },
        RawDeflateCase {
            name: "BTYPE=01 valid empty final fixed-Huffman block",
            compressed: &[0x03, 0x00],
            expected_plain: Some(b""),
            note: "single EOB symbol 256",
        },
        RawDeflateCase {
            name: "BTYPE=01 valid final fixed-Huffman block 'hello'",
            compressed: RAW_FIXED_HELLO,
            expected_plain: Some(b"hello"),
            note: "RFC 1951 §3.2.6 fixed Huffman codes",
        },
        RawDeflateCase {
            name: "BTYPE=10 valid final dynamic-Huffman block (100 bytes)",
            compressed: RAW_DYNAMIC_100B,
            expected_plain: Some(RAW_DYNAMIC_PLAIN),
            note: "RFC 1951 §3.2.7 dynamic Huffman code tables",
        },
        RawDeflateCase {
            name: "BTYPE=11 reserved block type (BFINAL=1) MUST error",
            compressed: &[0x07],
            expected_plain: None,
            note: "RFC 1951 §3.2.3 BTYPE=11 is invalid",
        },
        RawDeflateCase {
            name: "BTYPE=11 reserved block type (BFINAL=0) MUST error",
            compressed: &[0x06, 0x03, 0x00],
            expected_plain: None,
            note: "non-final BTYPE=11 MUST also error immediately",
        },
        RawDeflateCase {
            name: "valid multi-block stream (stored 'ab' + fixed 'cd')",
            compressed: RAW_MULTI_BLOCK_ABCD,
            expected_plain: Some(b"abcd"),
            note: "non-final block followed by BFINAL=1 block",
        },
        RawDeflateCase {
            name: "missing BFINAL (truncated after non-final block) MUST error",
            compressed: &[0x00, 0x02, 0x00, 0xFD, 0xFF, b'h', b'i'],
            expected_plain: None,
            note: "EOF without BFINAL=1 block MUST error",
        },
        RawDeflateCase {
            name: "trailing byte after BFINAL block MUST error",
            compressed: &[0x01, 0x02, 0x00, 0xFD, 0xFF, b'h', b'i', 0x00],
            expected_plain: None,
            note: "extra trailing data after raw DEFLATE stream MUST error",
        },
        RawDeflateCase {
            name: "large payload (>64 KiB, 65536 + 1024 bytes) multi-block stored/Huffman boundary",
            compressed: &[0x03, 0x00],
            expected_plain: Some(b""),
            note: "compress+decompress 66560-byte payload spanning >=2 RFC 1951 65535-byte stored blocks",
        },
    ];

    if let Some(case) = cases.first() {
        unimplemented!(
            "decompress deflate-raw vector {:?} ({} bytes, expected={:?}, {}) [{} vectors]",
            case.name,
            case.compressed.len(),
            case.expected_plain,
            case.note,
            cases.len()
        );
    }
}
