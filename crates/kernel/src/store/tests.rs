use ironside_core::agent::{
    ActionLogEntry, ActionLogOutcome, Actor, ApprovalId, ApprovalStatus, LogicalTick, Revision,
    RevisionPatch,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
};
use serde_json::json;

use crate::app::KernelAppMetadata;

use super::{
    CompactionPolicy, EventStore, InMemoryEventStore, InMemoryKernelStore, InMemorySnapshotStore,
    KernelStore, PairedStore, PatchRange, SnapshotRecord, StoreError, StoreMetadata,
    export_action_log_ndjson, import_action_log_ndjson_into_store,
};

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
            operations: vec![
                json!({ "op": "replace", "path": "/nodes/1/label", "value": format!("v{to}") }),
            ],
        }),
    }
}

fn pending_entry(seq: u64, rev: u64, approval_id: u64) -> ActionLogEntry {
    ActionLogEntry {
        seq,
        revision_before: Revision::new(rev),
        revision_after: Revision::new(rev),
        tick: LogicalTick::new(seq),
        actor: Actor::agent("bot"),
        action: "demo.danger".into(),
        target: None,
        params: json!({}),
        outcome: ActionLogOutcome::PendingApproval {
            approval_id: ApprovalId::new(approval_id),
        },
        trace: None,
        patch: None,
    }
}

fn decided_entry(seq: u64, rev: u64, approval_id: u64) -> ActionLogEntry {
    ActionLogEntry {
        seq,
        revision_before: Revision::new(rev),
        revision_after: Revision::new(rev),
        tick: LogicalTick::new(seq),
        actor: Actor::agent("bot"),
        action: "demo.danger".into(),
        target: None,
        params: json!({}),
        outcome: ActionLogOutcome::ApprovalDecided {
            approval_id: ApprovalId::new(approval_id),
            status: ApprovalStatus::Rejected,
            decided_by: Actor::human("alice"),
            reason: Some("no".into()),
            output: None,
        },
        trace: None,
        patch: None,
    }
}

#[test]
fn in_memory_event_store_distinguishes_all_four_patch_range_states() {
    let mut store = InMemoryEventStore::with_capacity(2);
    store.append(applied_entry(1, 0, 1)).unwrap();
    store.append(applied_entry(2, 1, 2)).unwrap();
    store.append(applied_entry(3, 2, 3)).unwrap();
    assert!(store.is_truncated());

    assert_eq!(
        store
            .patches_since(Revision::new(3), Revision::new(3))
            .unwrap(),
        PatchRange::UpToDate
    );
    assert_eq!(
        store
            .patches_since(Revision::new(4), Revision::new(3))
            .unwrap(),
        PatchRange::InvalidRange {
            since: Revision::new(4),
            current: Revision::new(3),
        }
    );
    assert_eq!(
        store
            .patches_since(Revision::new(0), Revision::new(3))
            .unwrap(),
        PatchRange::WindowExceeded {
            oldest_available: Some(Revision::new(1)),
        }
    );
    let PatchRange::Patches(patches) = store
        .patches_since(Revision::new(1), Revision::new(3))
        .unwrap()
    else {
        panic!("expected Patches");
    };
    assert_eq!(patches.len(), 2);
    assert_eq!(patches[0].from, Revision::new(1));
    assert_eq!(patches[1].to, Revision::new(3));
}

