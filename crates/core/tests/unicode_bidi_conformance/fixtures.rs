use flate2::read::GzDecoder;
#[cfg(not(target_arch = "wasm32"))]
use std::fs::File;
use std::io::Read;
use std::path::PathBuf;

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

fn sha256_hex(data: &[u8]) -> String {
    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = data.to_vec();
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut schedule = [0u32; 64];
        for (i, word) in schedule.iter_mut().take(16).enumerate() {
            let base = i * 4;
            *word = u32::from_be_bytes([
                chunk[base],
                chunk[base + 1],
                chunk[base + 2],
                chunk[base + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = schedule[i - 15].rotate_right(7)
                ^ schedule[i - 15].rotate_right(18)
                ^ (schedule[i - 15] >> 3);
            let s1 = schedule[i - 2].rotate_right(17)
                ^ schedule[i - 2].rotate_right(19)
                ^ (schedule[i - 2] >> 10);
            schedule[i] = schedule[i - 16]
                .wrapping_add(s0)
                .wrapping_add(schedule[i - 7])
                .wrapping_add(s1);
        }

        let mut a = state[0];
        let mut b = state[1];
        let mut c = state[2];
        let mut d = state[3];
        let mut e = state[4];
        let mut f = state[5];
        let mut g = state[6];
        let mut h = state[7];
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(schedule[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    let mut out = String::with_capacity(64);
    for word in state {
        out.push_str(&format!("{word:08x}"));
    }
    out
}

fn fixture_path(relative: &str) -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests/fixtures/unicode")
        .join(relative)
}

#[cfg(target_arch = "wasm32")]
fn embedded_fixture_bytes(relative: &str) -> &'static [u8] {
    match relative {
        "16.0.0/BidiTest.txt.gz" => {
            include_bytes!("../fixtures/unicode/16.0.0/BidiTest.txt.gz")
        }
        "16.0.0/BidiCharacterTest.txt.gz" => {
            include_bytes!("../fixtures/unicode/16.0.0/BidiCharacterTest.txt.gz")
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
    let actual = sha256_hex(text.as_bytes());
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
