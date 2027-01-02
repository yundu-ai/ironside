//! Deterministic zsync-style block-level delta patch encoder and decoder.

use std::collections::HashMap;

use super::state::UpdaterError;

const DELTA_MAGIC: &[u8; 8] = b"ISDLT01\0";
const OP_COPY_BLOCK: u8 = 0x00;
const OP_LITERAL: u8 = 0x01;

/// Encodes a deterministic block delta patch transforming `old_bytes` into `new_bytes`.
pub fn encode_block_delta(old_bytes: &[u8], new_bytes: &[u8], block_size: usize) -> Vec<u8> {
    let block_size = block_size.clamp(64, 1024 * 1024);
    let mut index: HashMap<&[u8], u32> = HashMap::new();
    for (idx, chunk) in old_bytes.chunks(block_size).enumerate() {
        if let Ok(block_idx) = u32::try_from(idx) {
            index.entry(chunk).or_insert(block_idx);
        }
    }

    let mut out = Vec::with_capacity(20 + new_bytes.len() / 2);
    out.extend_from_slice(DELTA_MAGIC);
    out.extend_from_slice(&(block_size as u32).to_le_bytes());
    out.extend_from_slice(&(new_bytes.len() as u64).to_le_bytes());

    for chunk in new_bytes.chunks(block_size) {
        if let Some(&old_idx) = index.get(chunk) {
            out.push(OP_COPY_BLOCK);
            out.extend_from_slice(&old_idx.to_le_bytes());
        } else {
            out.push(OP_LITERAL);
            out.extend_from_slice(&(chunk.len() as u32).to_le_bytes());
            out.extend_from_slice(chunk);
        }
    }
    out
}

/// Applies a deterministic block delta patch to `old_bytes`, reconstructing the full target payload.
pub fn apply_block_delta(old_bytes: &[u8], patch: &[u8]) -> Result<Vec<u8>, UpdaterError> {
    if patch.len() < 20 || &patch[..8] != DELTA_MAGIC {
        return Err(UpdaterError::DeltaPatchFailed {
            reason: "invalid block delta header".to_string(),
        });
    }
    let block_size = u32::from_le_bytes(patch[8..12].try_into().unwrap_or([0; 4])) as usize;
    let target_len = u64::from_le_bytes(patch[12..20].try_into().unwrap_or([0; 8])) as usize;
    if block_size == 0 {
        return Err(UpdaterError::DeltaPatchFailed {
            reason: "delta block_size must be non-zero".to_string(),
        });
    }

    let mut out = Vec::with_capacity(target_len.min(16 * 1024 * 1024));
    let mut pos = 20usize;
    while pos < patch.len() {
        let op = patch[pos];
        pos += 1;
        match op {
            OP_COPY_BLOCK => {
                let raw_idx =
                    patch
                        .get(pos..pos + 4)
                        .ok_or_else(|| UpdaterError::DeltaPatchFailed {
                            reason: "truncated copy-block instruction".to_string(),
                        })?;
                pos += 4;
                let block_idx = u32::from_le_bytes(raw_idx.try_into().unwrap_or([0; 4])) as usize;
                let start = block_idx.checked_mul(block_size).ok_or_else(|| {
                    UpdaterError::DeltaPatchFailed {
                        reason: "block index overflow".to_string(),
                    }
                })?;
                if start >= old_bytes.len() {
                    return Err(UpdaterError::DeltaPatchFailed {
                        reason: format!("block index {block_idx} out of bounds"),
                    });
                }
                let end = start.saturating_add(block_size).min(old_bytes.len());
                out.extend_from_slice(&old_bytes[start..end]);
            }
            OP_LITERAL => {
                let raw_len =
                    patch
                        .get(pos..pos + 4)
                        .ok_or_else(|| UpdaterError::DeltaPatchFailed {
                            reason: "truncated literal-length instruction".to_string(),
                        })?;
                pos += 4;
                let lit_len = u32::from_le_bytes(raw_len.try_into().unwrap_or([0; 4])) as usize;
                let data = patch.get(pos..pos + lit_len).ok_or_else(|| {
                    UpdaterError::DeltaPatchFailed {
                        reason: "truncated literal payload".to_string(),
                    }
                })?;
                pos += lit_len;
                out.extend_from_slice(data);
            }
            other => {
                return Err(UpdaterError::DeltaPatchFailed {
                    reason: format!("unknown delta opcode 0x{other:02x}"),
                });
            }
        }
    }
    if out.len() != target_len {
        return Err(UpdaterError::DeltaPatchFailed {
            reason: format!(
                "reconstructed length mismatch: expected {target_len}, got {}",
                out.len()
            ),
        });
    }
    Ok(out)
}
