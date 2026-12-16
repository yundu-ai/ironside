use std::collections::{HashSet, VecDeque};

use ironside_core::agent::{ActionLogEntry, ActionLogOutcome, ApprovalId, Revision};
use ironside_core::semantic::SemanticTree;

use super::{
    CompactionPolicy, CompactionReport, EventStore, KernelStore, PatchRange, SnapshotRecord,
    SnapshotStore, StoreError, StoreMetadata,
};

/// Bounded in-memory ring-buffer `EventStore` (evicts oldest entries at capacity; minimum capacity 1).
#[derive(Debug, Clone)]
pub struct InMemoryEventStore {
    capacity: usize,
    entries: VecDeque<ActionLogEntry>,
    truncated: bool,
    patch_window_floor: Revision,
}

impl InMemoryEventStore {
    pub fn with_capacity(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            entries: VecDeque::new(),
            truncated: false,
            patch_window_floor: Revision::initial(),
        }
    }

    pub const fn capacity(&self) -> usize {
        self.capacity
    }

    pub const fn is_truncated(&self) -> bool {
        self.truncated
    }
}

impl Default for InMemoryEventStore {
    fn default() -> Self {
        Self::with_capacity(256)
    }
}

impl EventStore for InMemoryEventStore {
    fn append(&mut self, entry: ActionLogEntry) -> Result<(), StoreError> {
        if self.entries.len() == self.capacity {
            self.entries.pop_front();
            self.truncated = true;
        }
        self.entries.push_back(entry);
        Ok(())
    }

    fn entries(&self) -> Result<Vec<ActionLogEntry>, StoreError> {
        Ok(self.entries.iter().cloned().collect())
    }

    fn oldest_patch_base(&self) -> Result<Option<Revision>, StoreError> {
        Ok(self
            .entries
            .iter()
            .find_map(|entry| entry.patch.as_ref().map(|p| p.from)))
    }

    fn patches_since(&self, since: Revision, current: Revision) -> Result<PatchRange, StoreError> {
        if since == current {
            return Ok(PatchRange::UpToDate);
        }
        if since > current {
            return Ok(PatchRange::InvalidRange { since, current });
        }
        if since < self.patch_window_floor {
            return Ok(PatchRange::WindowExceeded {
                oldest_available: self.oldest_patch_base()?,
            });
        }

        let mut patches = Vec::new();
        let mut cursor = since;
        for entry in &self.entries {
            let Some(patch) = &entry.patch else {
                continue;
            };
            if patch.to <= since {
                continue;
            }
            if patch.from != cursor {
                return Ok(PatchRange::WindowExceeded {
                    oldest_available: self.oldest_patch_base()?,
                });
            }
            patches.push(patch.clone());
            cursor = patch.to;
            if cursor == current {
                return Ok(PatchRange::Patches(patches));
            }
        }
        Ok(PatchRange::WindowExceeded {
            oldest_available: self.oldest_patch_base()?,
        })
    }

    fn prune_patches_before(&mut self, keep_from_revision: Revision) -> Result<usize, StoreError> {
        let mut pruned = 0usize;
        for entry in &mut self.entries {
            if entry.revision_after <= keep_from_revision && entry.patch.take().is_some() {
                pruned += 1;
            }
        }
        self.patch_window_floor = self.patch_window_floor.max(keep_from_revision);
        Ok(pruned)
    }

    fn purge_entries_before(&mut self, keep_from_revision: Revision) -> Result<usize, StoreError> {
        let before = self.entries.len();
        self.entries
            .retain(|entry| !is_entry_before_keep_revision(entry, keep_from_revision));
        let purged = before - self.entries.len();
        if purged > 0 {
            self.truncated = true;
        }
        self.patch_window_floor = self.patch_window_floor.max(keep_from_revision);
        Ok(purged)
    }
}

#[derive(Debug, Default, Clone)]
pub struct InMemorySnapshotStore {
    latest: Option<(Revision, SemanticTree)>,
}

impl InMemorySnapshotStore {
    pub fn new() -> Self {
        Self { latest: None }
    }
}

impl SnapshotStore for InMemorySnapshotStore {
    fn save_snapshot(&mut self, revision: Revision, tree: SemanticTree) -> Result<(), StoreError> {
        self.latest = Some((revision, tree));
        Ok(())
    }

    fn latest_snapshot(&self) -> Result<Option<(Revision, SemanticTree)>, StoreError> {
        Ok(self.latest.clone())
    }
}

