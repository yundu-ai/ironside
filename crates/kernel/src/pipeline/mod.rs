mod approval_ops;
mod commit;
mod dispatch;
mod recovery;

use std::sync::Arc;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionLogEntry, ActionOutcome, Actor, ApprovalId,
    ApprovalRecord, CapabilityPolicy, CatchUpResponse, EditLease, LogicalTick, Revision,
    RevisionPatch, SemanticSubtree, SemanticSummary, SubtreeQuery,
};
use ironside_core::semantic::{SemanticKey, SemanticTree};
use serde_json::Value;

use crate::app::{KernelApp, KernelAppMetadata, SnapshotableKernelApp};
use crate::approval::ApprovalManager;
use crate::config::KernelConfig;
use crate::lease::LeaseManager;
use crate::observe::{build_summary, query_subtree};
use crate::store::{
    CompactionPolicy, CompactionReport, EventStore, InMemoryKernelStore, KernelMountError,
    KernelStore, PairedStore, PatchRange, SnapshotRecord, SnapshotStore, StoreError, StoreMetadata,
    export_action_log_ndjson,
};
use crate::trace::KernelTraceObserver;

pub(super) type StateSnapshotCaptureFn<A> = fn(&A) -> Result<Value, String>;

/// Summary of leases and approvals expired by advancing the logical clock.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClockAdvanceReport {
    pub now: LogicalTick,
    pub expired_leases: Vec<SemanticKey>,
    pub expired_approvals: Vec<ApprovalId>,
}

/// Structured receipt returned after deciding a pending approval.
#[derive(Debug, Clone, PartialEq)]
pub struct ApprovalResolution {
    pub approval: ApprovalRecord,
    pub outcome: Option<ActionOutcome>,
}

/// Model-agnostic, Sans-I/O single-writer deterministic `AgentKernel` state machine.
pub struct AgentKernel<A: KernelApp, St: KernelStore = InMemoryKernelStore> {
    pub(super) app: A,
    pub(super) metadata: KernelAppMetadata,
    pub(super) config: KernelConfig,
    pub(super) clock: LogicalTick,
    pub(super) revision: Revision,
    pub(super) semantic_tree: SemanticTree,
    pub(super) leases: LeaseManager,
    pub(super) approvals: ApprovalManager,
    pub(super) store: St,
    pub(super) next_log_seq: u64,
    pub(super) last_patch: Option<RevisionPatch>,
    pub(super) patch_window_floor_revision: Revision,
    pub(super) compacted_before_revision: Revision,
    pub(super) trace_observer: Option<Arc<dyn KernelTraceObserver>>,
    pub(super) state_snapshot_capture: Option<StateSnapshotCaptureFn<A>>,
}

impl<A: KernelApp> AgentKernel<A, InMemoryKernelStore> {
    /// Mounts `KernelApp` with default security config and bounded in-memory store.
    pub fn mount(app: A) -> Result<Self, KernelMountError> {
        Self::mount_with_config(app, KernelConfig::default())
    }

    /// Mounts `KernelApp` with explicit governance config and default bounded in-memory store.
    pub fn mount_with_config(app: A, config: KernelConfig) -> Result<Self, KernelMountError> {
        let cap = config.action_log_capacity;
        let store = InMemoryKernelStore::with_capacity(cap);
        Self::mount_with_store(app, config, store)
    }
}

impl<A: KernelApp, E: EventStore, S: SnapshotStore> AgentKernel<A, PairedStore<E, S>> {
    /// Mounts `KernelApp` with separate custom `EventStore` and `SnapshotStore` implementations.
    pub fn mount_with_stores(
        app: A,
        config: KernelConfig,
        event_store: E,
        snapshot_store: S,
    ) -> Result<Self, KernelMountError> {
        Self::mount_with_store(app, config, PairedStore::new(event_store, snapshot_store))
    }
}

impl<A: KernelApp, St: KernelStore> AgentKernel<A, St> {
    /// Mounts a fresh `KernelApp` onto a unified atomic `KernelStore`.
    pub fn mount_with_store(
        app: A,
        config: KernelConfig,
        store: St,
    ) -> Result<Self, KernelMountError> {
        Self::mount_fresh_internal(app, config, store, None)
    }

    /// Opens an existing `KernelStore` (or initializes an empty one) with full deterministic replay
    /// and strict latest-snapshot verification.
    pub fn open_with_store(
        app: A,
        config: KernelConfig,
        store: St,
    ) -> Result<Self, KernelMountError> {
        recovery::open_with_store_impl(app, config, store)
    }

