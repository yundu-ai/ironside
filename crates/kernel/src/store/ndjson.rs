use ironside_core::agent::{ActionLogEntry, LogicalTick, Revision};

use crate::app::KernelAppMetadata;

use super::{KernelStore, StoreError, StoreMetadata};

pub fn export_action_log_ndjson(entries: &[ActionLogEntry]) -> Result<String, String> {
    let mut lines = Vec::with_capacity(entries.len());
    for entry in entries {
        let line = serde_json::to_string(entry).map_err(|err| err.to_string())?;
        lines.push(line);
    }
    Ok(lines.join("\n"))
}

pub fn parse_action_log_ndjson(raw: &str) -> Result<Vec<ActionLogEntry>, String> {
    let mut entries = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let entry: ActionLogEntry = serde_json::from_str(trimmed)
            .map_err(|err| format!("invalid NDJSON entry at line {}: {err}", idx + 1))?;
        entries.push(entry);
    }
    Ok(entries)
}

/// Validates strictly increasing `seq`, monotonic revisions, and patch ranges, then bulk-imports NDJSON entries into an empty `KernelStore`.
pub fn import_action_log_ndjson_into_store<St: KernelStore>(
    store: &mut St,
    app: &KernelAppMetadata,
    raw: &str,
) -> Result<usize, StoreError> {
    let entries = parse_action_log_ndjson(raw).map_err(|reason| StoreError::Serialization {
        context: "ndjson_import".to_string(),
        reason,
    })?;

    let mut prev_seq = 0u64;
    let mut expected_rev = Revision::initial();
    let mut max_tick = LogicalTick::new(0);

    for entry in &entries {
        if entry.seq <= prev_seq {
            return Err(StoreError::Corruption {
                detail: format!(
                    "NDJSON entry seq {} is not strictly increasing after {prev_seq}",
                    entry.seq
                ),
            });
        }
        if entry.revision_before != expected_rev {
            return Err(StoreError::Corruption {
                detail: format!(
                    "NDJSON entry seq {} has revision_before {}, expected {}",
                    entry.seq, entry.revision_before, expected_rev
                ),
            });
        }
        if entry.revision_after != entry.revision_before
            && entry.revision_after != entry.revision_before.next()
        {
            return Err(StoreError::Corruption {
                detail: format!(
                    "NDJSON entry seq {} has non-monotonic revision_after {} from {}",
                    entry.seq, entry.revision_after, entry.revision_before
                ),
            });
        }
        if let Some(patch) = &entry.patch
            && (patch.from != entry.revision_before || patch.to != entry.revision_after)
        {
            return Err(StoreError::Corruption {
                detail: format!(
                    "NDJSON entry seq {} patch range ({} -> {}) does not match entry revisions ({} -> {})",
                    entry.seq, patch.from, patch.to, entry.revision_before, entry.revision_after
                ),
            });
        }

        prev_seq = entry.seq;
        expected_rev = entry.revision_after;
        max_tick = max_tick.max(entry.tick);
    }

    let meta = StoreMetadata {
        app: app.clone(),
        current_revision: expected_rev,
        current_tick: max_tick,
        next_log_seq: prev_seq.saturating_add(1),
        patch_window_floor_revision: Revision::initial(),
        compacted_before_revision: Revision::initial(),
    };

    store.import_entries(&meta, entries)
}
