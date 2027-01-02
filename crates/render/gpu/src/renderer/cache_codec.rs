//! Binary envelope framing (magic + version + key hash + IEEE CRC32), FNV-1a hashing, and
//! atomic temp-file replacement for persistent GPU pipeline caches (ADR-0029).

use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

pub(super) const ENVELOPE_MAGIC: &[u8; 4] = b"IRPC";
pub(super) const ENVELOPE_VERSION: u32 = 1;
const ENVELOPE_HEADER_LEN: usize = 28;
const FLAG_HARDWARE_BLOB: u32 = 1;

/// Pure-Rust FNV-1a 64-bit hash used for deterministic shader, driver, and cache key fingerprints.
pub(crate) fn fnv1a_64(bytes: &[u8]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Computes a deterministic 64-bit fingerprint across all embedded WGSL shader sources.
pub(crate) fn combined_wgsl_hash(sources: &[&str]) -> u64 {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for src in sources {
        for &b in src.as_bytes() {
            hash ^= u64::from(b);
            hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
        }
        hash ^= 0xff;
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

/// Pure-Rust IEEE 802.3 CRC32 checksum.
pub(crate) fn crc32_ieee(bytes: &[u8]) -> u32 {
    let mut crc = 0xFFFF_FFFFu32;
    for &b in bytes {
        crc ^= u32::from(b);
        for _ in 0..8 {
            let mask = (crc & 1).wrapping_neg();
            crc = (crc >> 1) ^ (0xEDB8_8320u32 & mask);
        }
    }
    !crc
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum EnvelopeReadResult {
    Valid {
        is_hardware_blob: bool,
        payload: Vec<u8>,
    },
    VersionMismatch,
    Corrupt,
}

pub(super) fn encode_envelope(
    version: u32,
    key_hash: u64,
    is_hardware_blob: bool,
    payload: &[u8],
) -> Vec<u8> {
    let flags = if is_hardware_blob {
        FLAG_HARDWARE_BLOB
    } else {
        0
    };
    let payload_len = payload.len() as u32;
    let mut header = [0u8; ENVELOPE_HEADER_LEN];
    header[0..4].copy_from_slice(ENVELOPE_MAGIC);
    header[4..8].copy_from_slice(&version.to_le_bytes());
    header[8..16].copy_from_slice(&key_hash.to_le_bytes());
    header[16..20].copy_from_slice(&flags.to_le_bytes());
    header[20..24].copy_from_slice(&payload_len.to_le_bytes());

    let mut crc_input = Vec::with_capacity(24 + payload.len());
    crc_input.extend_from_slice(&header[0..24]);
    crc_input.extend_from_slice(payload);
    let checksum = crc32_ieee(&crc_input);
    header[24..28].copy_from_slice(&checksum.to_le_bytes());

    let mut out = Vec::with_capacity(ENVELOPE_HEADER_LEN + payload.len());
    out.extend_from_slice(&header);
    out.extend_from_slice(payload);
    out
}

pub(super) fn decode_envelope(bytes: &[u8], expected_key_hash: u64) -> EnvelopeReadResult {
    if bytes.len() < ENVELOPE_HEADER_LEN || &bytes[0..4] != ENVELOPE_MAGIC {
        return EnvelopeReadResult::Corrupt;
    }
    let version = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
    let key_hash = u64::from_le_bytes([
        bytes[8], bytes[9], bytes[10], bytes[11], bytes[12], bytes[13], bytes[14], bytes[15],
    ]);
    let flags = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let payload_len = u32::from_le_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]) as usize;
    let stored_crc = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);

    if bytes.len() != ENVELOPE_HEADER_LEN.saturating_add(payload_len) {
        return EnvelopeReadResult::Corrupt;
    }

    let payload = &bytes[ENVELOPE_HEADER_LEN..];
    let mut crc_input = Vec::with_capacity(24 + payload.len());
    crc_input.extend_from_slice(&bytes[0..24]);
    crc_input.extend_from_slice(payload);
    if crc32_ieee(&crc_input) != stored_crc {
        return EnvelopeReadResult::Corrupt;
    }

    if version != ENVELOPE_VERSION || key_hash != expected_key_hash {
        return EnvelopeReadResult::VersionMismatch;
    }

    EnvelopeReadResult::Valid {
        is_hardware_blob: (flags & FLAG_HARDWARE_BLOB) != 0,
        payload: payload.to_vec(),
    }
}

pub(super) fn purge_stale_slot_files(
    cache_dir: &Path,
    slot_prefix: &str,
    active_path: &Path,
) -> usize {
    let Ok(entries) = std::fs::read_dir(cache_dir) else {
        return 0;
    };
    let mut removed = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        if path == active_path || !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if name.starts_with(slot_prefix)
            && name.ends_with(".bin")
            && std::fs::remove_file(&path).is_ok()
        {
            removed += 1;
        }
    }
    removed
}