    pub(super) fn validate_action_descriptors(
        app: &A,
        config: &KernelConfig,
    ) -> Result<(), KernelMountError> {
        for desc in app.actions() {
            if !desc.audit
                && config
                    .policy
                    .requires_approval_for_action(&desc.name, desc.risk)
            {
                return Err(KernelMountError::InvalidActionDescriptor {
                    action: desc.name,
                    reason: "actions requiring approval cannot disable audit".to_string(),
                });
            }
        }
        Ok(())
    }

    pub(super) fn mount_fresh_internal(
        app: A,
        config: KernelConfig,
        mut store: St,
        state_snapshot_capture: Option<StateSnapshotCaptureFn<A>>,
    ) -> Result<Self, KernelMountError> {
        Self::validate_action_descriptors(&app, &config)?;
        let metadata = app.metadata();
        let semantic_tree = app.project_semantic_tree()?;
        let app_state = match state_snapshot_capture {
            Some(capture) => Some(capture(&app).map_err(|reason| StoreError::Serialization {
                context: "initial_app_state_snapshot".to_string(),
                reason,
            })?),
            None => None,
        };
        let initial_meta = StoreMetadata {
            app: metadata.clone(),
            current_revision: Revision::initial(),
            current_tick: LogicalTick::new(0),
            next_log_seq: 1,
            patch_window_floor_revision: Revision::initial(),
            compacted_before_revision: Revision::initial(),
        };
        let initial_snap = SnapshotRecord {
            revision: Revision::initial(),
            semantic_tree: semantic_tree.clone(),
            app_state,
            created_at_seq: 0,
        };
        store.initialize(&initial_meta, initial_snap)?;
        Ok(Self {
            app,
            metadata,
            config,
            clock: LogicalTick::new(0),
            revision: Revision::initial(),
            semantic_tree,
            leases: LeaseManager::new(),
            approvals: ApprovalManager::new(),
            store,
            next_log_seq: 1,
            last_patch: None,
            patch_window_floor_revision: Revision::initial(),
            compacted_before_revision: Revision::initial(),
            trace_observer: None,
            state_snapshot_capture,
        })
    }

    /// Attaches a zero-dependency trace observer to this kernel (builder form).
    pub fn with_trace_observer(mut self, observer: Arc<dyn KernelTraceObserver>) -> Self {
        self.trace_observer = Some(observer);
        self
    }

    /// Replaces or clears the attached trace observer.
    pub fn set_trace_observer(&mut self, observer: Option<Arc<dyn KernelTraceObserver>>) {
        self.trace_observer = observer;
    }

    pub fn trace_observer(&self) -> Option<&Arc<dyn KernelTraceObserver>> {
        self.trace_observer.as_ref()
    }

    pub fn store(&self) -> &St {
        &self.store
    }

    pub fn metadata(&self) -> &KernelAppMetadata {
        &self.metadata
    }

    pub fn config(&self) -> &KernelConfig {
        &self.config
    }

    pub fn policy(&self) -> &CapabilityPolicy {
        &self.config.policy
    }

    pub fn set_policy(&mut self, policy: CapabilityPolicy) {
        self.config.policy = policy;
    }

    pub fn set_human_attached(&mut self, attached: bool) {
        self.config.human_attached = attached;
    }

    pub const fn clock(&self) -> LogicalTick {
        self.clock
    }

    pub const fn revision(&self) -> Revision {
        self.revision
    }

    pub fn semantic_tree(&self) -> &SemanticTree {
        &self.semantic_tree
    }

    pub fn last_patch(&self) -> Option<&RevisionPatch> {
        self.last_patch.as_ref()
    }

    pub fn actions(&self) -> Vec<ActionDescriptor> {
        self.app.actions()
    }

    pub fn authorized_actions_for(&self, actor: &Actor) -> Vec<ActionDescriptor> {
        self.app
            .actions()
            .into_iter()
            .filter(|desc| {
                self.config
                    .policy
                    .may_invoke_action(actor, &desc.name, desc.risk)
            })
            .collect()
    }

    pub fn app(&self) -> &A {
        &self.app
    }

    pub fn observe_summary(&self) -> SemanticSummary {
        self.observe_summary_with_threshold(self.config.summary_collapse_threshold)
    }

    pub fn observe_summary_with_threshold(&self, collapse_threshold: usize) -> SemanticSummary {
        build_summary(
            &self.semantic_tree,
            self.revision,
            self.approvals.pending().len(),
            collapse_threshold,
        )
    }

    pub fn query_subtree(&self, query: &SubtreeQuery) -> Result<SemanticSubtree, ActionError> {
        query_subtree(&self.semantic_tree, self.revision, query)
    }

