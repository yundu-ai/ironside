use std::path::Path;

use ironside_core::agent::{ActionLogEntry, LogicalTick, Revision, RevisionPatch};
use rusqlite::{Connection, OptionalExtension, Transaction, TransactionBehavior, params};

use crate::app::KernelAppMetadata;
use crate::store::{PatchRange, SnapshotRecord, StoreError, StoreMetadata};

use super::map_sqlite_err;
use super::snapshots::insert_snapshot_and_prune;

pub(super) fn immediate_tx<'c>(
    conn: &'c mut Connection,
    path: Option<&Path>,
) -> Result<Transaction<'c>, StoreError> {
    conn.transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(|err| map_sqlite_err(err, path))
}

pub(super) fn load_metadata(
    conn: &Connection,
    path: Option<&Path>,
) -> Result<Option<StoreMetadata>, StoreError> {
    let row = conn
        .query_row(
            "SELECT app_id, app_name, app_version, current_revision, current_tick, \
                    next_log_seq, patch_window_floor_revision, compacted_before_revision \
             FROM store_meta WHERE id = 1",
            [],
            |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                    r.get::<_, i64>(3)?,
                    r.get::<_, i64>(4)?,
                    r.get::<_, i64>(5)?,
                    r.get::<_, i64>(6)?,
                    r.get::<_, i64>(7)?,
                ))
            },
        )
        .optional()
        .map_err(|err| map_sqlite_err(err, path))?;

    match row {
        None => Ok(None),
        Some((id, name, version, rev, tick, next_seq, floor, compacted)) => {
            Ok(Some(StoreMetadata {
                app: KernelAppMetadata::new(id, name, version),
                current_revision: Revision::new(i64_to_u64(rev, "store_meta.current_revision")?),
                current_tick: LogicalTick::new(i64_to_u64(tick, "store_meta.current_tick")?),
                next_log_seq: i64_to_u64(next_seq, "store_meta.next_log_seq")?,
                patch_window_floor_revision: Revision::new(i64_to_u64(
                    floor,
                    "store_meta.patch_window_floor_revision",
                )?),
                compacted_before_revision: Revision::new(i64_to_u64(
                    compacted,
                    "store_meta.compacted_before_revision",
                )?),
            }))
        }
    }
}

pub(super) fn initialize_store(
    conn: &mut Connection,
    path: Option<&Path>,
    meta: &StoreMetadata,
    initial: &SnapshotRecord,
) -> Result<(), StoreError> {
    let tx = immediate_tx(conn, path)?;
    if is_non_empty(&tx, path)? {
        return Err(StoreError::Corruption {
            detail: "cannot initialize a non-empty SQLite kernel store".to_string(),
        });
    }

    upsert_metadata(&tx, path, meta)?;
    insert_snapshot_and_prune(&tx, path, initial)?;
    tx.commit().map_err(|err| map_sqlite_err(err, path))
}

pub(super) fn append_entry(
    conn: &mut Connection,
    path: Option<&Path>,
    entry: &ActionLogEntry,
) -> Result<(), StoreError> {
    let tx = immediate_tx(conn, path)?;
    insert_action_log_row(&tx, path, entry)?;
    tx.commit().map_err(|err| map_sqlite_err(err, path))
}

pub(super) fn commit_entry(
    conn: &mut Connection,
    path: Option<&Path>,
    entry: &ActionLogEntry,
    meta: &StoreMetadata,
    snapshot: Option<&SnapshotRecord>,
) -> Result<(), StoreError> {
    let tx = immediate_tx(conn, path)?;
    insert_action_log_row(&tx, path, entry)?;
    if let Some(snap) = snapshot {
        insert_snapshot_and_prune(&tx, path, snap)?;
    }
    upsert_metadata(&tx, path, meta)?;
    tx.commit().map_err(|err| map_sqlite_err(err, path))
}

