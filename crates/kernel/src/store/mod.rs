mod error;
mod memory;
mod ndjson;
#[cfg(feature = "sqlite-store")]
pub(crate) mod sqlite;
#[cfg(test)]
mod tests;

use ironside_core::agent::{ActionLogEntry, LogicalTick, Revision, RevisionPatch};
use ironside_core::semantic::SemanticTree;
use serde_json::Value;

use crate::app::KernelAppMetadata;

pub use error::{KernelMountError, StoreError};
pub use memory::{InMemoryEventStore, InMemoryKernelStore, InMemorySnapshotStore, PairedStore};
pub use ndjson::{
    export_action_log_ndjson, import_action_log_ndjson_into_store, parse_action_log_ndjson,
};
#[cfg(feature = "sqlite-store")]
pub use sqlite::{CURRENT_SCHEMA_VERSION, SqliteKernelStore, SqliteStoreConfig, SqliteSynchronous};

#[derive(Debug, Clone, PartialEq)]
pub enum PatchRange {
    UpToDate,
    /// Contiguous RFC 6902 patch sequence from `since` to `current`.
    Patches(Vec<RevisionPatch>),
    /// Requested revision falls outside the retained or unpruned patch window; caller must resync.
    WindowExceeded {
        oldest_available: Option<Revision>,
    },
    /// Requested `since` revision is greater than `current`.
    InvalidRange {
        since: Revision,
        current: Revision,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreMetadata {
    pub app: KernelAppMetadata,
    pub current_revision: Revision,
    pub current_tick: LogicalTick,
    pub next_log_seq: u64,
    pub patch_window_floor_revision: Revision,
    pub compacted_before_revision: Revision,
}

/// Persisted snapshot of a `SemanticTree` and optional `SnapshotableKernelApp` state checkpoint.
#[derive(Debug, Clone, PartialEq)]
pub struct SnapshotRecord {
    pub revision: Revision,
    pub semantic_tree: SemanticTree,
    pub app_state: Option<Value>,
    pub created_at_seq: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompactionPolicy {
    /// Drops RFC 6902 patch payloads for entries with `revision_after <= keep_from_revision`
    /// while retaining `ActionLogEntry` rows for full-replay recovery.
    PrunePatchesBefore { keep_from_revision: Revision },
    /// Physically deletes `ActionLog` entries preceding `keep_from_revision`.
    /// When `allow_without_app_snapshot` is `false`, requires an `app_state` checkpoint at or above
    /// `keep_from_revision` and no unresolved pending approvals in the purged range.
    PurgeEntriesBefore {
        keep_from_revision: Revision,
        allow_without_app_snapshot: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompactionReport {
    pub pruned_patches: usize,
    pub purged_entries: usize,
    pub patch_window_floor_revision: Revision,
    pub compacted_before_revision: Revision,
}

pub trait EventStore {
    fn append(&mut self, entry: ActionLogEntry) -> Result<(), StoreError>;

    fn entries(&self) -> Result<Vec<ActionLogEntry>, StoreError>;

    /// Returns the earliest `patch.from` revision available in the retained window.
    fn oldest_patch_base(&self) -> Result<Option<Revision>, StoreError>;

    fn patches_since(&self, since: Revision, current: Revision) -> Result<PatchRange, StoreError>;

    /// Optional primitive backing `CompactionPolicy::PrunePatchesBefore`; returns `StoreError::CompactionRejected` by default.
    fn prune_patches_before(&mut self, _keep_from_revision: Revision) -> Result<usize, StoreError> {
        Err(StoreError::CompactionRejected {
            reason: "event store implementation does not support patch pruning".to_string(),
        })
    }

    /// Optional primitive backing `CompactionPolicy::PurgeEntriesBefore`; returns `StoreError::CompactionRejected` by default.
    fn purge_entries_before(&mut self, _keep_from_revision: Revision) -> Result<usize, StoreError> {
        Err(StoreError::CompactionRejected {
            reason: "event store implementation does not support entry purging".to_string(),
        })
    }
}

pub trait SnapshotStore {
    fn save_snapshot(&mut self, revision: Revision, tree: SemanticTree) -> Result<(), StoreError>;
    fn latest_snapshot(&self) -> Result<Option<(Revision, SemanticTree)>, StoreError>;
}

/// Single-transaction atomic storage contract unifying action logs, snapshots, metadata, and log compaction.
pub trait KernelStore: EventStore + SnapshotStore {
    /// Loads stored metadata, returning `Ok(None)` for an uninitialized store.
    fn load_metadata(&self) -> Result<Option<StoreMetadata>, StoreError>;

    /// Atomically writes initial metadata and the `Revision(0)` snapshot into an empty store.
    fn initialize(
        &mut self,
        meta: &StoreMetadata,
        initial: SnapshotRecord,
    ) -> Result<(), StoreError>;

    /// Atomically commits an `ActionLogEntry`, updated `StoreMetadata`, and optional snapshot in a single transaction.
    fn commit_entry(
        &mut self,
        entry: ActionLogEntry,
        meta: &StoreMetadata,
        snapshot: Option<SnapshotRecord>,
    ) -> Result<(), StoreError>;

    fn latest_snapshot_record(&self) -> Result<Option<SnapshotRecord>, StoreError>;

    /// Returns the most recent snapshot carrying `app_state` for `SnapshotableKernelApp` checkpoint recovery.
    fn latest_app_state_snapshot(&self) -> Result<Option<SnapshotRecord>, StoreError>;

    /// Atomically executes log compaction or patch pruning according to `policy`.
    fn compact(&mut self, policy: CompactionPolicy) -> Result<CompactionReport, StoreError>;

    /// Bulk-imports validated entries and metadata into an empty store.
    fn import_entries(
        &mut self,
        meta: &StoreMetadata,
        entries: Vec<ActionLogEntry>,
    ) -> Result<usize, StoreError>;

    /// Persists the logical clock tick so clock advances survive restart even without a subsequent commit.
    fn update_clock(&mut self, _tick: LogicalTick) -> Result<(), StoreError> {
        Ok(())
    }
}