/// Adapter combining separate `EventStore` and `SnapshotStore` implementations into a `KernelStore`.
#[derive(Debug, Clone)]
pub struct PairedStore<E, S> {
    event_store: E,
    snapshot_store: S,
    metadata: Option<StoreMetadata>,
    latest_snapshot_record: Option<SnapshotRecord>,
    latest_app_snapshot: Option<SnapshotRecord>,
}

impl<E, S> PairedStore<E, S> {
    pub fn new(event_store: E, snapshot_store: S) -> Self {
        Self {
            event_store,
            snapshot_store,
            metadata: None,
            latest_snapshot_record: None,
            latest_app_snapshot: None,
        }
    }

    pub fn event_store(&self) -> &E {
        &self.event_store
    }

    pub fn snapshot_store(&self) -> &S {
        &self.snapshot_store
    }
}

pub type InMemoryKernelStore = PairedStore<InMemoryEventStore, InMemorySnapshotStore>;

impl InMemoryKernelStore {
    pub fn with_capacity(capacity: usize) -> Self {
        Self::new(
            InMemoryEventStore::with_capacity(capacity),
            InMemorySnapshotStore::new(),
        )
    }
}

impl<E: EventStore, S: SnapshotStore> EventStore for PairedStore<E, S> {
    fn append(&mut self, entry: ActionLogEntry) -> Result<(), StoreError> {
        self.event_store.append(entry)
    }

    fn entries(&self) -> Result<Vec<ActionLogEntry>, StoreError> {
        self.event_store.entries()
    }

    fn oldest_patch_base(&self) -> Result<Option<Revision>, StoreError> {
        self.event_store.oldest_patch_base()
    }

    fn patches_since(&self, since: Revision, current: Revision) -> Result<PatchRange, StoreError> {
        self.event_store.patches_since(since, current)
    }

    fn prune_patches_before(&mut self, keep_from_revision: Revision) -> Result<usize, StoreError> {
        self.event_store.prune_patches_before(keep_from_revision)
    }

    fn purge_entries_before(&mut self, keep_from_revision: Revision) -> Result<usize, StoreError> {
        self.event_store.purge_entries_before(keep_from_revision)
    }
}

impl<E: EventStore, S: SnapshotStore> SnapshotStore for PairedStore<E, S> {
    fn save_snapshot(&mut self, revision: Revision, tree: SemanticTree) -> Result<(), StoreError> {
        self.snapshot_store.save_snapshot(revision, tree.clone())?;
        let created_at_seq = self
            .metadata
            .as_ref()
            .map_or(0, |m| m.next_log_seq.saturating_sub(1));
        self.latest_snapshot_record = Some(SnapshotRecord {
            revision,
            semantic_tree: tree,
            app_state: None,
            created_at_seq,
        });
        Ok(())
    }

    fn latest_snapshot(&self) -> Result<Option<(Revision, SemanticTree)>, StoreError> {
        self.snapshot_store.latest_snapshot()
    }
}

impl<E: EventStore, S: SnapshotStore> KernelStore for PairedStore<E, S> {
    fn load_metadata(&self) -> Result<Option<StoreMetadata>, StoreError> {
        Ok(self.metadata.clone())
    }

    fn initialize(
        &mut self,
        meta: &StoreMetadata,
        initial: SnapshotRecord,
    ) -> Result<(), StoreError> {
        self.snapshot_store
            .save_snapshot(initial.revision, initial.semantic_tree.clone())?;
        if initial.app_state.is_some() {
            self.latest_app_snapshot = Some(initial.clone());
        }
        self.latest_snapshot_record = Some(initial);
        self.metadata = Some(meta.clone());
        Ok(())
    }

    fn commit_entry(
        &mut self,
        entry: ActionLogEntry,
        meta: &StoreMetadata,
        snapshot: Option<SnapshotRecord>,
    ) -> Result<(), StoreError> {
        if let Some(snap) = snapshot.as_ref() {
            self.snapshot_store
                .save_snapshot(snap.revision, snap.semantic_tree.clone())?;
        }
        self.event_store.append(entry)?;
        if let Some(snap) = snapshot {
            if snap.app_state.is_some() {
                self.latest_app_snapshot = Some(snap.clone());
            }
            self.latest_snapshot_record = Some(snap);
        }
        self.metadata = Some(meta.clone());
        Ok(())
    }