pub(super) fn load_entries(
    conn: &Connection,
    path: Option<&Path>,
) -> Result<Vec<ActionLogEntry>, StoreError> {
    let mut stmt = conn
        .prepare("SELECT entry_json, patch_json FROM action_log ORDER BY seq ASC")
        .map_err(|err| map_sqlite_err(err, path))?;

    let mut rows = stmt.query([]).map_err(|err| map_sqlite_err(err, path))?;
    let mut entries = Vec::new();
    while let Some(row) = rows.next().map_err(|err| map_sqlite_err(err, path))? {
        let entry_json: String = row.get(0).map_err(|err| map_sqlite_err(err, path))?;
        let patch_json: Option<String> = row.get(1).map_err(|err| map_sqlite_err(err, path))?;

        let mut entry: ActionLogEntry =
            serde_json::from_str(&entry_json).map_err(|err| StoreError::Serialization {
                context: "action_log.entry_json".to_string(),
                reason: err.to_string(),
            })?;
        entry.patch = match patch_json {
            Some(raw) => Some(serde_json::from_str::<RevisionPatch>(&raw).map_err(|err| {
                StoreError::Serialization {
                    context: "action_log.patch_json".to_string(),
                    reason: err.to_string(),
                }
            })?),
            None => None,
        };
        entries.push(entry);
    }

    Ok(entries)
}

pub(super) fn oldest_patch_base(
    conn: &Connection,
    path: Option<&Path>,
) -> Result<Option<Revision>, StoreError> {
    let raw: Option<i64> = conn
        .query_row(
            "SELECT patch_from FROM action_log \
             WHERE patch_json IS NOT NULL \
             ORDER BY seq ASC LIMIT 1",
            [],
            |row| row.get(0),
        )
        .optional()
        .map_err(|err| map_sqlite_err(err, path))?;

    match raw {
        Some(v) => Ok(Some(Revision::new(i64_to_u64(v, "action_log.patch_from")?))),
        None => Ok(None),
    }
}

pub(super) fn patches_since(
    conn: &Connection,
    path: Option<&Path>,
    since: Revision,
    current: Revision,
) -> Result<PatchRange, StoreError> {
    if since == current {
        return Ok(PatchRange::UpToDate);
    }
    if since > current {
        return Ok(PatchRange::InvalidRange { since, current });
    }

    let floor =
        load_metadata(conn, path)?.map_or(Revision::initial(), |m| m.patch_window_floor_revision);
    if since < floor {
        return Ok(PatchRange::WindowExceeded {
            oldest_available: oldest_patch_base(conn, path)?,
        });
    }

    let since_i64 = u64_to_i64(since.value(), "patches_since.since")?;
    let current_i64 = u64_to_i64(current.value(), "patches_since.current")?;

    let mut stmt = conn
        .prepare(
            "SELECT patch_from, patch_to, patch_json FROM action_log \
             WHERE patch_json IS NOT NULL AND patch_to > ?1 AND patch_to <= ?2 \
             ORDER BY patch_to ASC, seq ASC",
        )
        .map_err(|err| map_sqlite_err(err, path))?;

    let mut rows = stmt
        .query(params![since_i64, current_i64])
        .map_err(|err| map_sqlite_err(err, path))?;

    let mut patches = Vec::new();
    let mut cursor = since;

    while let Some(row) = rows.next().map_err(|err| map_sqlite_err(err, path))? {
        let from_raw: i64 = row.get(0).map_err(|err| map_sqlite_err(err, path))?;
        let to_raw: i64 = row.get(1).map_err(|err| map_sqlite_err(err, path))?;
        let patch_json: String = row.get(2).map_err(|err| map_sqlite_err(err, path))?;

        let from = Revision::new(i64_to_u64(from_raw, "action_log.patch_from")?);
        let to = Revision::new(i64_to_u64(to_raw, "action_log.patch_to")?);

        if from != cursor {
            return Ok(PatchRange::WindowExceeded {
                oldest_available: oldest_patch_base(conn, path)?,
            });
        }

        let patch: RevisionPatch =
            serde_json::from_str(&patch_json).map_err(|err| StoreError::Serialization {
                context: "action_log.patch_json".to_string(),
                reason: err.to_string(),
            })?;
        if patch.from != from || patch.to != to {
            return Err(StoreError::Corruption {
                detail: format!(
                    "patch_json range ({} -> {}) disagrees with indexed columns ({from} -> {to})",
                    patch.from, patch.to
                ),
            });
        }

        patches.push(patch);
        cursor = to;
    }

    if cursor == current {
        Ok(PatchRange::Patches(patches))
    } else {
        Ok(PatchRange::WindowExceeded {
            oldest_available: oldest_patch_base(conn, path)?,
        })
    }
}

