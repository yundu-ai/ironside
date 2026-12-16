#![cfg(feature = "sqlite-store")]

mod persistent_sqlite_fixture;

use std::fs::{self, OpenOptions};

use ironside_core::agent::{
    ActionError, ActionRequest, Actor, ApprovalDecision, CatchUpResponse, Revision, TraceContext,
};
use ironside_core::semantic::SemanticKey;
use ironside_kernel::{
    AgentKernel, CURRENT_SCHEMA_VERSION, CompactionPolicy, EventStore, KernelApp, KernelMountError,
    PatchRange, SqliteKernelStore, SqliteStoreConfig, StoreError, apply_rfc6902_patch,
    import_action_log_ndjson_into_store, replay_action_log_ndjson,
};
use persistent_sqlite_fixture::{
    LedgerApp, TempDir, add_item, ledger_config, open_expect_err, open_ledger,
    request_pending_remove, seed_valid_db,
};
use rusqlite::Connection;
use serde_json::json;

#[test]
fn restart_preserves_byte_exact_state_clears_leases_and_continues_monotonically() {
    let tmp = TempDir::new("restart");
    let db = tmp.path("ledger.db");
    let trace = TraceContext {
        traceparent: Some("00-4bf92f3577b34da6a3ce929d0e0e4736-00f067aa0ba902b7-01".into()),
        tracestate: Some("ironside=ok".into()),
    };

    let (rev0, tree0, pending0, clock0, log0, ndjson0, kept_id) = {
        let mut k = open_ledger(&db);
        k.dispatch(
            ActionRequest::new(Actor::human("alice"), "ledger.add", json!({ "title": "A" }))
                .with_trace(trace),
        )
        .unwrap();
        add_item(&mut k, "B");
        assert!(matches!(
            k.dispatch(ActionRequest::new(
                Actor::plugin("untrusted"),
                "ledger.add",
                json!({ "title": "Denied" }),
            )),
            Err(ActionError::PermissionDenied { .. })
        ));
        assert!(matches!(
            k.dispatch(
                ActionRequest::new(
                    Actor::human("alice"),
                    "ledger.add",
                    json!({ "title": "Old" })
                )
                .with_expected_revision(Revision::initial()),
            ),
            Err(ActionError::RevisionConflict { .. })
        ));

        let p1 = request_pending_remove(&mut k, 1);
        k.decide_approval(
            p1,
            Actor::human("alice"),
            ApprovalDecision::Approve {
                reason: Some("ok".into()),
            },
        )
        .unwrap();
        let p2 = request_pending_remove(&mut k, 2);
        k.decide_approval(
            p2,
            Actor::human("alice"),
            ApprovalDecision::Reject {
                reason: "keep A".into(),
            },
        )
        .unwrap();
        let p3 = request_pending_remove(&mut k, 2);

        k.advance_clock(7);
        k.acquire_edit_lease(
            SemanticKey::new("ledger/list").unwrap(),
            Actor::human("alice"),
            50,
        )
        .unwrap();
        assert_eq!(k.active_leases().len(), 1);

        let pending: Vec<_> = k.pending_approvals().into_iter().cloned().collect();
        (
            k.revision(),
            k.semantic_tree().clone(),
            pending,
            k.clock(),
            k.action_log().unwrap(),
            k.export_action_log_ndjson().unwrap(),
            p3,
        )
    };

    let mut reopened = open_ledger(&db);
    assert_eq!(reopened.revision(), rev0);
    assert_eq!(reopened.semantic_tree(), &tree0);
    let reopened_pending: Vec<_> = reopened.pending_approvals().into_iter().cloned().collect();
    assert_eq!(reopened_pending, pending0);
    assert_eq!(reopened.clock(), clock0);
    assert_eq!(reopened.action_log().unwrap(), log0);
    assert_eq!(reopened.export_action_log_ndjson().unwrap(), ndjson0);
    assert!(reopened.active_leases().is_empty());

    let prev_seq = log0.last().unwrap().seq;
    reopened
        .decide_approval(
            kept_id,
            Actor::human("alice"),
            ApprovalDecision::Approve { reason: None },
        )
        .unwrap();
    add_item(&mut reopened, "AfterRestart");

    assert_eq!(reopened.revision(), rev0.next().next());
    let log1 = reopened.action_log().unwrap();
    assert_eq!(log1.len(), log0.len() + 2);
    assert_eq!(log1[log0.len()].seq, prev_seq + 1);
    assert_eq!(log1[log0.len() + 1].seq, prev_seq + 2);
}

