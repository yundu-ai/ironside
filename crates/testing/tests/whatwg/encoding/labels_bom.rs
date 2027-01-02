//! WHATWG Encoding §4.2 label registry, §6 BOM sniffing / `ignoreBOM` / `fatal`,
//! and §7.4 `TextEncoder.encode()` & `TextEncoder.encodeInto()` WPT-grade
//! spec-gap conformance matrices (Option A `#[ignore]`).

/// WHATWG Encoding §4.2 Names and labels: all 39 canonical encodings (plus `replacement`),
/// representative legacy aliases, ASCII whitespace trimming (HT/LF/FF/CR/SP), and
/// ASCII case-insensitive lookup.
#[test]
#[ignore = "spec gap: WHATWG Encoding §4.2 39-encoding label lookup table not yet implemented in ironside-core"]
fn encoding_4_2_canonical_labels_and_aliases_matrix() {
    // (input_label, expected_canonical_name)
    let cases: &[(&str, &str)] = &[
        // All 39 canonical encodings + replacement from WHATWG Encoding §4.2 table.
        ("utf-8", "UTF-8"),
        ("ibm866", "IBM866"),
        ("iso-8859-2", "ISO-8859-2"),
        ("iso-8859-3", "ISO-8859-3"),
        ("iso-8859-4", "ISO-8859-4"),
        ("iso-8859-5", "ISO-8859-5"),
        ("iso-8859-6", "ISO-8859-6"),
        ("iso-8859-7", "ISO-8859-7"),
        ("iso-8859-8", "ISO-8859-8"),
        ("iso-8859-8-i", "ISO-8859-8-I"),
        ("iso-8859-10", "ISO-8859-10"),
        ("iso-8859-13", "ISO-8859-13"),
        ("iso-8859-14", "ISO-8859-14"),
        ("iso-8859-15", "ISO-8859-15"),
        ("iso-8859-16", "ISO-8859-16"),
        ("koi8-r", "KOI8-R"),
        ("koi8-u", "KOI8-U"),
        ("macintosh", "macintosh"),
        ("windows-874", "windows-874"),
        ("windows-1250", "windows-1250"),
        ("windows-1251", "windows-1251"),
        ("windows-1252", "windows-1252"),
        ("windows-1253", "windows-1253"),
        ("windows-1254", "windows-1254"),
        ("windows-1255", "windows-1255"),
        ("windows-1256", "windows-1256"),
        ("windows-1257", "windows-1257"),
        ("windows-1258", "windows-1258"),
        ("x-mac-cyrillic", "x-mac-cyrillic"),
        ("gbk", "GBK"),
        ("gb18030", "gb18030"),
        ("big5", "Big5"),
        ("euc-jp", "EUC-JP"),
        ("iso-2022-jp", "ISO-2022-JP"),
        ("shift_jis", "Shift_JIS"),
        ("euc-kr", "EUC-KR"),
        ("replacement", "replacement"),
        ("utf-16be", "UTF-16BE"),
        ("utf-16le", "UTF-16LE"),
        ("x-user-defined", "x-user-defined"),
        // Representative legacy aliases + ASCII whitespace trimming + ASCII case folding.
        (" \t\n\x0C\rUTF8\r\n\t ", "UTF-8"),
        ("unicode-1-1-utf-8", "UTF-8"),
        ("unicode11utf8", "UTF-8"),
        ("unicode20utf8", "UTF-8"),
        ("x-unicode20utf8", "UTF-8"),
        ("latin1", "windows-1252"),
        ("ASCII", "windows-1252"),
        ("us-ascii", "windows-1252"),
        ("ISO-8859-1", "windows-1252"),
        ("cp1252", "windows-1252"),
        ("gb2312", "GBK"),
        ("GB_2312-80", "GBK"),
        ("chinese", "GBK"),
        ("csgb2312", "GBK"),
        ("x-gbk", "GBK"),
        ("big5-hkscs", "Big5"),
        ("cn-big5", "Big5"),
        ("ms932", "Shift_JIS"),
        ("windows-31j", "Shift_JIS"),
        ("sjis", "Shift_JIS"),
        ("csshiftjis", "Shift_JIS"),
        ("x-euc-jp", "EUC-JP"),
        ("cseucpkdfmtjapanese", "EUC-JP"),
        ("csiso2022jp", "ISO-2022-JP"),
        ("windows-949", "EUC-KR"),
        ("ks_c_5601-1987", "EUC-KR"),
        ("korean", "EUC-KR"),
        ("utf-16", "UTF-16LE"),
        ("unicode", "UTF-16LE"),
        ("unicodefeff", "UTF-16LE"),
        ("unicodefffe", "UTF-16BE"),
        ("csiso2022kr", "replacement"),
        ("hz-gb-2312", "replacement"),
        ("iso-2022-cn", "replacement"),
        ("iso-2022-cn-ext", "replacement"),
        ("iso-2022-kr", "replacement"),
    ];

    if let Some(&(input, expected)) = cases.first() {
        unimplemented!(
            "requires ironside_core::encoding::get_encoding_from_label({input:?}) -> Some({expected:?}) [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Encoding §4.2 rejection of unknown labels, non-ASCII whitespace, and
/// non-WHATWG encodings (`utf-32`, `utf-7`, `cesu-8`, vertical tab U+000B, NBSP).
#[test]
#[ignore = "spec gap: WHATWG Encoding §4.2 unknown label and non-ASCII whitespace rejection not yet implemented"]
fn encoding_4_2_invalid_labels_and_whitespace_rejection() {
    // (rejected_label, reason)
    let cases: &[(&str, &str)] = &[
        ("", "empty label returns failure"),
        ("   \t\r\n", "whitespace-only label returns failure"),
        ("utf-32", "UTF-32 is forbidden by WHATWG Encoding"),
        ("utf-32be", "UTF-32BE is forbidden"),
        ("utf-32le", "UTF-32LE is forbidden"),
        ("utf-7", "UTF-7 is forbidden"),
        ("cesu-8", "CESU-8 is not a WHATWG encoding"),
        ("utf_8", "underscore variant utf_8 is not in §4.2 table"),
        ("utf 8", "internal space is not stripped"),
        (
            "\u{000B}utf-8",
            "U+000B VT is NOT ASCII whitespace in Infra",
        ),
        ("utf-8\u{000B}", "trailing U+000B VT MUST NOT be trimmed"),
        ("\u{00A0}utf-8", "U+00A0 NBSP MUST NOT be trimmed"),
        ("\u{FEFF}utf-8", "U+FEFF BOM MUST NOT be trimmed"),
        ("\u{2003}utf-8", "U+2003 EM SPACE MUST NOT be trimmed"),
        (
            "\u{3000}utf-8",
            "U+3000 IDEOGRAPHIC SPACE MUST NOT be trimmed",
        ),
        ("utf-8\0", "trailing NUL MUST fail lookup"),
        (
            "lat\u{0130}n1",
            "Turkish dotted I MUST NOT case-fold to 'i'",
        ),
        (
            "\u{FF55}\u{FF54}\u{FF46}-8",
            "fullwidth ASCII lookalike MUST fail",
        ),
    ];

    if let Some(&(input, reason)) = cases.first() {
        unimplemented!(
            "requires ironside_core::encoding::get_encoding_from_label({input:?}) == None ({reason}) [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Encoding §6 BOM sniffing (`EF BB BF`, `FE FF`, `FF FE`) including short inputs
/// and UTF-32LE prefix disambiguation.
#[test]
#[ignore = "spec gap: WHATWG Encoding §6 BOM sniff algorithm not yet implemented in ironside-core"]
fn encoding_6_bom_sniff_vectors() {
    // (input_bytes, expected_bom_encoding, note)
    let cases: &[(&[u8], Option<&str>, &str)] = &[
        (&[0xEF, 0xBB, 0xBF], Some("UTF-8"), "exact UTF-8 BOM"),
        (
            &[0xEF, 0xBB, 0xBF, b'A'],
            Some("UTF-8"),
            "UTF-8 BOM + payload",
        ),
        (&[0xFE, 0xFF], Some("UTF-16BE"), "exact UTF-16BE BOM"),
        (
            &[0xFE, 0xFF, 0x00, b'A'],
            Some("UTF-16BE"),
            "UTF-16BE BOM + payload",
        ),
        (&[0xFF, 0xFE], Some("UTF-16LE"), "exact UTF-16LE BOM"),
        (
            &[0xFF, 0xFE, b'A', 0x00],
            Some("UTF-16LE"),
            "UTF-16LE BOM + payload",
        ),
        (
            &[0xFF, 0xFE, 0x00, 0x00],
            Some("UTF-16LE"),
            "UTF-32LE bytes sniff as UTF-16LE per §6",
        ),
        (&[], None, "empty input -> no BOM"),
        (&[0xEF], None, "1-byte partial UTF-8 BOM -> no BOM"),
        (&[0xEF, 0xBB], None, "2-byte partial UTF-8 BOM -> no BOM"),
        (&[0xFE], None, "1-byte partial UTF-16BE BOM -> no BOM"),
        (&[0xFF], None, "1-byte partial UTF-16LE BOM -> no BOM"),
        (
            &[0x00, 0x00, 0xFE, 0xFF],
            None,
            "UTF-32BE signature is NOT sniffed",
        ),
        (b"hello", None, "plain ASCII -> no BOM"),
    ];

    if let Some(&(bytes, expected, note)) = cases.first() {
        unimplemented!(
            "requires ironside_core::encoding::bom_sniff({bytes:?}) -> {expected:?} ({note}) [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Encoding §7.2 `TextDecoder` `ignoreBOM` (false vs true), `fatal` (false vs true),
/// duplicate BOM preservation, and BOM split across streaming chunks.
#[test]
#[ignore = "spec gap: WHATWG Encoding §7.2 TextDecoder ignoreBOM and fatal options not yet implemented"]
fn encoding_7_2_text_decoder_ignore_bom_and_fatal_vectors() {
    // (encoding, chunks, ignore_bom, fatal, expected_ok_output, note)
    type BomCase = (
        &'static str,
        &'static [&'static [u8]],
        bool,
        bool,
        Option<&'static str>,
        &'static str,
    );

    let cases: &[BomCase] = &[
        (
            "utf-8",
            &[&[0xEF, 0xBB, 0xBF, b'A']],
            false,
            false,
            Some("A"),
            "strip leading UTF-8 BOM",
        ),
        (
            "utf-8",
            &[&[0xEF, 0xBB, 0xBF, b'A']],
            true,
            false,
            Some("\u{FEFF}A"),
            "ignoreBOM=true keeps UTF-8 BOM",
        ),
        (
            "utf-8",
            &[&[0xEF, 0xBB, 0xBF, 0xEF, 0xBB, 0xBF, b'A']],
            false,
            false,
            Some("\u{FEFF}A"),
            "only first BOM is stripped",
        ),
        (
            "utf-8",
            &[&[0xEF], &[0xBB], &[0xBF, b'Z']],
            false,
            false,
            Some("Z"),
            "BOM split across 3 stream chunks",
        ),
        (
            "utf-16be",
            &[&[0xFE, 0xFF, 0x00, b'A']],
            false,
            false,
            Some("A"),
            "strip UTF-16BE BOM",
        ),
        (
            "utf-16be",
            &[&[0xFE, 0xFF, 0x00, b'A']],
            true,
            false,
            Some("\u{FEFF}A"),
            "ignoreBOM=true keeps UTF-16BE BOM",
        ),
        (
            "utf-16le",
            &[&[0xFF, 0xFE, b'A', 0x00]],
            false,
            false,
            Some("A"),
            "strip UTF-16LE BOM",
        ),
        (
            "utf-16le",
            &[&[0xFF, 0xFE, b'A', 0x00]],
            true,
            false,
            Some("\u{FEFF}A"),
            "ignoreBOM=true keeps UTF-16LE BOM",
        ),
        (
            "utf-8",
            &[&[0xEF, 0xBB, 0xBF, 0xFF]],
            false,
            true,
            None,
            "fatal=true rejects invalid byte after BOM",
        ),
        (
            "utf-8",
            &[&[0xEF, 0xBB, 0xBF, 0xFF]],
            false,
            false,
            Some("\u{FFFD}"),
            "fatal=false emits U+FFFD after BOM",
        ),
    ];

    if let Some(&(enc, chunks, ignore_bom, fatal, expected, note)) = cases.first() {
        unimplemented!(
            "requires TextDecoder::new({enc}, ignore_bom={ignore_bom}, fatal={fatal}) on {chunks:?} -> {expected:?} ({note}) [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Encoding §7.4 `TextEncoder.encode()` & `TextEncoder.encodeInto()`:
/// UTF-16 code unit `read` / UTF-8 byte `written` accounting, destination buffer exhaustion
/// mid-multibyte, surrogate pair splitting, and lone surrogate replacement with U+FFFD.
#[test]
#[ignore = "spec gap: WHATWG Encoding §7.4 TextEncoder.encode() and encodeInto() not yet implemented"]
fn encoding_7_4_text_encoder_encode_and_encode_into_vectors() {
    // (utf16_input, expected_utf8_bytes, note)
    let encode_cases: &[(&[u16], &[u8], &str)] = &[
        (&[], &[], "empty input -> empty Vec"),
        (&[0x0041, 0x007F], &[0x41, 0x7F], "ASCII 1-byte scalars"),
        (&[0x00E9], &[0xC3, 0xA9], "U+00E9 2-byte UTF-8"),
        (&[0x4E2D], &[0xE4, 0xB8, 0xAD], "U+4E2D 3-byte UTF-8"),
        (
            &[0xD83D, 0xDE00],
            &[0xF0, 0x9F, 0x98, 0x80],
            "valid surrogate pair -> 4-byte U+1F600",
        ),
        (
            &[0xD800],
            &[0xEF, 0xBF, 0xBD],
            "lone lead surrogate -> U+FFFD",
        ),
        (
            &[0xDFFF],
            &[0xEF, 0xBF, 0xBD],
            "lone trail surrogate -> U+FFFD",
        ),
        (
            &[0xDC00, 0xD800],
            &[0xEF, 0xBF, 0xBD, 0xEF, 0xBF, 0xBD],
            "reversed surrogate pair -> two U+FFFD",
        ),
        (
            &[0xD83D, 0x0041],
            &[0xEF, 0xBF, 0xBD, 0x41],
            "unpaired lead surrogate + 'A'",
        ),
    ];

    // (utf16_input, dst_len, expected_read_u16, expected_written_bytes, expected_prefix, note)
    type EncodeIntoCase = (
        &'static [u16],
        usize,
        usize,
        usize,
        &'static [u8],
        &'static str,
    );

    let encode_into_cases: &[EncodeIntoCase] = &[
        (&[], 0, 0, 0, &[], "empty input + empty dst"),
        (
            &[0x0041, 0x0042],
            0,
            0,
            0,
            &[],
            "non-empty input + zero-length dst",
        ),
        (
            &[0x00E9],
            1,
            0,
            0,
            &[],
            "2-byte scalar does not fit in 1-byte dst",
        ),
        (
            &[0x4E2D],
            2,
            0,
            0,
            &[],
            "3-byte scalar does not fit in 2-byte dst",
        ),
        (
            &[0xD83D, 0xDE00],
            3,
            0,
            0,
            &[],
            "4-byte surrogate pair in 3-byte dst -> read MUST be 0",
        ),
        (
            &[0x0061, 0xD83D, 0xDE00],
            4,
            1,
            1,
            &[0x61],
            "'a😀' in 4-byte dst writes 'a' only",
        ),
        (
            &[0x0061, 0xD83D, 0xDE00],
            5,
            3,
            5,
            &[0x61, 0xF0, 0x9F, 0x98, 0x80],
            "'a😀' in 5-byte dst -> read=3, written=5",
        ),
        (
            &[0xD800],
            2,
            0,
            0,
            &[],
            "lone surrogate U+FFFD needs 3 bytes; 2-byte dst -> 0/0",
        ),
        (
            &[0xD800, 0x0041],
            3,
            1,
            3,
            &[0xEF, 0xBF, 0xBD],
            "lone surrogate fits as 3-byte U+FFFD -> read=1, written=3",
        ),
    ];

    if let (Some(&(u16_in, bytes, e_note)), Some(&(ei_in, dst, read, written, prefix, ei_note))) =
        (encode_cases.first(), encode_into_cases.first())
    {
        unimplemented!(
            "requires TextEncoder::encode({u16_in:?}) -> {bytes:?} ({e_note}) [{} vectors] & encode_into({ei_in:?}, len={dst}) -> ({read}, {written}, {prefix:?}, {ei_note}) [{} vectors]",
            encode_cases.len(),
            encode_into_cases.len()
        );
    }
}
