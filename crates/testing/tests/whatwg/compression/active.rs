//! Active RFC 1952 header and trailer conformance checks against real shipped
//! `.gz` fixtures in the Ironside repository.

use std::path::PathBuf;

const UNICODE_GZIP_FIXTURES: &[&str] = &[
    "16.0.0/BidiCharacterTest.txt.gz",
    "16.0.0/BidiTest.txt.gz",
    "18.0.0/GraphemeBreakTest.txt.gz",
];

fn unicode_fixture_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("core")
        .join("tests")
        .join("fixtures")
        .join("unicode")
}

/// Validated repository `.gz` fixtures used by Ironside's Unicode conformance suite.
#[test]
fn compression_3_repository_unicode_gzip_fixtures_present_and_rfc1952_magic() {
    let root = unicode_fixture_root();

    for rel in UNICODE_GZIP_FIXTURES {
        let path = root.join(rel);
        let bytes = std::fs::read(&path)
            .unwrap_or_else(|err| panic!("expected real .gz fixture {}: {err}", path.display()));
        // RFC 1952 minimum member size is 18 bytes (10-byte header + 8-byte trailer).
        assert!(
            bytes.len() >= 18,
            "fixture {} shorter than RFC 1952 minimum",
            path.display()
        );
        // RFC 1952 §2.3.1: ID1=0x1F, ID2=0x8B, CM=8 (DEFLATE), reserved FLG bits 5..7 MUST be 0.
        assert_eq!(bytes[0], 0x1F, "ID1 mismatch for {rel}");
        assert_eq!(bytes[1], 0x8B, "ID2 mismatch for {rel}");
        assert_eq!(bytes[2], 0x08, "CM != 8 (DEFLATE) for {rel}");
        assert_eq!(bytes[3] & 0xE0, 0, "reserved FLG bits set for {rel}");
        // RFC 1952 §2.3.1: XFL for CM=8 uses 0 (default), 2 (max compression), or 4 (fastest).
        assert!(
            matches!(bytes[8], 0 | 2 | 4),
            "unexpected XFL={} for {rel}",
            bytes[8]
        );
        let crc32 = u32::from_le_bytes(bytes[bytes.len() - 8..bytes.len() - 4].try_into().unwrap());
        assert_ne!(crc32, 0, "expected non-zero CRC32 trailer for {rel}");
        let isize_val = u32::from_le_bytes(bytes[bytes.len() - 4..].try_into().unwrap());
        assert!(isize_val > 0, "expected non-zero ISIZE trailer for {rel}");
        assert!(
            (isize_val as usize) > bytes.len(),
            "expected text fixture {rel} uncompressed ISIZE ({isize_val}) > compressed len ({})",
            bytes.len()
        );
    }
}

/// RFC 1952 §2.3.1 optional header framing (`FEXTRA`/`FNAME`/`FCOMMENT`/`FHCRC`)
/// and 8-byte trailer boundary validation on real shipped `.gz` fixtures.
#[test]
fn compression_3_repository_gzip_fixtures_rfc1952_header_and_trailer_structure() {
    const FHCRC: u8 = 0x02;
    const FEXTRA: u8 = 0x04;
    const FNAME: u8 = 0x08;
    const FCOMMENT: u8 = 0x10;

    let root = unicode_fixture_root();

    for rel in UNICODE_GZIP_FIXTURES {
        let path = root.join(rel);
        let bytes = std::fs::read(&path)
            .unwrap_or_else(|err| panic!("expected real .gz fixture {}: {err}", path.display()));
        let flg = bytes[3];
        let mut cursor = 10usize;

        if flg & FEXTRA != 0 {
            assert!(cursor + 2 <= bytes.len(), "truncated FEXTRA XLEN in {rel}");
            let xlen = u16::from_le_bytes([bytes[cursor], bytes[cursor + 1]]) as usize;
            cursor += 2 + xlen;
            assert!(
                cursor <= bytes.len(),
                "FEXTRA exceeds fixture size in {rel}"
            );
        }
        if flg & FNAME != 0 {
            let nul = bytes[cursor..]
                .iter()
                .position(|&b| b == 0)
                .unwrap_or_else(|| panic!("unterminated FNAME in {rel}"));
            cursor += nul + 1;
        }
        if flg & FCOMMENT != 0 {
            let nul = bytes[cursor..]
                .iter()
                .position(|&b| b == 0)
                .unwrap_or_else(|| panic!("unterminated FCOMMENT in {rel}"));
            cursor += nul + 1;
        }
        if flg & FHCRC != 0 {
            cursor += 2;
        }

        let trailer_start = bytes.len() - 8;
        assert!(
            cursor < trailer_start,
            "empty DEFLATE payload range [{cursor}..{trailer_start}) in {rel}"
        );
        // First DEFLATE block header must not use reserved BTYPE=11 (bits 1..=2).
        let first_btype = (bytes[cursor] >> 1) & 0x03;
        assert_ne!(
            first_btype, 0x03,
            "reserved DEFLATE BTYPE=11 at payload start in {rel}"
        );
    }
}
