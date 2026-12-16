use std::path::Path;

use ironside_core::agent::ActionLogEntry;
use ironside_core::agent::Revision;
use rusqlite::{Connection, params};

use crate::store::memory::has_unresolved_pending_approval_in_purge_range;
use crate::store::{CompactionPolicy, CompactionReport, StoreError, StoreMetadata};

use super::map_sqlite_err;
use super::queries::{
    immediate_tx, insert_action_log_row, is_non_empty, load_entries, load_metadata, u64_to_i64,
    upsert_metadata,
};
use super::snapshots::latest_app_state_snapshot;

pub(super) fn prune_patches_only(
    conn: &mut Connection,
    path: Option<&Path>,
    keep_from_revision: Revision,
) -> Result<usize, StoreError> {
    exec_prune_patches(conn, path, keep_from_revision)
}

pub(super) fn purge_entries_only(
    conn: &mut Connection,
    path: Option<&Path>,
    keep_from_revision: Revision,
) -> Result<usize, StoreError> {
    exec_purge_entries(conn, path, keep_from_revision)
}

pub(super) fn compact_store(
    conn: &mut Connection,
    path: Option<&Path>,
    policy: CompactionPolicy,
) -> Result<CompactionReport, StoreError> {
    let tx = immediate_tx(conn, path)?;
    let mut meta = load_metadata(&tx, path)?.ok_or_else(|| StoreError::CompactionRejected {
        reason: "cannot compact an uninitialized store".to_string(),
    })?;

    let report = match policy {
        CompactionPolicy::PrunePatchesBefore { keep_from_revision } => {
            let effective = keep_from_revision.min(meta.current_revision);
            let pruned_patches = exec_prune_patches(&tx, path, effective)?;
            meta.patch_window_floor_revision = meta.patch_window_floor_revision.max(effective);
            upsert_metadata(&tx, path, &meta)?;
            CompactionReport {
                pruned_patches,
                purged_entries: 0,
                patch_window_floor_revision: meta.patch_window_floor_revision,
                compacted_before_revision: meta.compacted_before_revision,
            }
        }
        CompactionPolicy::PurgeEntriesBefore {
            keep_from_revision,
            allow_without_app_snapshot,
        } => {
            let effective = keep_from_revision.min(meta.current_revision);
            if !allow_without_app_snapshot {
                ensure_safe_purge_preconditions(&tx, path, effective)?;
            }

            let purged_entries = exec_purge_entries(&tx, path, effective)?;
            meta.compacted_before_revision = meta.compacted_before_revision.max(effective);
            meta.patch_window_floor_revision = meta.patch_window_floor_revision.max(effective);
            upsert_metadata(&tx, path, &meta)?;
            CompactionReport {
                pruned_patches: 0,
                purged_entries,
                patch_window_floor_revision: meta.patch_window_floor_revision,
                compacted_before_revision: meta.compacted_before_revision,
            }
        }
    };

    tx.commit().map_err(|err| map_sqlite_err(err, path))?;
    Ok(report)
}

pub(super) fn import_entries(
    conn: &mut Connection,
    path: Option<&Path>,
    meta: &StoreMetadata,
    entries: &[ActionLogEntry],
) -> Result<usize, StoreError> {
    let tx = immediate_tx(conn, path)?;
    if is_non_empty(&tx, path)? {
        return Err(StoreError::Corruption {
            detail: "cannot import NDJSON into a non-empty store".to_string(),
        });
    }

    for entry in entries {
        insert_action_log_row(&tx, path, entry)?;
    }
    upsert_metadata(&tx, path, meta)?;

    tx.commit().map_err(|err| map_sqlite_err(err, path))?;
    Ok(entries.len())
}

fn ensure_safe_purge_preconditions(
    conn: &Connection,
    path: Option<&Path>,
    effective: Revision,
) -> Result<(), StoreError> {
    let has_baseline = latest_app_state_snapshot(conn, path)?
        .is_some_and(|snap| snap.revision >= effective && snap.app_state.is_some());
    if !has_baseline {
        return Err(StoreError::CompactionRejected {
            reason: format!(
                "cannot purge entries before {effective} without an app_state checkpoint snapshot at or above {effective}"
            ),
        });
    }

    let entries = load_entries(conn, path)?;
    if has_unresolved_pending_approval_in_purge_range(&entries, effective) {
        return Err(StoreError::CompactionRejected {
            reason: format!(
                "cannot purge entries before {effective} while pending approvals exist within the purged range"
            ),
        });
    }
    Ok(())
}

fn exec_prune_patches(
    conn: &Connection,
    path: Option<&Path>,
    keep_from_revision: Revision,
) -> Result<usize, StoreError> {
    let keep_i64 = u64_to_i64(keep_from_revision.value(), "compact.keep_from_revision")?;
    conn.execute(
        "UPDATE action_log \
         SET patch_from = NULL, patch_to = NULL, patch_json = NULL \
         WHERE revision_after <= ?1 AND patch_json IS NOT NULL",
        params![keep_i64],
    )
    .map_err(|err| map_sqlite_err(err, path))
}

fn exec_purge_entries(
    conn: &Connection,
    path: Option<&Path>,
    keep_from_revision: Revision,
) -> Result<usize, StoreError> {
    let keep_i64 = u64_to_i64(keep_from_revision.value(), "compact.keep_from_revision")?;
    conn.execute(
        "DELETE FROM action_log \
         WHERE revision_after < ?1 \
            OR (revision_before < ?1 AND revision_after = ?1)",
        params![keep_i64],
    )
    .map_err(|err| map_sqlite_err(err, path))
}
