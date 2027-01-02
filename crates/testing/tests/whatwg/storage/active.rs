//! Active WHATWG Storage conformance tests exercising shipped Ironside storage APIs.

use std::sync::{Arc, Mutex, OnceLock};

use ironside_core::agent::{
    ActionLogEntry, ActionLogOutcome, Actor, ApprovalId, ApprovalStatus, LogicalTick, Revision,
    RevisionPatch,
};
use ironside_core::os_capabilities::{
    MemoryOsCapabilities, OsCapabilityError, OsCapabilityHost, SecureStorageEntry, SecureStorageKey,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
};
use ironside_debug::providers::{
    StorageEntry, StorageInspectorProvider, StorageScope, clear_storage_providers,
    register_storage_provider, snapshot_storage_entries,
};
use ironside_kernel::{
    CompactionPolicy, EventStore, InMemoryEventStore, InMemoryKernelStore, KernelAppMetadata,
    KernelStore, PatchRange, SnapshotRecord, SnapshotStore, StoreError, StoreMetadata,
    export_action_log_ndjson, import_action_log_ndjson_into_store, parse_action_log_ndjson,
};
use serde_json::json;

fn storage_probe_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

fn sample_tree(label: &str) -> SemanticTree {
    let mut builder = SemanticTreeBuilder::new();
    builder
        .set_root(
            SemanticNodeDraft::new(SemanticKey::new("app").unwrap(), SemanticRole::Document)
                .with_label(label),
        )
        .unwrap();
    builder.build().unwrap()
}

fn sample_entry(seq: u64, from: u64, to: u64, with_patch: bool) -> ActionLogEntry {
    ActionLogEntry {
        seq,
        revision_before: Revision::new(from),
        revision_after: Revision::new(to),
        tick: LogicalTick::new(seq),
        actor: Actor::human("tester"),
        action: "storage.write".to_string(),
        target: None,
        params: json!({ "seq": seq }),
        outcome: ActionLogOutcome::Applied {
            output: json!({ "rev": to }),
        },
        trace: None,
        patch: with_patch.then(|| RevisionPatch {
            from: Revision::new(from),
            to: Revision::new(to),
            operations: vec![
                json!({ "op": "replace", "path": "/nodes/0/label", "value": format!("rev-{to}") }),
            ],
        }),
    }
}

fn sample_meta(rev: u64, tick: u64, next_seq: u64) -> StoreMetadata {
    StoreMetadata {
        app: KernelAppMetadata::new("whatwg.storage", "Storage Conformance", "1.0.0"),
        current_revision: Revision::new(rev),
        current_tick: LogicalTick::new(tick),
        next_log_seq: next_seq,
        patch_window_floor_revision: Revision::new(0),
        compacted_before_revision: Revision::new(0),
    }
}

struct StaticStorageProvider {
    name: &'static str,
    entries: Vec<StorageEntry>,
}

impl StorageInspectorProvider for StaticStorageProvider {
    fn provider_name(&self) -> &str {
        self.name
    }

    fn list_entries(&self) -> Vec<StorageEntry> {
        self.entries.clone()
    }
}