#[test]
fn batch_writes_support_multi_point_patches_since_catch_up_and_rfc6902_reconstruction() {
    let tmp = TempDir::new("batch");
    let db = tmp.path("batch.db");

    let mut checkpoints = Vec::new();
    {
        let mut k = open_ledger(&db);
        checkpoints.push((Revision::initial(), k.semantic_tree().clone()));
        for idx in 1..=60u64 {
            add_item(&mut k, &format!("Row-{idx}"));
            if matches!(idx, 17 | 42) {
                checkpoints.push((Revision::new(idx), k.semantic_tree().clone()));
            }
        }
    }

    let k = open_ledger(&db);
    let current = k.revision();
    assert_eq!(current, Revision::new(60));

    for (start_rev, start_tree) in checkpoints {
        let PatchRange::Patches(direct) = k.store().patches_since(start_rev, current).unwrap()
        else {
            panic!("expected Patches from {start_rev}");
        };
        let CatchUpResponse::Patches { from, to, patches } = k.catch_up_since(start_rev).unwrap()
        else {
            panic!("expected CatchUpResponse::Patches from {start_rev}");
        };
        assert_eq!((from, to, direct), (start_rev, current, patches.clone()));
        let rebuilt = patches
            .iter()
            .try_fold(start_tree, |t, p| apply_rfc6902_patch(&t, p))
            .unwrap();
        assert_eq!(&rebuilt, k.semantic_tree());
    }

    assert_eq!(
        k.store().patches_since(current, current).unwrap(),
        PatchRange::UpToDate
    );
    assert_eq!(
        k.catch_up_since(current).unwrap(),
        CatchUpResponse::UpToDate { revision: current }
    );
    let future = Revision::new(99);
    assert_eq!(
        k.store().patches_since(future, current).unwrap(),
        PatchRange::InvalidRange {
            since: future,
            current
        }
    );
    assert!(matches!(
        k.catch_up_since(future).unwrap(),
        CatchUpResponse::ResyncRequired {
            current_revision,
            ..
        } if current_revision == current
    ));
}

#[test]
fn compaction_handles_patch_pruning_resync_and_snapshotable_physical_purge() {
    let tmp = TempDir::new("compact");

    let prune_db = tmp.path("prune.db");
    let (rev_a, tree_a) = {
        let mut k = open_ledger(&prune_db);
        for idx in 1..=12u64 {
            add_item(&mut k, &format!("P-{idx}"));
        }
        let rep = k
            .compact_log(CompactionPolicy::PrunePatchesBefore {
                keep_from_revision: Revision::new(6),
            })
            .unwrap();
        assert_eq!(rep.pruned_patches, 6);
        assert_eq!(rep.patch_window_floor_revision, Revision::new(6));
        assert_eq!(
            k.store()
                .patches_since(Revision::new(2), Revision::new(12))
                .unwrap(),
            PatchRange::WindowExceeded {
                oldest_available: Some(Revision::new(6))
            }
        );
        assert!(matches!(
            k.catch_up_since(Revision::new(2)).unwrap(),
            CatchUpResponse::ResyncRequired { .. }
        ));
        assert!(matches!(
            k.catch_up_since(Revision::new(6)).unwrap(),
            CatchUpResponse::Patches { patches, .. } if patches.len() == 6
        ));
        assert!(matches!(
            k.compact_log(CompactionPolicy::PurgeEntriesBefore {
                keep_from_revision: Revision::new(6),
                allow_without_app_snapshot: false,
            }),
            Err(StoreError::CompactionRejected { .. })
        ));
        (k.revision(), k.semantic_tree().clone())
    };
    let reopened = open_ledger(&prune_db);
    assert_eq!(
        (reopened.revision(), reopened.semantic_tree()),
        (rev_a, &tree_a)
    );

    let purge_db = tmp.path("purge.db");
    let (rev_b, tree_b) = {
        let store = SqliteKernelStore::open(&purge_db, SqliteStoreConfig::default()).unwrap();
        let mut k =
            AgentKernel::mount_snapshotable_with_store(LedgerApp::new(), ledger_config(), store)
                .unwrap();
        for idx in 1..=8u64 {
            add_item(&mut k, &format!("S-{idx}"));
        }
        let pending_id = request_pending_remove(&mut k, 1);
        add_item(&mut k, "S-9");
        assert!(matches!(
            k.compact_log(CompactionPolicy::PurgeEntriesBefore {
                keep_from_revision: Revision::new(9),
                allow_without_app_snapshot: false,
            }),
            Err(StoreError::CompactionRejected { .. })
        ));
        k.decide_approval(
            pending_id,
            Actor::human("alice"),
            ApprovalDecision::Reject {
                reason: "keep".into(),
            },
        )
        .unwrap();
        let rep = k
            .compact_log(CompactionPolicy::PurgeEntriesBefore {
                keep_from_revision: Revision::new(9),
                allow_without_app_snapshot: false,
            })
            .unwrap();
        assert!(rep.purged_entries >= 9);
        assert_eq!(rep.compacted_before_revision, Revision::new(9));
        for idx in 10..=12u64 {
            add_item(&mut k, &format!("Tail-{idx}"));
        }
        (k.revision(), k.semantic_tree().clone())
    };

    assert!(matches!(
        open_expect_err(&purge_db, "ledger.persist"),
        KernelMountError::Store(StoreError::RecoveryMismatch { .. })
    ));

    let recovered = AgentKernel::open_with_snapshotable_store(
        LedgerApp::new(),
        ledger_config(),
        SqliteKernelStore::open(&purge_db, SqliteStoreConfig::default()).unwrap(),
    )
    .unwrap();
    assert_eq!(
        (recovered.revision(), recovered.semantic_tree()),
        (rev_b, &tree_b)
    );
}