    fn latest_snapshot_record(&self) -> Result<Option<SnapshotRecord>, StoreError> {
        Ok(self.latest_snapshot_record.clone())
    }

    fn latest_app_state_snapshot(&self) -> Result<Option<SnapshotRecord>, StoreError> {
        Ok(self.latest_app_snapshot.clone())
    }

    fn compact(&mut self, policy: CompactionPolicy) -> Result<CompactionReport, StoreError> {
        let mut meta = self
            .metadata
            .clone()
            .ok_or_else(|| StoreError::CompactionRejected {
                reason: "cannot compact an uninitialized store".to_string(),
            })?;

        match policy {
            CompactionPolicy::PrunePatchesBefore { keep_from_revision } => {
                let effective = keep_from_revision.min(meta.current_revision);
                let pruned_patches = self.event_store.prune_patches_before(effective)?;
                meta.patch_window_floor_revision = meta.patch_window_floor_revision.max(effective);
                self.metadata = Some(meta.clone());
                Ok(CompactionReport {
                    pruned_patches,
                    purged_entries: 0,
                    patch_window_floor_revision: meta.patch_window_floor_revision,
                    compacted_before_revision: meta.compacted_before_revision,
                })
            }
            CompactionPolicy::PurgeEntriesBefore {
                keep_from_revision,
                allow_without_app_snapshot,
            } => {
                let effective = keep_from_revision.min(meta.current_revision);
                if !allow_without_app_snapshot {
                    let has_baseline = self
                        .latest_app_snapshot
                        .as_ref()
                        .is_some_and(|snap| snap.revision >= effective && snap.app_state.is_some());
                    if !has_baseline {
                        return Err(StoreError::CompactionRejected {
                            reason: format!(
                                "cannot purge entries before {effective} without an app_state checkpoint snapshot at or above {effective}"
                            ),
                        });
                    }
                    let entries = self.event_store.entries()?;
                    if has_unresolved_pending_approval_in_purge_range(&entries, effective) {
                        return Err(StoreError::CompactionRejected {
                            reason: format!(
                                "cannot purge entries before {effective} while pending approvals exist within the purged range"
                            ),
                        });
                    }
                }
                let purged_entries = self.event_store.purge_entries_before(effective)?;
                meta.compacted_before_revision = meta.compacted_before_revision.max(effective);
                meta.patch_window_floor_revision = meta.patch_window_floor_revision.max(effective);
                self.metadata = Some(meta.clone());
                Ok(CompactionReport {
                    pruned_patches: 0,
                    purged_entries,
                    patch_window_floor_revision: meta.patch_window_floor_revision,
                    compacted_before_revision: meta.compacted_before_revision,
                })
            }
        }
    }

    fn import_entries(
        &mut self,
        meta: &StoreMetadata,
        entries: Vec<ActionLogEntry>,
    ) -> Result<usize, StoreError> {
        if self.metadata.is_some() || !self.event_store.entries()?.is_empty() {
            return Err(StoreError::Corruption {
                detail: "cannot import NDJSON into a non-empty store".to_string(),
            });
        }
        let count = entries.len();
        for entry in entries {
            self.event_store.append(entry)?;
        }
        self.metadata = Some(meta.clone());
        Ok(count)
    }

    fn update_clock(&mut self, tick: ironside_core::agent::LogicalTick) -> Result<(), StoreError> {
        if let Some(meta) = self.metadata.as_mut() {
            meta.current_tick = meta.current_tick.max(tick);
        }
        Ok(())
    }
}

pub(crate) fn is_entry_before_keep_revision(
    entry: &ActionLogEntry,
    keep_from_revision: Revision,
) -> bool {
    entry.revision_after < keep_from_revision
        || (entry.revision_before < keep_from_revision
            && entry.revision_after == keep_from_revision)
}

pub(crate) fn has_unresolved_pending_approval_in_purge_range(
    entries: &[ActionLogEntry],
    keep_from_revision: Revision,
) -> bool {
    let mut pending_in_range: HashSet<ApprovalId> = HashSet::new();
    for entry in entries {
        match &entry.outcome {
            ActionLogOutcome::PendingApproval { approval_id } => {
                if is_entry_before_keep_revision(entry, keep_from_revision) {
                    pending_in_range.insert(*approval_id);
                }
            }
            ActionLogOutcome::ApprovalDecided { approval_id, .. } => {
                pending_in_range.remove(approval_id);
            }
            _ => {}
        }
    }
    !pending_in_range.is_empty()
}