#[test]
fn event_store_capacity_boundaries_eviction_and_patch_range_matrix() {
    // Capacity 0 is clamped to minimum 1.
    let mut cap0 = InMemoryEventStore::with_capacity(0);
    assert_eq!(cap0.capacity(), 1);
    assert!(!cap0.is_truncated());
    assert_eq!(cap0.oldest_patch_base().unwrap(), None);

    cap0.append(sample_entry(1, 0, 1, true)).unwrap();
    assert!(!cap0.is_truncated());
    assert_eq!(cap0.oldest_patch_base().unwrap(), Some(Revision::new(0)));

    // Overflowing capacity 1 evicts oldest entry and marks store truncated.
    cap0.append(sample_entry(2, 1, 2, true)).unwrap();
    assert!(cap0.is_truncated());
    assert_eq!(cap0.entries().unwrap().len(), 1);
    assert_eq!(cap0.oldest_patch_base().unwrap(), Some(Revision::new(1)));
    assert_eq!(
        cap0.patches_since(Revision::new(2), Revision::new(2))
            .unwrap(),
        PatchRange::UpToDate
    );
    assert_eq!(
        cap0.patches_since(Revision::new(3), Revision::new(2))
            .unwrap(),
        PatchRange::InvalidRange {
            since: Revision::new(3),
            current: Revision::new(2),
        }
    );
    assert_eq!(
        cap0.patches_since(Revision::new(0), Revision::new(2))
            .unwrap(),
        PatchRange::WindowExceeded {
            oldest_available: Some(Revision::new(1)),
        }
    );

    // Contiguous patch range retrieval and gap detection.
    let mut ring = InMemoryEventStore::with_capacity(4);
    ring.append(sample_entry(1, 0, 1, true)).unwrap();
    ring.append(sample_entry(2, 1, 2, true)).unwrap();
    ring.append(sample_entry(3, 2, 3, true)).unwrap();
    let range = ring
        .patches_since(Revision::new(0), Revision::new(3))
        .unwrap();
    match range {
        PatchRange::Patches(patches) => {
            assert_eq!(patches.len(), 3);
            assert_eq!(patches[0].from, Revision::new(0));
            assert_eq!(patches[2].to, Revision::new(3));
        }
        other => panic!("expected contiguous Patches, got {other:?}"),
    }

    // Pruning patches before rev 2 raises floor and makes since=0 WindowExceeded.
    let pruned = ring.prune_patches_before(Revision::new(2)).unwrap();
    assert_eq!(pruned, 2);
    assert_eq!(ring.oldest_patch_base().unwrap(), Some(Revision::new(2)));
    assert!(matches!(
        ring.patches_since(Revision::new(0), Revision::new(3))
            .unwrap(),
        PatchRange::WindowExceeded { .. }
    ));
    assert!(matches!(
        ring.patches_since(Revision::new(2), Revision::new(3))
            .unwrap(),
        PatchRange::Patches(ref p) if p.len() == 1
    ));
}

#[test]
fn kernel_store_atomic_commit_snapshots_clock_and_compaction_guards() {
    let mut store = InMemoryKernelStore::with_capacity(16);
    assert!(store.load_metadata().unwrap().is_none());
    assert!(store.latest_snapshot().unwrap().is_none());
    assert!(store.latest_app_state_snapshot().unwrap().is_none());

    // Compacting an uninitialized store is rejected.
    assert!(matches!(
        store.compact(CompactionPolicy::PrunePatchesBefore {
            keep_from_revision: Revision::new(1),
        }),
        Err(StoreError::CompactionRejected { .. })
    ));

    // Initialize at rev 0 without app_state checkpoint.
    let meta0 = sample_meta(0, 0, 1);
    store
        .initialize(
            &meta0,
            SnapshotRecord {
                revision: Revision::new(0),
                semantic_tree: sample_tree("init"),
                app_state: None,
                created_at_seq: 0,
            },
        )
        .unwrap();
    assert!(store.latest_app_state_snapshot().unwrap().is_none());

    // Commit rev 1 with a PendingApproval outcome.
    let approval_id = ApprovalId::new(42);
    let mut pending = sample_entry(1, 0, 1, true);
    pending.outcome = ActionLogOutcome::PendingApproval { approval_id };
    store
        .commit_entry(pending, &sample_meta(1, 1, 2), None)
        .unwrap();

    // Commit rev 2 with app_state checkpoint.
    let snap2 = SnapshotRecord {
        revision: Revision::new(2),
        semantic_tree: sample_tree("rev-2"),
        app_state: Some(json!({ "count": 2 })),
        created_at_seq: 2,
    };
    store
        .commit_entry(
            sample_entry(2, 1, 2, true),
            &sample_meta(2, 2, 3),
            Some(snap2),
        )
        .unwrap();
    assert_eq!(
        store.latest_snapshot().unwrap().unwrap().0,
        Revision::new(2)
    );
    assert_eq!(
        store.latest_app_state_snapshot().unwrap().unwrap().revision,
        Revision::new(2)
    );

    // Logical clock update is monotonic (advance works; regress is ignored).
    store.update_clock(LogicalTick::new(10)).unwrap();
    store.update_clock(LogicalTick::new(3)).unwrap();
    assert_eq!(
        store.load_metadata().unwrap().unwrap().current_tick,
        LogicalTick::new(10)
    );

    // Purge with allow_without_app_snapshot=false is blocked by unresolved PendingApproval in range.
    assert!(matches!(
        store.compact(CompactionPolicy::PurgeEntriesBefore {
            keep_from_revision: Revision::new(2),
            allow_without_app_snapshot: false,
        }),
        Err(StoreError::CompactionRejected { .. })
    ));

    // Resolve the pending approval at rev 3 and advance checkpoint so safe purge succeeds.
    let mut decided = sample_entry(3, 2, 3, true);
    decided.outcome = ActionLogOutcome::ApprovalDecided {
        approval_id,
        status: ApprovalStatus::Approved,
        decided_by: Actor::human("reviewer"),
        reason: Some("ok".to_string()),
        output: Some(json!({})),
    };
    store
        .commit_entry(
            decided,
            &sample_meta(3, 11, 4),
            Some(SnapshotRecord {
                revision: Revision::new(3),
                semantic_tree: sample_tree("rev-3"),
                app_state: Some(json!({ "count": 3 })),
                created_at_seq: 3,
            }),
        )
        .unwrap();

    let report = store
        .compact(CompactionPolicy::PurgeEntriesBefore {
            keep_from_revision: Revision::new(2),
            allow_without_app_snapshot: false,
        })
        .unwrap();
    assert_eq!(report.purged_entries, 2);
    assert_eq!(report.compacted_before_revision, Revision::new(2));
    assert_eq!(report.patch_window_floor_revision, Revision::new(2));
    assert_eq!(store.entries().unwrap().len(), 1);
}

