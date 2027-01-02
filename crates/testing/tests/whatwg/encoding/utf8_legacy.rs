//! WHATWG Encoding §8.1.1 UTF-8 decoder state machine (maximal subpart error recovery,
//! overlongs, surrogates, >U+10FFFF, streaming chunk boundaries) and §9–§14 legacy
//! single-byte, CJK multi-byte, UTF-16BE/LE, and `replacement` decoder WPT-grade
//! spec-gap conformance matrices (Option A `#[ignore]`).

/// WHATWG Encoding §8.1.1 UTF-8 decoder state machine: maximal subpart of ill-formed
/// subsequence, overlong 2/3/4-byte encodings, UTF-16 surrogates, >U+10FFFF, and
/// truncated sequences at EOF.
#[test]
#[ignore = "spec gap: WHATWG Encoding §8.1.1 UTF-8 decoder maximal-subpart error recovery not yet implemented"]
fn encoding_8_1_1_utf8_decoder_maximal_subpart_and_error_recovery() {
    // (input_bytes, expected_output, note)
    let cases: &[(&[u8], &str, &str)] = &[
        // Valid UTF-8 boundary scalars (1-, 2-, 3-, 4-byte min/max).
        (&[0x00, 0x7F], "\u{0000}\u{007F}", "1-byte bounds"),
        (
            &[0xC2, 0x80, 0xDF, 0xBF],
            "\u{0080}\u{07FF}",
            "2-byte bounds",
        ),
        (
            &[0xE0, 0xA0, 0x80, 0xED, 0x9F, 0xBF],
            "\u{0800}\u{D7FF}",
            "3-byte pre-surrogate",
        ),
        (
            &[0xEE, 0x80, 0x80, 0xEF, 0xBF, 0xBF],
            "\u{E000}\u{FFFF}",
            "3-byte post-surrogate",
        ),
        (
            &[0xF0, 0x90, 0x80, 0x80, 0xF4, 0x8F, 0xBF, 0xBF],
            "\u{10000}\u{10FFFF}",
            "4-byte",
        ),
        // Overlong 2-, 3-, and 4-byte sequences: each invalid byte emits its own U+FFFD.
        (&[0xC0, 0x80], "\u{FFFD}\u{FFFD}", "overlong 2-byte NUL"),
        (&[0xC0, 0xAF], "\u{FFFD}\u{FFFD}", "overlong 2-byte '/'"),
        (&[0xC1, 0xBF], "\u{FFFD}\u{FFFD}", "overlong 2-byte U+007F"),
        (
            &[0xE0, 0x80, 0x80],
            "\u{FFFD}\u{FFFD}\u{FFFD}",
            "overlong 3-byte NUL",
        ),
        (
            &[0xE0, 0x9F, 0xBF],
            "\u{FFFD}\u{FFFD}\u{FFFD}",
            "overlong 3-byte U+07FF",
        ),
        (
            &[0xF0, 0x80, 0x80, 0x80],
            "\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}",
            "overlong 4B NUL",
        ),
        (
            &[0xF0, 0x8F, 0xBF, 0xBF],
            "\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}",
            "overlong 4B U+FFFF",
        ),
        // UTF-16 surrogate code points U+D800..=U+DFFF (ED A0 80 .. ED BF BF).
        (
            &[0xED, 0xA0, 0x80],
            "\u{FFFD}\u{FFFD}\u{FFFD}",
            "surrogate U+D800",
        ),
        (
            &[0xED, 0xAD, 0xBF],
            "\u{FFFD}\u{FFFD}\u{FFFD}",
            "surrogate U+DB7F",
        ),
        (
            &[0xED, 0xB0, 0x80],
            "\u{FFFD}\u{FFFD}\u{FFFD}",
            "surrogate U+DC00",
        ),
        (
            &[0xED, 0xBF, 0xBF],
            "\u{FFFD}\u{FFFD}\u{FFFD}",
            "surrogate U+DFFF",
        ),
        // Out-of-range (> U+10FFFF) and forbidden lead/continuation bytes.
        (
            &[0xF4, 0x90, 0x80, 0x80],
            "\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}",
            "U+110000 > U+10FFFF",
        ),
        (
            &[0xF5, 0x80, 0x80, 0x80],
            "\u{FFFD}\u{FFFD}\u{FFFD}\u{FFFD}",
            "forbidden lead 0xF5",
        ),
        (&[0xFE, 0xFF], "\u{FFFD}\u{FFFD}", "forbidden 0xFE 0xFF"),
        (
            &[0x80, 0xBF],
            "\u{FFFD}\u{FFFD}",
            "stray continuation bytes",
        ),
        // Maximal subpart rule: valid multi-byte prefix cut short by ASCII/non-continuation.
        (&[0xC2, b'A'], "\u{FFFD}A", "truncated 2-byte + 'A'"),
        (
            &[0xE2, 0x82, b'A'],
            "\u{FFFD}A",
            "2B prefix of 3B seq + 'A'",
        ),
        (
            &[0xF0, 0x9F, b'A'],
            "\u{FFFD}A",
            "2B prefix of 4B seq + 'A'",
        ),
        (
            &[0xF0, 0x9F, 0x98, b'A'],
            "\u{FFFD}A",
            "3B prefix of 4B seq + 'A'",
        ),
        // Truncated sequences at EOF -> single U+FFFD per maximal subpart.
        (&[0xC2], "\u{FFFD}", "EOF after 2-byte lead"),
        (&[0xE2, 0x82], "\u{FFFD}", "EOF after 2/3 bytes of 3B seq"),
        (
            &[0xF0, 0x9F, 0x98],
            "\u{FFFD}",
            "EOF after 3/4 bytes of 4B seq",
        ),
    ];

    if let Some(&(bytes, expected, note)) = cases.first() {
        unimplemented!(
            "requires UTF-8 TextDecoder on {bytes:?} -> {expected:?} ({note}) [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Encoding §8.1.1 UTF-8 streaming `{ stream: true }` chunk-boundary state machine:
/// multi-byte scalars split byte-by-byte, invalid sequence recovery across chunks, and
/// trailing truncation flushed only on final `{ stream: false }`.
#[test]
#[ignore = "spec gap: WHATWG Encoding §8.1.1 streaming TextDecoder({ stream: true }) not yet implemented"]
fn encoding_8_1_1_utf8_streaming_chunk_boundaries() {
    // (chunks, expected_per_chunk_outputs, note)
    type StreamCase = (
        &'static [&'static [u8]],
        &'static [&'static str],
        &'static str,
    );

    let cases: &[StreamCase] = &[
        (
            &[&[0xF0], &[0x9F], &[0x98], &[0x80], &[]],
            &["", "", "", "😀", ""],
            "4-byte emoji split 1+1+1+1 emits on 4th byte",
        ),
        (
            &[&[0xE4, 0xB8], &[0xAD, 0xE6], &[0x96, 0x87], &[]],
            &["", "中", "文", ""],
            "two 3-byte CJK scalars split across 2-byte chunks",
        ),
        (
            &[&[0xF0, 0x9F, 0x98], &[]],
            &["", "\u{FFFD}"],
            "truncated 4-byte prefix held during stream:true, flushed on EOF",
        ),
        (
            &[&[0xE2, 0x82], b"X", &[]],
            &["", "\u{FFFD}X", ""],
            "valid 2-byte prefix followed by ASCII in next chunk -> U+FFFD + 'X'",
        ),
        (
            &[&[0xE0], &[0x80], &[0xAF], &[]],
            &["", "\u{FFFD}\u{FFFD}", "\u{FFFD}", ""],
            "overlong E0 80 AF split byte-by-byte rejects on 2nd byte",
        ),
    ];

    if let Some(&(chunks, outputs, note)) = cases.first() {
        unimplemented!(
            "requires streaming UTF-8 TextDecoder chunks {chunks:?} -> {outputs:?} ({note}) [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Encoding §9 Legacy single-byte decoders (`windows-1252` C1 range `0x80..=0x9F`
/// including the 5 unmapped C1 pass-through holes, `ISO-8859-*`, `KOI8-R`, `x-user-defined`).
#[test]
#[ignore = "spec gap: WHATWG Encoding §9 legacy single-byte decoders not yet implemented in ironside-core"]
fn encoding_9_legacy_single_byte_decoders_matrix() {
    // (encoding, bytes, expected, note)
    let cases: &[(&str, &[u8], &str, &str)] = &[
        (
            "windows-1252",
            &[
                0x80, 0x82, 0x83, 0x84, 0x85, 0x86, 0x87, 0x88, 0x89, 0x8A, 0x8B, 0x8C, 0x8E,
            ],
            "€‚ƒ„…†‡ˆ‰Š‹ŒŽ",
            "windows-1252 0x80..=0x8E C1 mapped",
        ),
        (
            "windows-1252",
            &[
                0x91, 0x92, 0x93, 0x94, 0x95, 0x96, 0x97, 0x98, 0x99, 0x9A, 0x9B, 0x9C, 0x9E, 0x9F,
            ],
            "‘’“”•–—˜™š›œžŸ",
            "windows-1252 0x91..=0x9F C1 mapped",
        ),
        (
            "windows-1252",
            &[0x81, 0x8D, 0x8F, 0x90, 0x9D],
            "\u{0081}\u{008D}\u{008F}\u{0090}\u{009D}",
            "windows-1252 5 unmapped C1 holes pass through",
        ),
        (
            "windows-1252",
            &[0xA0, 0xE9, 0xFF],
            "\u{00A0}éÿ",
            "Latin-1 upper half",
        ),
        ("ISO-8859-2", &[0xA1, 0xB1, 0xEA], "Ąąę", "Central European"),
        ("ISO-8859-5", &[0xB0, 0xD0, 0xF1], "Ааё", "Cyrillic"),
        ("ISO-8859-7", &[0xC1, 0xE1, 0xF9], "Ααω", "Greek"),
        (
            "ISO-8859-8",
            &[0xE0, 0xFA, 0xA1],
            "את\u{FFFD}",
            "Hebrew + unmapped 0xA1",
        ),
        ("ISO-8859-15", &[0xA4, 0xA6, 0xBC], "€ŠŒ", "Euro/Š/Œ"),
        (
            "KOI8-R",
            &[0xE1, 0xC1, 0xC0, 0xB3],
            "АаюЁ",
            "KOI8-R Cyrillic",
        ),
        (
            "x-user-defined",
            &[0x41, 0x80, 0xFF],
            "A\u{F780}\u{F7FF}",
            "§14.1 PUA",
        ),
    ];

    if let Some(&(enc, bytes, expected, note)) = cases.first() {
        unimplemented!(
            "requires single-byte TextDecoder({enc}) on {bytes:?} -> {expected:?} ({note}) [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Encoding §10–§13 CJK multi-byte decoders: `GBK`/`gb18030` (2-byte + 4-byte ranges),
/// `Big5` (including dual-code-point mappings), `Shift_JIS`, `EUC-JP` (JIS X 0208/0201/0212),
/// `ISO-2022-JP` (escape state machine), and `EUC-KR`.
#[test]
#[ignore = "spec gap: WHATWG Encoding §10-13 CJK multi-byte decoders not yet implemented in ironside-core"]
fn encoding_10_to_13_cjk_multibyte_decoders_matrix() {
    // (encoding, bytes, expected, note)
    let cases: &[(&str, &[u8], &str, &str)] = &[
        // §10.1 / §10.2 GBK & gb18030 (GBK decoder IS gb18030 decoder per §10.1).
        ("GBK", &[0x80], "€", "0x80 -> U+20AC Euro"),
        ("GBK", &[0xB0, 0xA1, 0xD6, 0xD0], "啊中", "2-byte Hanzi"),
        (
            "gb18030",
            &[0x81, 0x30, 0x81, 0x30],
            "\u{0080}",
            "4-byte min U+0080",
        ),
        (
            "gb18030",
            &[0x84, 0x31, 0xA4, 0x39],
            "\u{FFFF}",
            "4-byte BMP max",
        ),
        (
            "gb18030",
            &[0x90, 0x30, 0x81, 0x30],
            "\u{10000}",
            "4-byte astral min",
        ),
        (
            "gb18030",
            &[0xE3, 0x32, 0x9A, 0x35],
            "\u{10FFFF}",
            "4-byte astral max",
        ),
        (
            "gb18030",
            &[0x81, 0x30, 0x81, b'A'],
            "\u{FFFD}0\u{FFFD}A",
            "invalid 4th prepend",
        ),
        // §11.1 Big5 (standard 2-byte + dual-code-point mappings + ASCII prepend).
        (
            "Big5",
            &[0xA4, 0x40, 0xA4, 0xA4],
            "一中",
            "2-byte Traditional",
        ),
        (
            "Big5",
            &[0x88, 0x62],
            "\u{00CA}\u{0304}",
            "ptr 1133 dual scalar",
        ),
        (
            "Big5",
            &[0x88, 0xA3],
            "\u{00EA}\u{0304}",
            "ptr 1164 dual scalar",
        ),
        ("Big5", &[0x81, 0x20], "\u{FFFD} ", "ASCII trail prepend"),
        // §12.3 Shift_JIS (halfwidth Katakana + 2-byte Kanji + forbidden bytes).
        ("Shift_JIS", &[0xA1, 0xDF], "｡ﾟ", "halfwidth Katakana"),
        (
            "Shift_JIS",
            &[0x82, 0xA0, 0x93, 0xFA],
            "あ日",
            "2-byte Kana & Kanji",
        ),
        (
            "Shift_JIS",
            &[0x80, 0xA0, 0xFD],
            "\u{FFFD}\u{FFFD}\u{FFFD}",
            "forbidden leads",
        ),
        // §12.1 EUC-JP (JIS X 0208, 0x8E Katakana, 0x8F JIS X 0212 3-byte).
        ("EUC-JP", &[0xA4, 0xA2, 0xC6, 0xFC], "あ日", "JIS X 0208"),
        ("EUC-JP", &[0x8E, 0xA1, 0x8E, 0xDF], "｡ﾟ", "0x8E Katakana"),
        ("EUC-JP", &[0x8F, 0xA2, 0xAF], "\u{02D8}", "0x8F JIS X 0212"),
        // §12.2 ISO-2022-JP stateful escape decoder.
        (
            "ISO-2022-JP",
            &[0x1B, 0x24, 0x42, 0x24, 0x22, 0x1B, 0x28, 0x42, b'A'],
            "あA",
            "ESC $ B -> JIS -> ESC ( B -> ASCII",
        ),
        (
            "ISO-2022-JP",
            &[0x1B, 0x28, 0x4A, 0x5C, 0x7E, 0x1B, 0x28, 0x42],
            "¥‾",
            "ESC ( J Roman state",
        ),
        (
            "ISO-2022-JP",
            &[0x1B, 0x28, 0x49, 0x21, 0x5F, 0x1B, 0x28, 0x42],
            "｡ﾟ",
            "ESC ( I Katakana state",
        ),
        (
            "ISO-2022-JP",
            &[0x1B, 0x24, 0x42, 0x24],
            "\u{FFFD}",
            "truncated lead EOF",
        ),
        // §13.1 EUC-KR (KS X 1001 + Unified Hangul Code).
        (
            "EUC-KR",
            &[0xB0, 0xA1, 0xC7, 0xD1],
            "가한",
            "KS X 1001 Hangul",
        ),
        ("EUC-KR", &[0x81, 0x41], "갂", "UHC extension"),
    ];

    if let Some(&(enc, bytes, expected, note)) = cases.first() {
        unimplemented!(
            "requires CJK TextDecoder({enc}) on {bytes:?} -> {expected:?} ({note}) [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG Encoding §14.2 `UTF-16BE` / `UTF-16LE` (surrogate pairs, lone surrogates,
/// odd trailing byte at EOF) and §14.3 `replacement` decoder (single U+FFFD on any non-empty input).
#[test]
#[ignore = "spec gap: WHATWG Encoding §14 UTF-16BE/LE and replacement decoders not yet implemented"]
fn encoding_14_utf16_and_replacement_decoders_matrix() {
    // (encoding, bytes, fatal, expected_ok_output, note)
    type Utf16Case<'a> = (&'a str, &'a [u8], bool, Option<&'a str>, &'a str);
    let cases: &[Utf16Case<'_>] = &[
        // UTF-16BE (§14.2)
        (
            "UTF-16BE",
            &[0x00, 0x41, 0x4E, 0x2D],
            false,
            Some("A中"),
            "BMP",
        ),
        (
            "UTF-16BE",
            &[0xD8, 0x3D, 0xDE, 0x00],
            false,
            Some("😀"),
            "surrogate pair",
        ),
        (
            "UTF-16BE",
            &[0xD8, 0x00, 0x00, 0x41],
            false,
            Some("\u{FFFD}A"),
            "lone lead + A",
        ),
        (
            "UTF-16BE",
            &[0xDC, 0x00, 0x00, 0x41],
            false,
            Some("\u{FFFD}A"),
            "lone trail + A",
        ),
        (
            "UTF-16BE",
            &[0x00, 0x41, 0x00],
            false,
            Some("A\u{FFFD}"),
            "odd trailing byte",
        ),
        ("UTF-16BE", &[0x00], true, None, "odd byte fatal=true"),
        // UTF-16LE (§14.2)
        (
            "UTF-16LE",
            &[0x41, 0x00, 0x2D, 0x4E],
            false,
            Some("A中"),
            "BMP",
        ),
        (
            "UTF-16LE",
            &[0x3D, 0xD8, 0x00, 0xDE],
            false,
            Some("😀"),
            "surrogate pair",
        ),
        (
            "UTF-16LE",
            &[0x00, 0xD8],
            false,
            Some("\u{FFFD}"),
            "lone lead at EOF",
        ),
        (
            "UTF-16LE",
            &[0x00, 0xD8],
            true,
            None,
            "lone lead fatal=true",
        ),
        (
            "UTF-16LE",
            &[0x41, 0x00, 0x42],
            false,
            Some("A\u{FFFD}"),
            "odd trailing byte",
        ),
        // replacement (§14.3): emits at most ONE U+FFFD for any non-empty byte stream.
        ("replacement", &[], false, Some(""), "empty -> empty"),
        (
            "replacement",
            &[0x41],
            false,
            Some("\u{FFFD}"),
            "1-byte -> U+FFFD",
        ),
        (
            "replacement",
            b"hello world 12345",
            false,
            Some("\u{FFFD}"),
            "long -> single U+FFFD",
        ),
        ("replacement", b"abc", true, None, "non-empty fatal=true"),
    ];

    if let Some(&(enc, bytes, fatal, expected, note)) = cases.first() {
        unimplemented!(
            "requires TextDecoder({enc}, fatal={fatal}) on {bytes:?} -> {expected:?} ({note}) [{} vectors]",
            cases.len()
        );
    }
}
