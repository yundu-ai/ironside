//! Byte-mode codeword encoding, GF(256) Reed-Solomon ECC, BCH format/version words,
//! and test-only verification decoding helpers for QR Code Versions 1–8 (ECC Level L).

/// Specification for a single QR version at Error Correction Level L.
#[derive(Debug, Clone, Copy)]
pub(super) struct VersionSpec {
    pub version: u8,
    pub data_codewords: usize,
    pub ecc_per_block: usize,
    pub blocks: usize,
    pub alignment_centers: &'static [usize],
}

/// ISO/IEC 18004 Table 7 & Table 9 (ECC Level L, Versions 1–8).
pub(super) const VERSION_SPECS: [VersionSpec; 8] = [
    VersionSpec {
        version: 1,
        data_codewords: 19,
        ecc_per_block: 7,
        blocks: 1,
        alignment_centers: &[],
    },
    VersionSpec {
        version: 2,
        data_codewords: 34,
        ecc_per_block: 10,
        blocks: 1,
        alignment_centers: &[6, 18],
    },
    VersionSpec {
        version: 3,
        data_codewords: 55,
        ecc_per_block: 15,
        blocks: 1,
        alignment_centers: &[6, 22],
    },
    VersionSpec {
        version: 4,
        data_codewords: 80,
        ecc_per_block: 20,
        blocks: 1,
        alignment_centers: &[6, 26],
    },
    VersionSpec {
        version: 5,
        data_codewords: 108,
        ecc_per_block: 26,
        blocks: 1,
        alignment_centers: &[6, 30],
    },
    VersionSpec {
        version: 6,
        data_codewords: 136,
        ecc_per_block: 18,
        blocks: 2,
        alignment_centers: &[6, 34],
    },
    VersionSpec {
        version: 7,
        data_codewords: 156,
        ecc_per_block: 20,
        blocks: 2,
        alignment_centers: &[6, 22, 38],
    },
    VersionSpec {
        version: 8,
        data_codewords: 194,
        ecc_per_block: 24,
        blocks: 2,
        alignment_centers: &[6, 24, 42],
    },
];

pub(super) fn select_version(payload_len: usize) -> Result<VersionSpec, String> {
    for spec in VERSION_SPECS {
        if payload_len + 2 <= spec.data_codewords {
            return Ok(spec);
        }
    }
    Err(format!(
        "QR payload length {payload_len} exceeds Version 8-L capacity (192 bytes)"
    ))
}

pub(super) fn encode_byte_data_codewords(payload: &[u8], data_codewords: usize) -> Vec<u8> {
    let mut bits = Vec::with_capacity(data_codewords * 8);
    push_bits(&mut bits, 0b0100, 4); // Byte mode indicator
    push_bits(&mut bits, payload.len() as u32, 8);
    for &b in payload {
        push_bits(&mut bits, u32::from(b), 8);
    }

    let capacity_bits = data_codewords * 8;
    let terminator = (capacity_bits - bits.len()).min(4);
    push_bits(&mut bits, 0, terminator);
    while bits.len() % 8 != 0 {
        bits.push(false);
    }

    let mut out = Vec::with_capacity(data_codewords);
    for chunk in bits.chunks_exact(8) {
        let mut byte = 0u8;
        for &bit in chunk {
            byte = (byte << 1) | u8::from(bit);
        }
        out.push(byte);
    }

    let mut pad_toggle = false;
    while out.len() < data_codewords {
        out.push(if pad_toggle { 0x11 } else { 0xEC });
        pad_toggle = !pad_toggle;
    }
    out
}

fn push_bits(bits: &mut Vec<bool>, val: u32, count: usize) {
    for shift in (0..count).rev() {
        bits.push(((val >> shift) & 1) != 0);
    }
}

pub(super) fn build_interleaved_codewords(data: &[u8], spec: VersionSpec) -> Vec<u8> {
    let block_data_len = spec.data_codewords / spec.blocks;
    let mut data_blocks = Vec::with_capacity(spec.blocks);
    let mut ecc_blocks = Vec::with_capacity(spec.blocks);
    let poly = rs_generator_poly(spec.ecc_per_block);

    for b in 0..spec.blocks {
        let slice = &data[b * block_data_len..(b + 1) * block_data_len];
        data_blocks.push(slice);
        ecc_blocks.push(rs_compute_remainder(slice, &poly));
    }

    let mut out = Vec::with_capacity(spec.data_codewords + spec.ecc_per_block * spec.blocks);
    for i in 0..block_data_len {
        for block in &data_blocks {
            out.push(block[i]);
        }
    }
    for i in 0..spec.ecc_per_block {
        for ecc in &ecc_blocks {
            out.push(ecc[i]);
        }
    }
    out
}