#[test]
fn kernel_store_ndjson_export_import_and_non_empty_guard() {
    let entries = vec![sample_entry(1, 0, 1, true), sample_entry(2, 1, 2, true)];
    let ndjson = export_action_log_ndjson(&entries).expect("export ndjson");
    let parsed = parse_action_log_ndjson(&ndjson).expect("parse ndjson");
    assert_eq!(parsed, entries);
    assert!(parse_action_log_ndjson("{broken json\n").is_err());

    let mut fresh = InMemoryKernelStore::with_capacity(8);
    let meta = sample_meta(2, 2, 3);
    let imported = import_action_log_ndjson_into_store(&mut fresh, &meta.app, &ndjson)
        .expect("import into empty store");
    assert_eq!(imported, 2);
    assert_eq!(fresh.entries().unwrap().len(), 2);

    // Re-importing into a non-empty store MUST fail with StoreError::Corruption.
    assert!(matches!(
        fresh.import_entries(&meta, entries),
        Err(StoreError::Corruption { .. })
    ));
}

#[test]
fn storage_inspector_provider_registry_and_secure_storage_kv_boundaries() {
    let _guard = storage_probe_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    clear_storage_providers();

    assert_eq!(StorageScope::Preferences.as_str(), "preferences");
    assert_eq!(StorageScope::SecureStorage.as_str(), "secure_storage");
    assert_eq!(StorageScope::ActionLog.as_str(), "action_log");
    assert_eq!(StorageScope::AppCustom.as_str(), "app_custom");

    let p1 = Arc::new(StaticStorageProvider {
        name: "prefs",
        entries: vec![StorageEntry {
            provider: "prefs".into(),
            scope: StorageScope::Preferences,
            key: "theme".into(),
            value_preview: "dark".into(),
            size_bytes: 4,
            redacted: false,
        }],
    });
    let p2 = Arc::new(StaticStorageProvider {
        name: "keychain",
        entries: vec![StorageEntry {
            provider: "keychain".into(),
            scope: StorageScope::SecureStorage,
            key: "oauth_token".into(),
            value_preview: "***redacted***".into(),
            size_bytes: 64,
            redacted: true,
        }],
    });
    register_storage_provider(p1);
    register_storage_provider(p2);

    let snap = snapshot_storage_entries();
    assert_eq!(snap.len(), 2);
    assert!(!snap[0].redacted);
    assert!(snap[1].redacted);
    assert_eq!(snap[1].scope, StorageScope::SecureStorage);

    clear_storage_providers();
    assert!(snapshot_storage_entries().is_empty());

    // Real MemoryOsCapabilities SecureStorage KV contract.
    let host = MemoryOsCapabilities::new();
    let bad_key = SecureStorageKey::new("", "acct");
    assert_eq!(
        host.secure_storage_get(&bad_key),
        Err(OsCapabilityError::InvalidInput)
    );
    let key = SecureStorageKey::new("app.ironside", "session");
    assert!(!host.secure_storage_has(&key).unwrap());
    host.secure_storage_set(&SecureStorageEntry::new(
        "app.ironside",
        "session",
        b"tok-1".to_vec(),
    ))
    .unwrap();
    assert!(host.secure_storage_has(&key).unwrap());
    assert_eq!(
        host.secure_storage_get(&key).unwrap(),
        Some(b"tok-1".to_vec())
    );
    assert!(host.secure_storage_delete(&key).unwrap());
    assert!(!host.secure_storage_delete(&key).unwrap());
}
