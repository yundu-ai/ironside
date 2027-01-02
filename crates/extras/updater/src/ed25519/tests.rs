use super::*;
use crate::crypto::{hex_decode_array, hex_encode, sha256_hex, sha512};

#[test]
fn nist_sha256_and_sha512_official_test_vectors() {
    assert_eq!(
        sha256_hex(b""),
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
    );
    assert_eq!(
        sha256_hex(b"abc"),
        "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
    );
    assert_eq!(
        sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
        "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
    );

    assert_eq!(
        hex_encode(&sha512(b"")),
        "cf83e1357eefb8bdf1542850d66d8007d620e4050b5715dc83f4a921d36ce9ce\
         47d0d13c5d85f2b0ff8318d2877eec2f63b931bd47417a81a538327af927da3e"
    );
    assert_eq!(
        hex_encode(&sha512(b"abc")),
        "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a\
         2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f"
    );
    assert_eq!(
        hex_encode(&sha512(
            b"abcdefghbcdefghicdefghijdefghijkefghijklfghijklmghijklmnhijklmno\
              ijklmnopjklmnopqklmnopqrlmnopqrsmnopqrstnopqrstu"
        )),
        "8e959b75dae313da8cf4f72814fc143f8f7779c6eb9f7fa17299aeadb6889018\
         501d289e4900f7e4331b99dec4b5433ac7d329eeb6dd26545e96e55b874be909"
    );
}

#[test]
fn rfc8032_section_7_1_ed25519_official_test_vectors() {
    let vectors: [(&str, &str, &[u8], &str); 3] = [
        // RFC 8032 Section 7.1 TEST 1 (empty message)
        (
            "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60",
            "d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a",
            b"",
            "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155\
             5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b",
        ),
        // RFC 8032 Section 7.1 TEST 2 (1-byte message 0x72)
        (
            "4ccd089b28ff96da9db6c346ec114e0f5b8a319f35aba624da8cf6ed4fb8a6fb",
            "3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c",
            &[0x72],
            "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da\
             085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00",
        ),
        // RFC 8032 Section 7.1 TEST 3 (2-byte message 0xaf82)
        (
            "c5aa8df43f9f837bedb7442f31dcb7b166d38535076f094b85ce3a2e0b4458f7",
            "fc51cd8e6218a1a38da47ed00230f0580816ed13ba3303ac5deb911548908025",
            &[0xaf, 0x82],
            "6291d657deec24024827e69c3abe01a30ce548a284743a445e3680d7db5ac3ac\
             18ff9b538d16f290ae67f760984dc6594a7c15e9716ed28dc027beceea1ec40a",
        ),
    ];

    for (idx, (seed_hex, pk_hex, msg, sig_hex)) in vectors.into_iter().enumerate() {
        let seed = hex_decode_array::<32>(seed_hex, "seed").expect("valid seed");
        let expected_pk = hex_decode_array::<32>(pk_hex, "pk").expect("valid pk");
        let expected_sig = hex_decode_array::<64>(sig_hex, "sig").expect("valid sig");

        let derived_pk = ed25519_public_key_from_seed(&seed);
        assert_eq!(derived_pk, expected_pk, "TV{} public key mismatch", idx + 1);

        let produced_sig = ed25519_sign(&seed, msg);
        assert_eq!(
            produced_sig,
            expected_sig,
            "TV{} signature mismatch",
            idx + 1
        );
        assert!(
            ed25519_verify(&expected_pk, msg, &expected_sig),
            "TV{} valid signature must verify",
            idx + 1
        );

        let mut bad_sig = expected_sig;
        bad_sig[0] ^= 0x01;
        assert!(!ed25519_verify(&expected_pk, msg, &bad_sig));
    }
}

#[test]
fn ed25519_rejects_malleability_noncanonical_encodings_and_all_small_order_points() {
    let seed = hex_decode_array::<32>(
        "9d61b19deffd5a60ba844af492ec2cc44449c5697b326919703bac031cae7f60",
        "seed",
    )
    .expect("seed");
    let pk = ed25519_public_key_from_seed(&seed);
    let sig = ed25519_sign(&seed, b"ironside-release");
    assert!(ed25519_verify(&pk, b"ironside-release", &sig));

    // Malleable scalar S' = S + L (S >= L must be rejected).
    let mut malleable = sig;
    let mut carry = 0u16;
    for i in 0..32 {
        let sum = u16::from(malleable[32 + i]) + u16::from(ORDER_L_BYTES[i]) + carry;
        malleable[32 + i] = sum as u8;
        carry = sum >> 8;
    }
    assert!(!ed25519_verify(&pk, b"ironside-release", &malleable));

    // All 8 small-order Edwards25519 subgroup points (orders 1, 2, 4, 8) must be rejected.
    let small_order_hexes = [
        "0100000000000000000000000000000000000000000000000000000000000000",
        "ecffffffffffffffffffffffffffffffffffffffffffffffffffffffffffff7f",
        "0000000000000000000000000000000000000000000000000000000000000000",
        "0000000000000000000000000000000000000000000000000000000000000080",
        "c7176a703d4dd84fba3c0b760d10670f2a2053fa2c39ccc64ec7fd7792ac037a",
        "c7176a703d4dd84fba3c0b760d10670f2a2053fa2c39ccc64ec7fd7792ac03fa",
        "26e8958fc2b227b045c3f489f2ef98f0d5dfac05d3c63339b13802886d53fc05",
        "26e8958fc2b227b045c3f489f2ef98f0d5dfac05d3c63339b13802886d53fc85",
    ];
    for hex_pt in small_order_hexes {
        let pt = hex_decode_array::<32>(hex_pt, "small-order point").expect("hex");
        let parsed = ExtPoint::from_bytes_strict(&pt).expect("valid curve point");
        assert!(
            parsed.is_small_order(),
            "point {hex_pt} must be small-order"
        );
        let mut forged = [0u8; 64];
        forged[..32].copy_from_slice(&pt);
        assert!(!ed25519_verify(&pt, b"anything", &forged));
        assert!(!ed25519_verify(&pk, b"anything", &forged));
    }

    // Non-canonical y == p (2^255 - 19) and x == 0 with sign bit 1 must be rejected.
    let mut non_canon_pk = [0xffu8; 32];
    non_canon_pk[0] = 0xed;
    non_canon_pk[31] = 0x7f;
    assert!(!ed25519_verify(&non_canon_pk, b"anything", &sig));

    let mut bad_sign_identity = [0u8; 32];
    bad_sign_identity[0] = 0x01;
    bad_sign_identity[31] = 0x80;
    assert!(!ed25519_verify(&bad_sign_identity, b"anything", &sig));
}