pub(super) fn atomic_write_file(target: &Path, bytes: &[u8]) -> std::io::Result<()> {
    static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);
    let parent = target.parent().unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)?;
    let seq = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let file_name = target
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("cache.bin");
    let tmp_path = parent.join(format!(".{file_name}.{pid}.{seq}.tmp"));

    if let Err(err) = std::fs::write(&tmp_path, bytes) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }
    if let Err(err) = std::fs::rename(&tmp_path, target) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(())
}

pub(super) fn sanitize_slug(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
        } else if !out.ends_with('_') {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "unknown".to_string()
    } else {
        trimmed.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::renderer::pipeline::cache::PipelineCacheKey;

    fn sample_key(wgsl_hash: u64) -> PipelineCacheKey {
        PipelineCacheKey {
            vendor: 0x106b,
            device: 0x0042,
            driver_hash: fnv1a_64(b"driver-1.0"),
            format_name: "Rgba8UnormSrgb".into(),
            msaa_samples: 4,
            wgsl_hash,
            crate_version: "0.6.0".into(),
        }
    }

    #[test]
    fn key_generates_deterministic_filesystem_safe_filenames() {
        let k1 = sample_key(100);
        let k2 = sample_key(100);
        let k3 = sample_key(101);

        assert_eq!(k1.cache_file_name(), k2.cache_file_name());
        assert_ne!(k1.cache_file_name(), k3.cache_file_name());
        assert_eq!(k1.slot_prefix(), k3.slot_prefix());

        let unsafe_key = PipelineCacheKey {
            format_name: "../Weird/Format:Name!".into(),
            ..k1
        };
        let name = unsafe_key.cache_file_name();
        assert!(!name.contains('/') && !name.contains('\\') && !name.contains(".."));
        assert!(name.ends_with(".bin"));
    }

    #[test]
    fn envelope_detects_truncation_bitflips_and_version_mismatch() {
        let key = sample_key(777);
        let hash = key.fingerprint_hash();
        let encoded = encode_envelope(ENVELOPE_VERSION, hash, true, b"compiled-pipeline-blob");

        assert_eq!(
            decode_envelope(&encoded, hash),
            EnvelopeReadResult::Valid {
                is_hardware_blob: true,
                payload: b"compiled-pipeline-blob".to_vec(),
            }
        );
        assert_eq!(
            decode_envelope(&encoded[..encoded.len() - 3], hash),
            EnvelopeReadResult::Corrupt
        );

        let mut flipped = encoded.clone();
        let last = flipped.len() - 1;
        flipped[last] ^= 0x55;
        assert_eq!(decode_envelope(&flipped, hash), EnvelopeReadResult::Corrupt);

        let old_ver = encode_envelope(ENVELOPE_VERSION + 1, hash, true, b"old-blob");
        assert_eq!(
            decode_envelope(&old_ver, hash),
            EnvelopeReadResult::VersionMismatch
        );
        assert_eq!(
            decode_envelope(&encoded, hash ^ 1),
            EnvelopeReadResult::VersionMismatch
        );
    }
}
