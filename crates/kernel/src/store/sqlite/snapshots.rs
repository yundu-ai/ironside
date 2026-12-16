use std::path::Path;

use ironside_core::agent::Revision;
use ironside_core::semantic::SemanticTree;
use rusqlite::{Connection, OptionalExtension, params};
use serde_json::Value;

use crate::store::{SnapshotRecord, StoreError};

use super::map_sqlite_err;
use super::queries::{i64_to_u64, immediate_tx, load_metadata, u64_to_i64};

pub(super) fn save_snapshot(
    conn: &mut Connection,
    path: Option<&Path>,
    revision: Revision,
    tree: &SemanticTree,
) -> Result<(), StoreError> {
    let tx = immediate_tx(conn, path)?;
    let created_at_seq = load_metadata(&tx, path)?.map_or(0, |m| m.next_log_seq.saturating_sub(1));
    let record = SnapshotRecord {
        revision,
        semantic_tree: tree.clone(),
        app_state: None,
        created_at_seq,
    };
    insert_snapshot_and_prune(&tx, path, &record)?;
    tx.commit().map_err(|err| map_sqlite_err(err, path))
}

pub(super) fn latest_snapshot(
    conn: &Connection,
    path: Option<&Path>,
) -> Result<Option<(Revision, SemanticTree)>, StoreError> {
    let row = conn
        .query_row(
            "SELECT revision, semantic_tree_json FROM snapshots ORDER BY revision DESC LIMIT 1",
            [],
            |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)),
        )
        .optional()
        .map_err(|err| map_sqlite_err(err, path))?;

    match row {
        None => Ok(None),
        Some((rev_raw, tree_json)) => {
            let rev = Revision::new(i64_to_u64(rev_raw, "snapshots.revision")?);
            let tree: SemanticTree =
                serde_json::from_str(&tree_json).map_err(|err| StoreError::Serialization {
                    context: "snapshots.semantic_tree_json".to_string(),
                    reason: err.to_string(),
                })?;
            Ok(Some((rev, tree)))
        }
    }
}

pub(super) fn latest_snapshot_record(
    conn: &Connection,
    path: Option<&Path>,
) -> Result<Option<SnapshotRecord>, StoreError> {
    query_snapshot_record(
        conn,
        path,
        "SELECT revision, semantic_tree_json, app_state_json, created_at_seq \
         FROM snapshots ORDER BY revision DESC LIMIT 1",
    )
}

pub(super) fn latest_app_state_snapshot(
    conn: &Connection,
    path: Option<&Path>,
) -> Result<Option<SnapshotRecord>, StoreError> {
    query_snapshot_record(
        conn,
        path,
        "SELECT revision, semantic_tree_json, app_state_json, created_at_seq \
         FROM snapshots WHERE app_state_json IS NOT NULL ORDER BY revision DESC LIMIT 1",
    )
}

pub(super) fn insert_snapshot_and_prune(
    conn: &Connection,
    path: Option<&Path>,
    snap: &SnapshotRecord,
) -> Result<(), StoreError> {
    let rev_i64 = u64_to_i64(snap.revision.value(), "snapshots.revision")?;
    let seq_i64 = u64_to_i64(snap.created_at_seq, "snapshots.created_at_seq")?;
    let tree_json =
        serde_json::to_string(&snap.semantic_tree).map_err(|err| StoreError::Serialization {
            context: "snapshots.semantic_tree_json".to_string(),
            reason: err.to_string(),
        })?;
    let app_state_json = match &snap.app_state {
        Some(v) => Some(
            serde_json::to_string(v).map_err(|err| StoreError::Serialization {
                context: "snapshots.app_state_json".to_string(),
                reason: err.to_string(),
            })?,
        ),
        None => None,
    };

    conn.execute(
        "INSERT OR REPLACE INTO snapshots \
         (revision, semantic_tree_json, app_state_json, created_at_seq) \
         VALUES (?1, ?2, ?3, ?4)",
        params![rev_i64, tree_json, app_state_json, seq_i64],
    )
    .map_err(|err| map_sqlite_err(err, path))?;

    // Keep snapshot storage O(1): retain latest snapshot plus latest app_state checkpoint if distinct.
    if snap.app_state.is_some() {
        conn.execute(
            "DELETE FROM snapshots WHERE revision < ?1",
            params![rev_i64],
        )
        .map_err(|err| map_sqlite_err(err, path))?;
    } else {
        conn.execute(
            "DELETE FROM snapshots WHERE revision < ?1 AND app_state_json IS NULL",
            params![rev_i64],
        )
        .map_err(|err| map_sqlite_err(err, path))?;
    }
    Ok(())
}

fn query_snapshot_record(
    conn: &Connection,
    path: Option<&Path>,
    sql: &str,
) -> Result<Option<SnapshotRecord>, StoreError> {
    let row = conn
        .query_row(sql, [], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?,
                r.get::<_, i64>(3)?,
            ))
        })
        .optional()
        .map_err(|err| map_sqlite_err(err, path))?;

    match row {
        None => Ok(None),
        Some((rev_raw, tree_json, app_state_json, seq_raw)) => {
            let revision = Revision::new(i64_to_u64(rev_raw, "snapshots.revision")?);
            let semantic_tree: SemanticTree =
                serde_json::from_str(&tree_json).map_err(|err| StoreError::Serialization {
                    context: "snapshots.semantic_tree_json".to_string(),
                    reason: err.to_string(),
                })?;
            let app_state = match app_state_json {
                Some(raw) => Some(serde_json::from_str::<Value>(&raw).map_err(|err| {
                    StoreError::Serialization {
                        context: "snapshots.app_state_json".to_string(),
                        reason: err.to_string(),
                    }
                })?),
                None => None,
            };
            let created_at_seq = i64_to_u64(seq_raw, "snapshots.created_at_seq")?;
            Ok(Some(SnapshotRecord {
                revision,
                semantic_tree,
                app_state,
                created_at_seq,
            }))
        }
    }
}