#[test]
fn in_memory_kernel_store_compaction_and_guards() {
    let app_meta = KernelAppMetadata::new("demo.app", "Demo", "0.1.0");
    let mut store = InMemoryKernelStore::with_capacity(32);
    let initial_meta = StoreMetadata {
        app: app_meta.clone(),
        current_revision: Revision::initial(),
        current_tick: LogicalTick::new(0),
        next_log_seq: 1,
        patch_window_floor_revision: Revision::initial(),
        compacted_before_revision: Revision::initial(),
    };
    store
        .initialize(
            &initial_meta,
            SnapshotRecord {
                revision: Revision::initial(),
                semantic_tree: sample_tree("v0"),
                app_state: None,
                created_at_seq: 0,
            },
        )
        .unwrap();

    for rev in 1..=4 {
        let meta = StoreMetadata {
            app: app_meta.clone(),
            current_revision: Revision::new(rev),
            current_tick: LogicalTick::new(rev),
            next_log_seq: rev + 1,
            patch_window_floor_revision: Revision::initial(),
            compacted_before_revision: Revision::initial(),
        };
        store
            .commit_entry(
                applied_entry(rev, rev - 1, rev),
                &meta,
                Some(SnapshotRecord {
                    revision: Revision::new(rev),
                    semantic_tree: sample_tree(&format!("v{rev}")),
                    app_state: None,
                    created_at_seq: rev,
                }),
            )
            .unwrap();
    }

    let report = store
        .compact(CompactionPolicy::PrunePatchesBefore {
            keep_from_revision: Revision::new(2),
        })
        .unwrap();
    assert_eq!(report.pruned_patches, 2);
    assert_eq!(report.patch_window_floor_revision, Revision::new(2));
    assert!(matches!(
        store
            .patches_since(Revision::new(1), Revision::new(4))
            .unwrap(),
        PatchRange::WindowExceeded { .. }
    ));
    assert!(matches!(
        store.patches_since(Revision::new(2), Revision::new(4)).unwrap(),
        PatchRange::Patches(p) if p.len() == 2
    ));

    let err = store
        .compact(CompactionPolicy::PurgeEntriesBefore {
            keep_from_revision: Revision::new(2),
            allow_without_app_snapshot: false,
        })
        .unwrap_err();
    assert!(matches!(err, StoreError::CompactionRejected { .. }));

    let mut meta = store.load_metadata().unwrap().unwrap();
    meta.next_log_seq = 6;
    store
        .commit_entry(pending_entry(5, 4, 1), &meta, None)
        .unwrap();
    meta.current_revision = Revision::new(5);
    meta.next_log_seq = 7;
    store
        .commit_entry(
            applied_entry(6, 4, 5),
            &meta,
            Some(SnapshotRecord {
                revision: Revision::new(5),
                semantic_tree: sample_tree("v5"),
                app_state: Some(json!({ "rev": 5 })),
                created_at_seq: 6,
            }),
        )
        .unwrap();

    let err = store
        .compact(CompactionPolicy::PurgeEntriesBefore {
            keep_from_revision: Revision::new(5),
            allow_without_app_snapshot: false,
        })
        .unwrap_err();
    assert!(matches!(err, StoreError::CompactionRejected { .. }));

    meta.next_log_seq = 8;
    store
        .commit_entry(decided_entry(7, 5, 1), &meta, None)
        .unwrap();
    let purge_report = store
        .compact(CompactionPolicy::PurgeEntriesBefore {
            keep_from_revision: Revision::new(5),
            allow_without_app_snapshot: false,
        })
        .unwrap();
    assert_eq!(purge_report.purged_entries, 6);
    assert_eq!(purge_report.compacted_before_revision, Revision::new(5));
}

#[test]
fn ndjson_import_validates_sequence_and_roundtrips() {
    let app_meta = KernelAppMetadata::new("demo.app", "Demo", "0.1.0");
    let entries = vec![applied_entry(1, 0, 1), applied_entry(2, 1, 2)];
    let ndjson = export_action_log_ndjson(&entries).unwrap();

    let mut dst = InMemoryKernelStore::with_capacity(16);
    let imported = import_action_log_ndjson_into_store(&mut dst, &app_meta, &ndjson).unwrap();
    assert_eq!(imported, 2);
    assert_eq!(dst.entries().unwrap(), entries);
    assert_eq!(
        dst.load_metadata().unwrap().unwrap().current_revision,
        Revision::new(2)
    );

    let dup = import_action_log_ndjson_into_store(&mut dst, &app_meta, &ndjson).unwrap_err();
    assert!(matches!(dup, StoreError::Corruption { .. }));

    let bad_seq =
        export_action_log_ndjson(&[applied_entry(2, 0, 1), applied_entry(1, 1, 2)]).unwrap();
    let mut dst2 = PairedStore::new(InMemoryEventStore::default(), InMemorySnapshotStore::new());
    let err = import_action_log_ndjson_into_store(&mut dst2, &app_meta, &bad_seq).unwrap_err();
    assert!(matches!(err, StoreError::Corruption { .. }));

    let err = import_action_log_ndjson_into_store(&mut dst2, &app_meta, "{not-json").unwrap_err();
    assert!(matches!(err, StoreError::Serialization { .. }));
}