/// GF(256) multiplication modulo primitive polynomial `0x11D`.
pub(crate) fn gf_mul(mut x: u8, mut y: u8) -> u8 {
    let mut acc = 0u8;
    for _ in 0..8 {
        if (y & 1) != 0 {
            acc ^= x;
        }
        let hi = (x & 0x80) != 0;
        x <<= 1;
        if hi {
            x ^= 0x1D;
        }
        y >>= 1;
    }
    acc
}

/// Computes Reed-Solomon generator polynomial coefficients (excluding leading 1).
pub(crate) fn rs_generator_poly(degree: usize) -> Vec<u8> {
    let mut coeffs = vec![0u8; degree];
    coeffs[degree - 1] = 1;
    let mut root = 1u8;
    for _ in 0..degree {
        for j in 0..degree {
            coeffs[j] = gf_mul(coeffs[j], root);
            if j + 1 < degree {
                coeffs[j] ^= coeffs[j + 1];
            }
        }
        root = gf_mul(root, 2);
    }
    coeffs
}

/// Computes Reed-Solomon ECC remainder bytes for `data` with generator `poly`.
pub(crate) fn rs_compute_remainder(data: &[u8], poly: &[u8]) -> Vec<u8> {
    let mut rem = vec![0u8; poly.len()];
    for &byte in data {
        let factor = byte ^ rem[0];
        rem.rotate_left(1);
        *rem.last_mut().expect("non-empty ecc") = 0;
        for (r, &g) in rem.iter_mut().zip(poly.iter()) {
            *r ^= gf_mul(g, factor);
        }
    }
    rem
}

/// Computes the 15-bit BCH(15, 5) format information word for ECC Level L (`01`) and `mask`.
pub(crate) fn compute_format_bits(mask: u8) -> u16 {
    let data = (0b01u16 << 3) | u16::from(mask & 0x07);
    let mut rem = data;
    for _ in 0..10 {
        rem = (rem << 1) ^ (((rem >> 9) & 1) * 0x537);
    }
    ((data << 10) | rem) ^ 0x5412
}

/// Computes the 18-bit BCH(18, 6) version information word for Version >= 7.
pub(crate) fn compute_version_bits(version: u8) -> u32 {
    let mut rem = u32::from(version);
    for _ in 0..12 {
        rem = (rem << 1) ^ (((rem >> 11) & 1) * 0x1F25);
    }
    (u32::from(version) << 12) | rem
}

#[cfg(test)]
pub(super) fn decode_byte_data_codewords(codewords: &[u8]) -> Result<Vec<u8>, String> {
    if codewords.len() < 2 {
        return Err("data codewords too short".to_string());
    }
    let mode = codewords[0] >> 4;
    if mode != 0b0100 {
        return Err(format!(
            "unexpected QR mode {mode:#06b}, expected Byte mode"
        ));
    }
    let len = usize::from(((codewords[0] & 0x0F) << 4) | (codewords[1] >> 4));
    if len + 2 > codewords.len() {
        return Err(format!(
            "decoded payload length {len} exceeds available data codewords"
        ));
    }
    let mut payload = Vec::with_capacity(len);
    for i in 0..len {
        let hi = (codewords[i + 1] & 0x0F) << 4;
        let lo = codewords[i + 2] >> 4;
        payload.push(hi | lo);
    }
    Ok(payload)
}

#[cfg(test)]
pub(super) fn deinterleave_and_verify_rs(
    interleaved: &[u8],
    spec: VersionSpec,
) -> Result<Vec<u8>, String> {
    let block_data_len = spec.data_codewords / spec.blocks;
    let mut data_blocks = vec![Vec::with_capacity(block_data_len); spec.blocks];
    let mut ecc_blocks = vec![Vec::with_capacity(spec.ecc_per_block); spec.blocks];

    let mut idx = 0;
    for _ in 0..block_data_len {
        for block in &mut data_blocks {
            block.push(interleaved[idx]);
            idx += 1;
        }
    }
    for _ in 0..spec.ecc_per_block {
        for ecc in &mut ecc_blocks {
            ecc.push(interleaved[idx]);
            idx += 1;
        }
    }

    let poly = rs_generator_poly(spec.ecc_per_block);
    let mut flat_data = Vec::with_capacity(spec.data_codewords);
    for (b, (d, e)) in data_blocks.iter().zip(ecc_blocks.iter()).enumerate() {
        let expected_ecc = rs_compute_remainder(d, &poly);
        if expected_ecc != *e {
            return Err(format!("Reed-Solomon mismatch in block {b}"));
        }
        flat_data.extend_from_slice(d);
    }
    Ok(flat_data)
}
