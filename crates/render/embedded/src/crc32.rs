//! IEEE Std 802.3-2022 / ISO/IEC 13239 / ITU-T V.42 (03/2002) CRC-32/ISO-HDLC checksum.
//!
//! Parameters:
//! - Reflected polynomial: `0xEDB88320`
//! - Initial value: `0xFFFFFFFF`
//! - Final XOR: `0xFFFFFFFF`
//! - Normative check value: `crc32_ieee(b"123456789") == 0xCBF43926`
//!
//! Matches Ethernet, PNG, ZIP, `crc32fast`, and ESP-IDF `esp_rom_crc32_le`.

const POLY_REFLECTED: u32 = 0xEDB8_8320;

const CRC32_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut i = 0usize;
    while i < 256 {
        let mut crc = i as u32;
        let mut bit = 0;
        while bit < 8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ POLY_REFLECTED;
            } else {
                crc >>= 1;
            }
            bit += 1;
        }
        table[i] = crc;
        i += 1;
    }
    table
};

/// Computes the IEEE 802.3 / ISO-HDLC CRC-32 over `data`.
pub const fn crc32_ieee(data: &[u8]) -> u32 {
    crc32_update(0xFFFF_FFFF, data) ^ 0xFFFF_FFFF
}

/// Incremental IEEE 802.3 CRC-32 update helper (start with `0xFFFF_FFFF`, finalize with `^ 0xFFFF_FFFF`).
pub const fn crc32_update(mut crc: u32, data: &[u8]) -> u32 {
    let mut i = 0usize;
    while i < data.len() {
        let idx = ((crc ^ (data[i] as u32)) & 0xFF) as usize;
        crc = (crc >> 8) ^ CRC32_TABLE[idx];
        i += 1;
    }
    crc
}
