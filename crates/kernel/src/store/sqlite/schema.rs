use std::path::Path;

use rusqlite::{Connection, TransactionBehavior};

use crate::store::StoreError;

use super::map_sqlite_err;

/// Highest SQLite `PRAGMA user_version` schema supported by `SqliteKernelStore`.
pub const CURRENT_SCHEMA_VERSION: u32 = 1;

const V1_SCHEMA_DDL: &str = r#"
CREATE TABLE store_meta (
    id INTEGER PRIMARY KEY CHECK (id = 1),
    app_id TEXT NOT NULL,
    app_name TEXT NOT NULL,
    app_version TEXT NOT NULL,
    current_revision INTEGER NOT NULL,
    current_tick INTEGER NOT NULL,
    next_log_seq INTEGER NOT NULL,
    patch_window_floor_revision INTEGER NOT NULL DEFAULT 0,
    compacted_before_revision INTEGER NOT NULL DEFAULT 0
);

CREATE TABLE action_log (
    seq INTEGER PRIMARY KEY,
    revision_before INTEGER NOT NULL,
    revision_after INTEGER NOT NULL,
    tick INTEGER NOT NULL,
    entry_json TEXT NOT NULL,
    patch_from INTEGER NULL,
    patch_to INTEGER NULL,
    patch_json TEXT NULL
);

CREATE INDEX idx_action_log_patch_to
    ON action_log(patch_to)
    WHERE patch_json IS NOT NULL;

CREATE TABLE snapshots (
    revision INTEGER PRIMARY KEY,
    semantic_tree_json TEXT NOT NULL,
    app_state_json TEXT NULL,
    created_at_seq INTEGER NOT NULL
);
"#;

const MIGRATIONS: &[(u32, u32, &str)] = &[(0, 1, V1_SCHEMA_DDL)];

pub(super) fn read_user_version(conn: &Connection, path: Option<&Path>) -> Result<u32, StoreError> {
    let raw: i64 = conn
        .query_row("PRAGMA user_version;", [], |row| row.get(0))
        .map_err(|err| map_sqlite_err(err, path))?;
    u32::try_from(raw).map_err(|_| StoreError::Corruption {
        detail: format!("invalid negative SQLite user_version `{raw}`"),
    })
}

pub(super) fn ensure_schema(conn: &mut Connection, path: Option<&Path>) -> Result<(), StoreError> {
    let version = read_user_version(conn, path)?;
    if version > CURRENT_SCHEMA_VERSION {
        return Err(StoreError::SchemaVersionTooNew {
            found: version,
            max_supported: CURRENT_SCHEMA_VERSION,
        });
    }

    if version == 0 {
        reject_foreign_objects(conn, path)?;
    }

    if version < CURRENT_SCHEMA_VERSION {
        run_migrations(conn, path, version, MIGRATIONS)?;
    }

    verify_v1_tables(conn, path)
}

fn reject_foreign_objects(conn: &Connection, path: Option<&Path>) -> Result<(), StoreError> {
    let foreign: Option<String> = conn
        .query_row(
            "SELECT name FROM sqlite_master \
             WHERE type IN ('table', 'view', 'index', 'trigger') \
             AND name NOT LIKE 'sqlite_%' \
             LIMIT 1",
            [],
            |row| row.get(0),
        )
        .map(Some)
        .or_else(|err| match err {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            other => Err(map_sqlite_err(other, path)),
        })?;

    if let Some(name) = foreign {
        return Err(StoreError::Corruption {
            detail: format!(
                "refusing to adopt unmanaged SQLite database containing object `{name}` with user_version = 0"
            ),
        });
    }
    Ok(())
}

pub(super) fn run_migrations(
    conn: &mut Connection,
    path: Option<&Path>,
    mut current: u32,
    steps: &[(u32, u32, &str)],
) -> Result<(), StoreError> {
    for &(from, to, ddl) in steps {
        if from != current {
            continue;
        }
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|err| StoreError::MigrationFailed {
                from,
                to,
                reason: map_sqlite_err(err, path).to_string(),
            })?;

        if let Err(err) = tx
            .execute_batch(ddl)
            .and_then(|()| tx.execute_batch(&format!("PRAGMA user_version = {to};")))
        {
            drop(tx);
            return Err(StoreError::MigrationFailed {
                from,
                to,
                reason: err.to_string(),
            });
        }

        tx.commit().map_err(|err| StoreError::MigrationFailed {
            from,
            to,
            reason: err.to_string(),
        })?;
        current = to;
    }

    Ok(())
}

fn verify_v1_tables(conn: &Connection, path: Option<&Path>) -> Result<(), StoreError> {
    let present: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master \
             WHERE type = 'table' AND name IN ('store_meta', 'action_log', 'snapshots')",
            [],
            |row| row.get(0),
        )
        .map_err(|err| map_sqlite_err(err, path))?;

    if present != 3 {
        return Err(StoreError::Corruption {
            detail: format!(
                "expected 3 core Ironside schema tables for v{CURRENT_SCHEMA_VERSION}, found {present}"
            ),
        });
    }
    Ok(())
}
