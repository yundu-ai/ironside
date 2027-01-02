//! WHATWG MIME Sniffing §6 (`#matching-a-mime-type-pattern`, §6.1–§6.4)
//! WPT-grade conformance test vectors for pattern masks, audio/video containers,
//! fonts, and archive signatures.

use std::borrow::Cow;

/// WHATWG MIME Sniffing §6 `#pattern-matching-algorithm`: exact (`0xFF`), wildcard (`0x00`),
/// ASCII case-folding (`0xDF`), and leading-byte ignore rules.
#[test]
#[ignore = "spec gap: WHATWG MIME Sniffing §6 — generic pattern_matching_algorithm with 0xDF mask not yet implemented"]
fn mimesniff_6_pattern_mask_0xdf_case_folding_vectors() {
    #[derive(Debug)]
    struct PatternMaskCase {
        label: &'static str,
        input: &'static [u8],
        pattern: &'static [u8],
        mask: &'static [u8],
        ignored: &'static [u8],
        expected_match: bool,
    }

    const WS: &[u8] = &[0x09, 0x0A, 0x0C, 0x0D, 0x20];

    let cases: &[PatternMaskCase] = &[
        PatternMaskCase {
            label: "0xDF mask folds lowercase ASCII to uppercase pattern",
            input: b"<html ",
            pattern: b"<HTML ",
            mask: &[0xFF, 0xDF, 0xDF, 0xDF, 0xDF, 0xFF],
            ignored: &[],
            expected_match: true,
        },
        PatternMaskCase {
            label: "0xDF mask folds mixed-case ASCII to uppercase pattern",
            input: b"<HtMl ",
            pattern: b"<HTML ",
            mask: &[0xFF, 0xDF, 0xDF, 0xDF, 0xDF, 0xFF],
            ignored: &[],
            expected_match: true,
        },
        PatternMaskCase {
            label: "0xDF mask rejects different letter",
            input: b"<htmx ",
            pattern: b"<HTML ",
            mask: &[0xFF, 0xDF, 0xDF, 0xDF, 0xDF, 0xFF],
            ignored: &[],
            expected_match: false,
        },
        PatternMaskCase {
            label: "0xDF clears bit 5: '{' (0x7B) & 0xDF == '[' (0x5B)",
            input: b"{",
            pattern: b"[",
            mask: &[0xDF],
            ignored: &[],
            expected_match: true,
        },
        PatternMaskCase {
            label: "0xDF clears bit 5: SP (0x20) & 0xDF == NUL (0x00)",
            input: b" ",
            pattern: &[0x00],
            mask: &[0xDF],
            ignored: &[],
            expected_match: true,
        },
        PatternMaskCase {
            label: "0xFF exact mask rejects lowercase against uppercase",
            input: b"png",
            pattern: b"PNG",
            mask: &[0xFF, 0xFF, 0xFF],
            ignored: &[],
            expected_match: false,
        },
        PatternMaskCase {
            label: "0x00 wildcard mask accepts arbitrary bytes",
            input: b"RIFF\xDE\xAD\xBE\xEFWAVE",
            pattern: b"RIFF\x00\x00\x00\x00WAVE",
            mask: &[
                0xFF, 0xFF, 0xFF, 0xFF, 0x00, 0x00, 0x00, 0x00, 0xFF, 0xFF, 0xFF, 0xFF,
            ],
            ignored: &[],
            expected_match: true,
        },
        PatternMaskCase {
            label: "leading ignored whitespace bytes skipped before matching",
            input: b"\t\n\x0C\r <script>",
            pattern: b"<SCRIPT>",
            mask: &[0xFF, 0xDF, 0xDF, 0xDF, 0xDF, 0xDF, 0xDF, 0xFF],
            ignored: WS,
            expected_match: true,
        },
        PatternMaskCase {
            label: "leading non-ignored byte (0x0B VT) stops skip and fails match",
            input: b"\x0B<script>",
            pattern: b"<SCRIPT>",
            mask: &[0xFF, 0xDF, 0xDF, 0xDF, 0xDF, 0xDF, 0xDF, 0xFF],
            ignored: WS,
            expected_match: false,
        },
        PatternMaskCase {
            label: "input shorter than pattern after skipping ignored bytes fails",
            input: b"  <HTM",
            pattern: b"<HTML",
            mask: &[0xFF, 0xDF, 0xDF, 0xDF, 0xDF],
            ignored: WS,
            expected_match: false,
        },
    ];

    if let Some(case) = cases.first() {
        let _ = (
            case.label,
            case.input,
            case.pattern,
            case.mask,
            case.ignored,
            case.expected_match,
        );
        unimplemented!(
            "WHATWG §6 pattern_matching_algorithm: {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG MIME Sniffing §6.2 `#audio-or-video-type-pattern-matching-table` and
/// §6.2.1–§6.2.3 (MP4 `ftyp`, WebM EBML, MP3 without ID3 frame sync, AIFF, AVI, MIDI).
#[test]
#[ignore = "spec gap: WHATWG MIME Sniffing §6.2 — full MP4/WebM/MP3-no-ID3/AIFF/AVI/MIDI container sniffers not yet implemented"]
fn mimesniff_6_2_audio_video_container_vectors() {
    #[derive(Debug)]
    struct MediaPatternCase {
        label: &'static str,
        bytes: Cow<'static, [u8]>,
        expected: Option<&'static str>,
    }

    fn mc(
        label: &'static str,
        bytes: impl Into<Cow<'static, [u8]>>,
        expected: Option<&'static str>,
    ) -> MediaPatternCase {
        MediaPatternCase {
            label,
            bytes: bytes.into(),
            expected,
        }
    }

    // Valid MPEG-1 Layer III 128 kbps 44.1 kHz frame:
    // header = [0xFF, 0xFB, 0x90, 0x00], frame_size = (144 * 128000 / 44100) + 0 = 417 bytes.
    // Second valid frame header starts at offset 417.
    let mut mp3_two_frames = vec![0u8; 421];
    mp3_two_frames[0..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
    mp3_two_frames[417..421].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);

    // Same frame with padding bit set (0x92): frame_size = 417 + 1 = 418 bytes.
    let mut mp3_padded_two_frames = vec![0u8; 422];
    mp3_padded_two_frames[0..4].copy_from_slice(&[0xFF, 0xFB, 0x92, 0x00]);
    mp3_padded_two_frames[418..422].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);

    // MPEG-2.5 Layer III 32 kbps 11.025 kHz (version=00, layer=01, bitrate=0x4, sr=0x0):
    // header = [0xFF, 0xE3, 0x40, 0x00], frame_size = (72 * 32000 / 11025) = 208 bytes.
    let mut mp3_mpeg25_two_frames = vec![0u8; 212];
    mp3_mpeg25_two_frames[0..4].copy_from_slice(&[0xFF, 0xE3, 0x40, 0x00]);
    mp3_mpeg25_two_frames[208..212].copy_from_slice(&[0xFF, 0xE3, 0x40, 0x00]);

    // Corrupt second frame header at offset 417 MUST fail §6.2.3 double-frame check.
    let mut mp3_bad_second_frame = vec![0u8; 421];
    mp3_bad_second_frame[0..4].copy_from_slice(&[0xFF, 0xFB, 0x90, 0x00]);
    mp3_bad_second_frame[417..421].copy_from_slice(&[0x00, 0x00, 0x00, 0x00]);

    let cases: Vec<MediaPatternCase> = vec![
        // §6.2.1 Signature for MP4
        mc(
            "MP4 major brand mp41 (box size 16)",
            &b"\x00\x00\x00\x10ftypmp41\x00\x00\x00\x00"[..],
            Some("video/mp4"),
        ),
        mc(
            "MP4 major brand mp42",
            &b"\x00\x00\x00\x14ftypmp42\x00\x00\x00\x00isom"[..],
            Some("video/mp4"),
        ),
        mc(
            "MP4 major brand isom with compatible brand mp41 at offset 20",
            &b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00iso2mp41"[..],
            Some("video/mp4"),
        ),
        mc(
            "MP4 box size < 12 rejected",
            &b"\x00\x00\x00\x08ftypmp41\x00\x00\x00\x00"[..],
            None,
        ),
        mc(
            "MP4 box size not multiple of 4 rejected",
            &b"\x00\x00\x00\x12ftypmp41\x00\x00\x00\x00\x00\x00"[..],
            None,
        ),
        mc(
            "MP4 box size exceeds available bytes rejected",
            &b"\x00\x00\x00\x40ftypmp41\x00\x00\x00\x00"[..],
            None,
        ),
        mc(
            "MP4 ftyp without any mp4 brand rejected",
            &b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00iso2avc1"[..],
            None,
        ),
        // §6.2.2 Signature for WebM
        mc(
            "WebM EBML with 0x42 0x82 DocType 'webm'",
            &b"\x1A\x45\xDF\xA3\x9F\x42\x86\x81\x01\x42\x82\x84webm"[..],
            Some("video/webm"),
        ),
        mc(
            "EBML with DocType 'matroska' is NOT video/webm",
            &b"\x1A\x45\xDF\xA3\x9F\x42\x82\x88matroska"[..],
            None,
        ),
        mc(
            "EBML header without 0x42 0x82 DocType element rejected",
            &[0x1A, 0x45, 0xDF, 0xA3, 0x01, 0x02, 0x03, 0x04][..],
            None,
        ),
        // §6.2.3 Signature for MP3 without ID3
        mc(
            "MP3 no-ID3 MPEG-1 Layer III valid double frame",
            mp3_two_frames,
            Some("audio/mpeg"),
        ),
        mc(
            "MP3 no-ID3 MPEG-1 Layer III padded double frame",
            mp3_padded_two_frames,
            Some("audio/mpeg"),
        ),
        mc(
            "MP3 no-ID3 MPEG-2.5 Layer III valid double frame",
            mp3_mpeg25_two_frames,
            Some("audio/mpeg"),
        ),
        mc(
            "MP3 no-ID3 corrupt second frame rejected",
            mp3_bad_second_frame,
            None,
        ),
        mc(
            "MP3 no-ID3 single truncated frame rejected",
            &[0xFF, 0xFB, 0x90, 0x00, 0x00, 0x00][..],
            None,
        ),
        mc(
            "MP3 no-ID3 reserved MPEG version (01) rejected",
            &[0xFF, 0xEB, 0x90, 0x00][..],
            None,
        ),
        mc(
            "MP3 no-ID3 free bitrate index (0x0) rejected",
            &[0xFF, 0xFB, 0x00, 0x00][..],
            None,
        ),
        mc(
            "MP3 no-ID3 bad bitrate index (0xF) rejected",
            &[0xFF, 0xFB, 0xF0, 0x00][..],
            None,
        ),
        mc(
            "MP3 no-ID3 reserved sample-rate index (3) rejected",
            &[0xFF, 0xFB, 0x9C, 0x00][..],
            None,
        ),
        // §6.2 table entries: AIFF, AVI, MIDI, WAVE, Ogg, MP3-ID3
        mc(
            "AIFF FORM....AIFF signature",
            &b"FORM\x00\x01\x02\x03AIFF"[..],
            Some("audio/aiff"),
        ),
        mc(
            "AVI RIFF....AVI  (trailing space required)",
            &b"RIFF\x12\x34\x56\x78AVI "[..],
            Some("video/avi"),
        ),
        mc(
            "AVI without trailing space rejected",
            &b"RIFF\x12\x34\x56\x78AVIX"[..],
            None,
        ),
        mc(
            "MIDI MThd 8-byte header signature",
            &b"MThd\x00\x00\x00\x06\x00\x01"[..],
            Some("audio/midi"),
        ),
        mc(
            "MIDI truncated 6-byte header rejected",
            &b"MThd\x00\x00"[..],
            None,
        ),
        mc(
            "WHATWG §6.2 WAVE returns audio/wave (vs audio/wav)",
            &b"RIFF\x24\x00\x00\x00WAVEfmt "[..],
            Some("audio/wave"),
        ),
        mc(
            "OggS with version byte 0x00",
            &b"OggS\x00\x02"[..],
            Some("application/ogg"),
        ),
        mc(
            "MP3 with ID3 tag",
            &b"ID3\x03\x00\x00"[..],
            Some("audio/mpeg"),
        ),
    ];

    if let Some(case) = cases.first() {
        let _ = (case.label, &case.bytes, case.expected);
        unimplemented!(
            "WHATWG §6.2 audio/video container pattern: {case:?} [{} vectors]",
            cases.len()
        );
    }
}

/// WHATWG MIME Sniffing §6.3 (archive) & §6.4 (font) signature tables, including the
/// `application/x-gzip` vs `application/gzip` spec delta.
#[test]
#[ignore = "spec gap: WHATWG MIME Sniffing §6.3/§6.4 — EOT/TTF/OTF/TTC/WOFF/WOFF2 fonts, RAR, and application/x-gzip delta not yet implemented"]
fn mimesniff_6_3_archive_and_6_4_font_vectors() {
    #[derive(Debug)]
    struct FontArchiveCase {
        label: &'static str,
        bytes: &'static [u8],
        expected: Option<&'static str>,
    }

    // §6.4 EOT: 34 wildcard bytes followed by 0x4C 0x50 ("LP").
    const EOT_VALID: [u8; 36] = {
        let mut buf = [0u8; 36];
        buf[34] = 0x4C;
        buf[35] = 0x50;
        buf
    };
    const EOT_TRUNCATED: [u8; 35] = [0u8; 35];

    let cases: &[FontArchiveCase] = &[
        // §6.4 Font type pattern matching table
        FontArchiveCase {
            label: "EOT font (34 wildcard bytes + 0x4C 0x50)",
            bytes: &EOT_VALID,
            expected: Some("application/vnd.ms-fontobject"),
        },
        FontArchiveCase {
            label: "EOT truncated at 35 bytes rejected",
            bytes: &EOT_TRUNCATED,
            expected: None,
        },
        FontArchiveCase {
            label: "TrueType font (00 01 00 00)",
            bytes: &[0x00, 0x01, 0x00, 0x00, 0x00, 0x0C],
            expected: Some("font/ttf"),
        },
        FontArchiveCase {
            label: "OpenType font (OTTO)",
            bytes: b"OTTO\x00\x0C\x00\x80",
            expected: Some("font/otf"),
        },
        FontArchiveCase {
            label: "TrueType Collection (ttcf)",
            bytes: b"ttcf\x00\x01\x00\x00",
            expected: Some("font/collection"),
        },
        FontArchiveCase {
            label: "WOFF 1.0 font (wOFF)",
            bytes: b"wOFF\x00\x01\x00\x00",
            expected: Some("font/woff"),
        },
        FontArchiveCase {
            label: "WOFF 2.0 font (wOF2)",
            bytes: b"wOF2\x00\x01\x00\x00",
            expected: Some("font/woff2"),
        },
        FontArchiveCase {
            label: "lowercase woff does NOT match case-sensitive wOFF",
            bytes: b"woff\x00\x01\x00\x00",
            expected: None,
        },
        // §6.3 Archive type pattern matching table
        FontArchiveCase {
            label: "GZIP (1F 8B 08): WHATWG §6.3 mandates application/x-gzip (shipped delta: application/gzip)",
            bytes: &[0x1F, 0x8B, 0x08, 0x00],
            expected: Some("application/x-gzip"),
        },
        FontArchiveCase {
            label: "GZIP non-deflate method byte (0x09) rejected",
            bytes: &[0x1F, 0x8B, 0x09, 0x00],
            expected: None,
        },
        FontArchiveCase {
            label: "ZIP local file header (PK\\x03\\x04)",
            bytes: b"PK\x03\x04\x14\x00",
            expected: Some("application/zip"),
        },
        FontArchiveCase {
            label: "RAR v1.5–v4 (52 61 72 21 1A 07 00)",
            bytes: &[0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x00, 0xCF],
            expected: Some("application/x-rar-compressed"),
        },
        FontArchiveCase {
            label: "RAR5 signature (0x01 at byte 6) does NOT match §6.3 7-byte RAR4 pattern",
            bytes: &[0x52, 0x61, 0x72, 0x21, 0x1A, 0x07, 0x01, 0x00],
            expected: None,
        },
    ];

    if let Some(case) = cases.first() {
        let _ = (case.label, case.bytes, case.expected);
        unimplemented!(
            "WHATWG §6.3/§6.4 archive & font pattern: {case:?} [{} vectors]",
            cases.len()
        );
    }
}