    /// Catches up a reconnecting client from `last_revision`, mapping out-of-window and
    /// invalid ranges to `CatchUpResponse::ResyncRequired` while propagating `StoreError`.
    pub fn catch_up_since(&self, last_revision: Revision) -> Result<CatchUpResponse, StoreError> {
        match self.store.patches_since(last_revision, self.revision)? {
            PatchRange::UpToDate => Ok(CatchUpResponse::UpToDate {
                revision: self.revision,
            }),
            PatchRange::Patches(patches) => Ok(CatchUpResponse::Patches {
                from: last_revision,
                to: self.revision,
                patches,
            }),
            PatchRange::WindowExceeded { .. } | PatchRange::InvalidRange { .. } => {
                Ok(CatchUpResponse::ResyncRequired {
                    current_revision: self.revision,
                    summary: self.observe_summary(),
                })
            }
        }
    }

    /// Returns all currently retained `ActionLog` entries from the underlying store.
    pub fn action_log(&self) -> Result<Vec<ActionLogEntry>, StoreError> {
        self.store.entries()
    }

    /// Exports the currently retained `ActionLog` as standard NDJSON text.
    pub fn export_action_log_ndjson(&self) -> Result<String, StoreError> {
        let entries = self.store.entries()?;
        export_action_log_ndjson(&entries).map_err(|reason| StoreError::Serialization {
            context: "ndjson_export".to_string(),
            reason,
        })
    }

    /// Returns the latest persisted snapshot from the underlying store.
    pub fn latest_stored_snapshot(&self) -> Result<Option<(Revision, SemanticTree)>, StoreError> {
        self.store.latest_snapshot()
    }

    /// Executes log compaction or patch-window pruning atomically on the underlying store.
    pub fn compact_log(
        &mut self,
        policy: CompactionPolicy,
    ) -> Result<CompactionReport, StoreError> {
        let report = self.store.compact(policy)?;
        self.patch_window_floor_revision = report.patch_window_floor_revision;
        self.compacted_before_revision = report.compacted_before_revision;
        Ok(report)
    }

    pub fn advance_clock(&mut self, delta_ticks: u64) -> ClockAdvanceReport {
        self.clock = self.clock.saturating_add(delta_ticks);
        let expired_leases = self.leases.purge_expired(self.clock);
        let expired_approvals = self.approvals.expire_due(self.clock);
        let _ = self.store.update_clock(self.clock);
        ClockAdvanceReport {
            now: self.clock,
            expired_leases,
            expired_approvals,
        }
    }

    pub fn acquire_edit_lease(
        &mut self,
        target: SemanticKey,
        holder: Actor,
        ttl_ticks: u64,
    ) -> Result<EditLease, ActionError> {
        if self.semantic_tree.get_by_key(&target).is_none() {
            return Err(ActionError::TargetNotFound { target });
        }
        self.leases
            .acquire_or_renew(target, holder, self.clock, ttl_ticks)
    }

    pub fn release_edit_lease(&mut self, target: &SemanticKey, holder: &Actor) -> bool {
        self.leases.release(target, holder)
    }

    pub fn active_leases(&self) -> Vec<&EditLease> {
        self.leases.active_leases(self.clock)
    }

    pub fn approval(&self, id: ApprovalId) -> Option<&ApprovalRecord> {
        self.approvals.get(id)
    }

    pub fn approvals(&self) -> Vec<&ApprovalRecord> {
        self.approvals.all()
    }

    pub fn pending_approvals(&self) -> Vec<&ApprovalRecord> {
        self.approvals.pending()
    }

    pub(super) fn build_store_metadata(
        &self,
        revision: Revision,
        next_log_seq: u64,
    ) -> StoreMetadata {
        StoreMetadata {
            app: self.metadata.clone(),
            current_revision: revision,
            current_tick: self.clock,
            next_log_seq,
            patch_window_floor_revision: self.patch_window_floor_revision,
            compacted_before_revision: self.compacted_before_revision,
        }
    }
}

impl<A: SnapshotableKernelApp, St: KernelStore> AgentKernel<A, St> {
    /// Mounts a fresh `SnapshotableKernelApp`, persisting app-state checkpoints atomically on every commit.
    pub fn mount_snapshotable_with_store(
        app: A,
        config: KernelConfig,
        store: St,
    ) -> Result<Self, KernelMountError> {
        Self::mount_fresh_internal(app, config, store, Some(A::capture_state_snapshot))
    }

    /// Opens an existing `KernelStore` (or initializes an empty one) using the latest `app_state`
    /// checkpoint snapshot plus incremental tail replay when available.
    pub fn open_with_snapshotable_store(
        app: A,
        config: KernelConfig,
        store: St,
    ) -> Result<Self, KernelMountError> {
        recovery::open_with_snapshotable_store_impl(app, config, store)
    }
}