#[test]
fn sqlite_and_ndjson_roundtrip_is_lossless_and_deterministic() {
    let tmp = TempDir::new("ndjson");
    let db_a = tmp.path("a.db");
    let db_b = tmp.path("b.db");

    let mut ka = open_ledger(&db_a);
    ka.dispatch(
        ActionRequest::new(
            Actor::human("alice"),
            "ledger.add",
            json!({ "title": "One" }),
        )
        .with_trace(TraceContext {
            traceparent: Some("00-0af7651916cd43dd8448eb211c80319c-b7ad6b7169203331-01".into()),
            tracestate: None,
        }),
    )
    .unwrap();
    let _ = ka.dispatch(ActionRequest::new(
        Actor::plugin("bad"),
        "ledger.add",
        json!({ "title": "Nope" }),
    ));
    let pid = request_pending_remove(&mut ka, 1);
    ka.decide_approval(
        pid,
        Actor::human("alice"),
        ApprovalDecision::Approve { reason: None },
    )
    .unwrap();

    let ndjson_a = ka.export_action_log_ndjson().unwrap();
    let entries_a = ka.action_log().unwrap();

    let mut store_b = SqliteKernelStore::open(&db_b, SqliteStoreConfig::default()).unwrap();
    let count =
        import_action_log_ndjson_into_store(&mut store_b, ka.metadata(), &ndjson_a).unwrap();
    assert_eq!(count, entries_a.len());
    assert_eq!(store_b.entries().unwrap(), entries_a);

    let kb = AgentKernel::open_with_store(LedgerApp::new(), ledger_config(), store_b).unwrap();
    assert_eq!(
        (kb.revision(), kb.semantic_tree()),
        (ka.revision(), ka.semantic_tree())
    );
    assert_eq!(kb.export_action_log_ndjson().unwrap(), ndjson_a);

    let replayed = replay_action_log_ndjson(LedgerApp::new(), ledger_config(), &ndjson_a).unwrap();
    assert_eq!(
        (replayed.revision(), replayed.semantic_tree()),
        (ka.revision(), ka.semantic_tree())
    );
}

