use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};

use ironside_core::agent::{
    ActionLogEntry, ActionLogOutcome, Actor, LogicalTick, Revision, RevisionPatch,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
};
use rusqlite::Connection;
use serde_json::json;

use crate::app::KernelAppMetadata;
use crate::store::{
    CompactionPolicy, EventStore, KernelStore, PatchRange, SnapshotRecord, SnapshotStore,
    StoreError, StoreMetadata,
};

use super::{
    CURRENT_SCHEMA_VERSION, SqliteKernelStore, SqliteStoreConfig, SqliteSynchronous, schema,
};

static NEXT_TEMP_ID: AtomicU64 = AtomicU64::new(1);

struct UnitTempDir(PathBuf);

impl UnitTempDir {
    fn new(prefix: &str) -> Self {
        let id = NEXT_TEMP_ID.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!(
            "ironside-sqlite-unit-{prefix}-{}-{id}",
            std::process::id()
        ));
        fs::create_dir_all(&dir).expect("create unit temp dir");
        Self(dir)
    }

    fn db_path(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for UnitTempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn sample_tree(label: &str) -> SemanticTree {
    let mut b = SemanticTreeBuilder::new();
    b.set_root(
        SemanticNodeDraft::new(SemanticKey::new("app").unwrap(), SemanticRole::Document)
            .with_label(label),
    )
    .unwrap();
    b.build().unwrap()
}

fn applied_entry(seq: u64, from: u64, to: u64) -> ActionLogEntry {
    ActionLogEntry {
        seq,
        revision_before: Revision::new(from),
        revision_after: Revision::new(to),
        tick: LogicalTick::new(seq),
        actor: Actor::human("alice"),
        action: "demo.step".into(),
        target: None,
        params: json!({ "n": seq }),
        outcome: ActionLogOutcome::Applied {
            output: json!({ "rev": to }),
        },
        trace: None,
        patch: Some(RevisionPatch {
            from: Revision::new(from),
            to: Revision::new(to),
            operations: vec![json!({
                "op": "replace",
                "path": "/nodes/1/label",
                "value": format!("v{to}")
            })],
        }),
    }
}

#[test]
fn file_store_enables_wal_foreign_keys_and_synchronous_modes() {
    let tmp = UnitTempDir::new("pragmas");
    for sync in [
        SqliteSynchronous::Normal,
        SqliteSynchronous::Full,
        SqliteSynchronous::Off,
    ] {
        let path = tmp.db_path(&format!("{:?}.db", sync));
        let store =
            SqliteKernelStore::open(&path, SqliteStoreConfig::default().with_synchronous(sync))
                .expect("open sqlite store");
        assert_eq!(store.schema_version().unwrap(), CURRENT_SCHEMA_VERSION);

        let mode: String = store
            .conn
            .query_row("PRAGMA journal_mode;", [], |r| r.get(0))
            .unwrap();
        assert_eq!(mode.to_ascii_lowercase(), "wal");

        let fk: i64 = store
            .conn
            .query_row("PRAGMA foreign_keys;", [], |r| r.get(0))
            .unwrap();
        assert_eq!(fk, 1);

        let expected_sync: i64 = match sync {
            SqliteSynchronous::Off => 0,
            SqliteSynchronous::Normal => 1,
            SqliteSynchronous::Full => 2,
        };
        let actual_sync: i64 = store
            .conn
            .query_row("PRAGMA synchronous;", [], |r| r.get(0))
            .unwrap();
        assert_eq!(actual_sync, expected_sync);
    }
}

#[test]
fn commit_entry_rolls_back_atomically_on_duplicate_seq() {
    let mut store = SqliteKernelStore::open_in_memory(SqliteStoreConfig::default()).unwrap();
    let app = KernelAppMetadata::new("demo.atomic", "Atomic", "0.1.0");
    let init_meta = StoreMetadata {
        app: app.clone(),
        current_revision: Revision::initial(),
        current_tick: LogicalTick::new(0),
        next_log_seq: 1,
        patch_window_floor_revision: Revision::initial(),
        compacted_before_revision: Revision::initial(),
    };
    store
        .initialize(
            &init_meta,
            SnapshotRecord {
                revision: Revision::initial(),
                semantic_tree: sample_tree("v0"),
                app_state: None,
                created_at_seq: 0,
            },
        )
        .unwrap();

    let meta1 = StoreMetadata {
        app: app.clone(),
        current_revision: Revision::new(1),
        current_tick: LogicalTick::new(1),
        next_log_seq: 2,
        patch_window_floor_revision: Revision::initial(),
        compacted_before_revision: Revision::initial(),
    };
    store
        .commit_entry(
            applied_entry(1, 0, 1),
            &meta1,
            Some(SnapshotRecord {
                revision: Revision::new(1),
                semantic_tree: sample_tree("v1"),
                app_state: None,
                created_at_seq: 1,
            }),
        )
        .unwrap();

    let meta2 = StoreMetadata {
        app,
        current_revision: Revision::new(2),
        current_tick: LogicalTick::new(2),
        next_log_seq: 3,
        patch_window_floor_revision: Revision::initial(),
        compacted_before_revision: Revision::initial(),
    };
    let err = store
        .commit_entry(
            applied_entry(1, 1, 2),
            &meta2,
            Some(SnapshotRecord {
                revision: Revision::new(2),
                semantic_tree: sample_tree("v2"),
                app_state: None,
                created_at_seq: 2,
            }),
        )
        .unwrap_err();
    assert!(matches!(err, StoreError::Backend { .. }));
    assert_eq!(
        store.load_metadata().unwrap().unwrap().current_revision,
        Revision::new(1)
    );
    assert_eq!(
        store.latest_snapshot().unwrap().unwrap().0,
        Revision::new(1)
    );
}

#[test]
fn schema_checks_reject_foreign_tables_newer_versions_and_roll_back_failed_migrations() {
    let tmp = UnitTempDir::new("schema");

    let foreign_path = tmp.db_path("foreign.db");
    {
        let conn = Connection::open(&foreign_path).unwrap();
        conn.execute_batch("CREATE TABLE unrelated (id INTEGER PRIMARY KEY);")
            .unwrap();
    }
    let err = SqliteKernelStore::open(&foreign_path, SqliteStoreConfig::default()).unwrap_err();
    assert!(matches!(err, StoreError::Corruption { .. }));

    let newer_path = tmp.db_path("newer.db");
    {
        let _store = SqliteKernelStore::open(&newer_path, SqliteStoreConfig::default()).unwrap();
    }
    {
        let conn = Connection::open(&newer_path).unwrap();
        conn.execute_batch("PRAGMA user_version = 99;").unwrap();
    }
    let err = SqliteKernelStore::open(&newer_path, SqliteStoreConfig::default()).unwrap_err();
    assert_eq!(
        err,
        StoreError::SchemaVersionTooNew {
            found: 99,
            max_supported: CURRENT_SCHEMA_VERSION,
        }
    );

    let mut conn = Connection::open_in_memory().unwrap();
    conn.execute_batch("PRAGMA user_version = 1;").unwrap();
    let failing_steps = [(
        1,
        2,
        "CREATE TABLE temp_mig (id INTEGER); INVALID SQL SYNTAX HERE;",
    )];
    let err = schema::run_migrations(&mut conn, None, 1, &failing_steps).unwrap_err();
    assert!(matches!(
        err,
        StoreError::MigrationFailed { from: 1, to: 2, .. }
    ));
    assert_eq!(schema::read_user_version(&conn, None).unwrap(), 1);
    let table_exists: i64 = conn
        .query_row(
            "SELECT COUNT(*) FROM sqlite_master WHERE type = 'table' AND name = 'temp_mig'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert_eq!(table_exists, 0);
}

#[test]
fn patches_since_distinguishes_all_four_states_and_handles_pruned_window() {
    let mut store = SqliteKernelStore::open_in_memory(SqliteStoreConfig::default()).unwrap();
    let app = KernelAppMetadata::new("demo.patches", "Patches", "0.1.0");
    store
        .initialize(
            &StoreMetadata {
                app: app.clone(),
                current_revision: Revision::initial(),
                current_tick: LogicalTick::new(0),
                next_log_seq: 1,
                patch_window_floor_revision: Revision::initial(),
                compacted_before_revision: Revision::initial(),
            },
            SnapshotRecord {
                revision: Revision::initial(),
                semantic_tree: sample_tree("v0"),
                app_state: None,
                created_at_seq: 0,
            },
        )
        .unwrap();

    for rev in 1..=5 {
        let meta = StoreMetadata {
            app: app.clone(),
            current_revision: Revision::new(rev),
            current_tick: LogicalTick::new(rev),
            next_log_seq: rev + 1,
            patch_window_floor_revision: Revision::initial(),
            compacted_before_revision: Revision::initial(),
        };
        store
            .commit_entry(applied_entry(rev, rev - 1, rev), &meta, None)
            .unwrap();
    }

    assert_eq!(
        store
            .patches_since(Revision::new(5), Revision::new(5))
            .unwrap(),
        PatchRange::UpToDate
    );
    assert_eq!(
        store
            .patches_since(Revision::new(6), Revision::new(5))
            .unwrap(),
        PatchRange::InvalidRange {
            since: Revision::new(6),
            current: Revision::new(5),
        }
    );
    let PatchRange::Patches(p) = store
        .patches_since(Revision::new(2), Revision::new(5))
        .unwrap()
    else {
        panic!("expected Patches");
    };
    assert_eq!(p.len(), 3);
    assert_eq!(p[0].from, Revision::new(2));
    assert_eq!(p[2].to, Revision::new(5));

    let report = store
        .compact(CompactionPolicy::PrunePatchesBefore {
            keep_from_revision: Revision::new(3),
        })
        .unwrap();
    assert_eq!(report.pruned_patches, 3);
    assert_eq!(
        store
            .patches_since(Revision::new(1), Revision::new(5))
            .unwrap(),
        PatchRange::WindowExceeded {
            oldest_available: Some(Revision::new(3)),
        }
    );
    let PatchRange::Patches(rem) = store
        .patches_since(Revision::new(3), Revision::new(5))
        .unwrap()
    else {
        panic!("expected remaining Patches");
    };
    assert_eq!(rem.len(), 2);
}

#[test]
fn corrupted_headers_and_json_columns_produce_exact_store_errors() {
    let tmp = UnitTempDir::new("corrupt");

    let garbage_path = tmp.db_path("garbage.db");
    fs::write(&garbage_path, b"not a sqlite database at all!").unwrap();
    assert!(matches!(
        SqliteKernelStore::open(&garbage_path, SqliteStoreConfig::default()).unwrap_err(),
        StoreError::Corruption { .. }
    ));

    let short_header_path = tmp.db_path("short.db");
    fs::write(&short_header_path, b"SQLite format 3\0short").unwrap();
    assert!(matches!(
        SqliteKernelStore::open(&short_header_path, SqliteStoreConfig::default()).unwrap_err(),
        StoreError::Corruption { .. }
    ));

    let store = SqliteKernelStore::open_in_memory(SqliteStoreConfig::default()).unwrap();
    store
        .conn
        .execute(
            "INSERT INTO action_log \
             (seq, revision_before, revision_after, tick, entry_json, patch_from, patch_to, patch_json) \
             VALUES (1, 0, 1, 1, '{bad-json', 0, 1, '{bad-patch')",
            [],
        )
        .unwrap();
    assert!(matches!(
        store.entries().unwrap_err(),
        StoreError::Serialization { .. }
    ));
    assert!(matches!(
        store
            .patches_since(Revision::initial(), Revision::new(1))
            .unwrap_err(),
        StoreError::Serialization { .. }
    ));

    store
        .conn
        .execute(
            "INSERT INTO snapshots (revision, semantic_tree_json, app_state_json, created_at_seq) \
             VALUES (1, '{bad-tree', NULL, 1)",
            [],
        )
        .unwrap();
    assert!(matches!(
        store.latest_snapshot().unwrap_err(),
        StoreError::Serialization { .. }
    ));
}
