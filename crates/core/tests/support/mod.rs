//! Shared helpers for offline Unicode conformance integration tests.

pub mod sha256;

use flate2::read::GzDecoder;
#[cfg(not(target_arch = "wasm32"))]
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

pub fn fixture_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/unicode")
        .join(relative)
}

#[cfg(target_arch = "wasm32")]
fn embedded_fixture_bytes(relative: &str) -> &'static [u8] {
    match relative {
        "16.0.0/BidiTest.txt.gz" => include_bytes!("../fixtures/unicode/16.0.0/BidiTest.txt.gz"),
        "16.0.0/BidiCharacterTest.txt.gz" => {
            include_bytes!("../fixtures/unicode/16.0.0/BidiCharacterTest.txt.gz")
        }
        "18.0.0/GraphemeBreakTest.txt.gz" => {
            include_bytes!("../fixtures/unicode/18.0.0/GraphemeBreakTest.txt.gz")
        }
        other => panic!("unregistered wasm32 unicode fixture: {other}"),
    }
}

/// Decompresses a vendored corpus and asserts its canonical uncompressed SHA-256 digest.
pub fn load_verified_fixture(relative: &str, expected_sha256: &str) -> String {
    let path = fixture_path(relative);
    let mut text = String::new();
    #[cfg(target_arch = "wasm32")]
    {
        let mut decoder = GzDecoder::new(embedded_fixture_bytes(relative));
        decoder
            .read_to_string(&mut text)
            .unwrap_or_else(|error| panic!("decompress {}: {error}", path.display()));
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let file =
            File::open(&path).unwrap_or_else(|error| panic!("open {}: {error}", path.display()));
        let mut decoder = GzDecoder::new(file);
        decoder
            .read_to_string(&mut text)
            .unwrap_or_else(|error| panic!("decompress {}: {error}", path.display()));
    }
    let actual = sha256::sha256_hex(text.as_bytes());
    assert_eq!(
        actual,
        expected_sha256,
        "fixture digest mismatch for {}",
        path.display()
    );
    text
}

/// Parses a BidiTest/BidiCharacterTest banner line and checks the expected versioned header.
pub fn assert_header(text: &str, expected_header: &str) {
    let first_line = text.lines().next().unwrap_or("");
    assert_eq!(first_line.trim(), expected_header);
}