#[test]
fn fault_injection_returns_exact_store_errors_without_panicking() {
    let tmp = TempDir::new("faults");

    let trunc_head = seed_valid_db(&tmp, "trunc_head.db");
    OpenOptions::new()
        .write(true)
        .open(&trunc_head)
        .unwrap()
        .set_len(10)
        .unwrap();
    assert!(matches!(
        SqliteKernelStore::open(&trunc_head, SqliteStoreConfig::default()).unwrap_err(),
        StoreError::Corruption { .. }
    ));
    let trunc_tail = seed_valid_db(&tmp, "trunc_tail.db");
    let orig_len = fs::metadata(&trunc_tail).unwrap().len();
    OpenOptions::new()
        .write(true)
        .open(&trunc_tail)
        .unwrap()
        .set_len((orig_len / 2).max(200))
        .unwrap();
    assert!(matches!(
        SqliteKernelStore::open(&trunc_tail, SqliteStoreConfig::default()).unwrap_err(),
        StoreError::Corruption { .. }
    ));

    let random_db = tmp.path("random.db");
    fs::write(
        &random_db,
        b"\xDE\xAD\xBE\xEF\x01\x02\x03\x04\x05\x06\x07\x08\x09\x0A\x0B\x0C\x0D",
    )
    .unwrap();
    assert!(matches!(
        SqliteKernelStore::open(&random_db, SqliteStoreConfig::default()).unwrap_err(),
        StoreError::Corruption { .. }
    ));

    let future_db = seed_valid_db(&tmp, "future.db");
    Connection::open(&future_db)
        .unwrap()
        .execute_batch("PRAGMA user_version = 99;")
        .unwrap();
    assert_eq!(
        SqliteKernelStore::open(&future_db, SqliteStoreConfig::default()).unwrap_err(),
        StoreError::SchemaVersionTooNew {
            found: 99,
            max_supported: CURRENT_SCHEMA_VERSION,
        }
    );

    let foreign_db = tmp.path("foreign.db");
    Connection::open(&foreign_db)
        .unwrap()
        .execute_batch("CREATE TABLE legacy_users (id INTEGER PRIMARY KEY);")
        .unwrap();
    assert!(matches!(
        SqliteKernelStore::open(&foreign_db, SqliteStoreConfig::default()).unwrap_err(),
        StoreError::Corruption { .. }
    ));

    let bad_entry = seed_valid_db(&tmp, "bad_entry.db");
    Connection::open(&bad_entry)
        .unwrap()
        .execute(
            "UPDATE action_log SET entry_json = '{corrupt' WHERE seq = 1",
            [],
        )
        .unwrap();
    assert!(matches!(
        open_expect_err(&bad_entry, "ledger.persist"),
        KernelMountError::Store(StoreError::Serialization { .. })
    ));

    let bad_patch = seed_valid_db(&tmp, "bad_patch.db");
    Connection::open(&bad_patch)
        .unwrap()
        .execute(
            "UPDATE action_log SET patch_json = '{corrupt' WHERE seq = 1",
            [],
        )
        .unwrap();
    let patch_store = SqliteKernelStore::open(&bad_patch, SqliteStoreConfig::default()).unwrap();
    assert!(matches!(
        patch_store
            .patches_since(Revision::initial(), Revision::new(4))
            .unwrap_err(),
        StoreError::Serialization { .. }
    ));

    let bad_tree = seed_valid_db(&tmp, "bad_tree.db");
    Connection::open(&bad_tree)
        .unwrap()
        .execute("UPDATE snapshots SET semantic_tree_json = '{corrupt'", [])
        .unwrap();
    assert!(matches!(
        open_expect_err(&bad_tree, "ledger.persist"),
        KernelMountError::Store(StoreError::Serialization { .. })
    ));

    let tampered_db = seed_valid_db(&tmp, "tampered.db");
    let bogus = serde_json::to_string(&LedgerApp::new().project_semantic_tree().unwrap()).unwrap();
    Connection::open(&tampered_db)
        .unwrap()
        .execute("UPDATE snapshots SET semantic_tree_json = ?1", [bogus])
        .unwrap();
    assert!(matches!(
        open_expect_err(&tampered_db, "ledger.persist"),
        KernelMountError::Store(StoreError::RecoveryMismatch { .. })
    ));

    let cross_db = seed_valid_db(&tmp, "cross.db");
    assert!(matches!(
        open_expect_err(&cross_db, "other.application"),
        KernelMountError::Store(StoreError::RecoveryMismatch { .. })
    ));
}