pub(super) fn update_clock(
    conn: &mut Connection,
    path: Option<&Path>,
    tick: LogicalTick,
) -> Result<(), StoreError> {
    let tick_i64 = u64_to_i64(tick.value(), "store_meta.current_tick")?;
    conn.execute(
        "UPDATE store_meta SET current_tick = MAX(current_tick, ?1) WHERE id = 1",
        params![tick_i64],
    )
    .map_err(|err| map_sqlite_err(err, path))?;
    Ok(())
}

pub(super) fn is_non_empty(conn: &Connection, path: Option<&Path>) -> Result<bool, StoreError> {
    let count: i64 = conn
        .query_row(
            "SELECT (SELECT COUNT(*) FROM store_meta) \
                  + (SELECT COUNT(*) FROM action_log) \
                  + (SELECT COUNT(*) FROM snapshots)",
            [],
            |row| row.get(0),
        )
        .map_err(|err| map_sqlite_err(err, path))?;
    Ok(count > 0)
}

pub(super) fn insert_action_log_row(
    conn: &Connection,
    path: Option<&Path>,
    entry: &ActionLogEntry,
) -> Result<(), StoreError> {
    let mut entry_without_patch = entry.clone();
    let patch = entry_without_patch.patch.take();

    let entry_json =
        serde_json::to_string(&entry_without_patch).map_err(|err| StoreError::Serialization {
            context: "action_log.entry_json".to_string(),
            reason: err.to_string(),
        })?;

    let (patch_from, patch_to, patch_json) = match patch {
        Some(p) => (
            Some(u64_to_i64(p.from.value(), "action_log.patch_from")?),
            Some(u64_to_i64(p.to.value(), "action_log.patch_to")?),
            Some(
                serde_json::to_string(&p).map_err(|err| StoreError::Serialization {
                    context: "action_log.patch_json".to_string(),
                    reason: err.to_string(),
                })?,
            ),
        ),
        None => (None, None, None),
    };

    conn.execute(
        "INSERT INTO action_log \
         (seq, revision_before, revision_after, tick, entry_json, patch_from, patch_to, patch_json) \
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            u64_to_i64(entry.seq, "action_log.seq")?,
            u64_to_i64(entry.revision_before.value(), "action_log.revision_before")?,
            u64_to_i64(entry.revision_after.value(), "action_log.revision_after")?,
            u64_to_i64(entry.tick.value(), "action_log.tick")?,
            entry_json,
            patch_from,
            patch_to,
            patch_json,
        ],
    )
    .map_err(|err| map_sqlite_err(err, path))?;
    Ok(())
}

pub(super) fn upsert_metadata(
    conn: &Connection,
    path: Option<&Path>,
    meta: &StoreMetadata,
) -> Result<(), StoreError> {
    conn.execute(
        "INSERT OR REPLACE INTO store_meta \
         (id, app_id, app_name, app_version, current_revision, current_tick, \
          next_log_seq, patch_window_floor_revision, compacted_before_revision) \
         VALUES (1, ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)",
        params![
            meta.app.id,
            meta.app.name,
            meta.app.version,
            u64_to_i64(meta.current_revision.value(), "store_meta.current_revision")?,
            u64_to_i64(meta.current_tick.value(), "store_meta.current_tick")?,
            u64_to_i64(meta.next_log_seq, "store_meta.next_log_seq")?,
            u64_to_i64(
                meta.patch_window_floor_revision.value(),
                "store_meta.patch_window_floor_revision"
            )?,
            u64_to_i64(
                meta.compacted_before_revision.value(),
                "store_meta.compacted_before_revision"
            )?,
        ],
    )
    .map_err(|err| map_sqlite_err(err, path))?;
    Ok(())
}

pub(super) fn u64_to_i64(value: u64, context: &str) -> Result<i64, StoreError> {
    i64::try_from(value).map_err(|_| StoreError::Backend {
        code: None,
        reason: format!("integer overflow converting `{context}` value {value} to SQLite INTEGER"),
    })
}

pub(super) fn i64_to_u64(value: i64, context: &str) -> Result<u64, StoreError> {
    u64::try_from(value).map_err(|_| StoreError::Corruption {
        detail: format!("negative SQLite INTEGER `{value}` read from `{context}`"),
    })
}
