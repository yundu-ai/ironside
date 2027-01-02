use ironside_core::agent::{LogicalTick, Revision};

use crate::app::{KernelApp, SnapshotableKernelApp};
use crate::approval::ApprovalManager;
use crate::config::KernelConfig;
use crate::lease::LeaseManager;
use crate::replay::{hydrate_approvals_before_checkpoint, replay_entries_without_persisting};
use crate::store::{KernelMountError, KernelStore, StoreError, StoreMetadata};

use super::{AgentKernel, StateSnapshotCaptureFn};

pub(super) fn open_with_store_impl<A: KernelApp, St: KernelStore>(
    app: A,
    config: KernelConfig,
    store: St,
) -> Result<AgentKernel<A, St>, KernelMountError> {
    AgentKernel::<A, St>::validate_action_descriptors(&app, &config)?;
    let Some(meta) = store.load_metadata()? else {
        return AgentKernel::mount_fresh_internal(app, config, store, None);
    };

    open_full_replay_internal(app, config, store, meta, None)
}

pub(super) fn open_with_snapshotable_store_impl<A: SnapshotableKernelApp, St: KernelStore>(
    mut app: A,
    config: KernelConfig,
    store: St,
) -> Result<AgentKernel<A, St>, KernelMountError> {
    AgentKernel::<A, St>::validate_action_descriptors(&app, &config)?;
    let capture: StateSnapshotCaptureFn<A> = A::capture_state_snapshot;
    let Some(meta) = store.load_metadata()? else {
        return AgentKernel::mount_fresh_internal(app, config, store, Some(capture));
    };

    let metadata = app.metadata();
    if meta.app.id != metadata.id {
        return Err(StoreError::RecoveryMismatch {
            reason: format!(
                "store app_id `{}` does not match kernel app `{}`",
                meta.app.id, metadata.id
            ),
        }
        .into());
    }

    let Some(checkpoint) = store.latest_app_state_snapshot()? else {
        return open_full_replay_internal(app, config, store, meta, Some(capture));
    };

    let Some(state_value) = checkpoint.app_state.as_ref() else {
        return open_full_replay_internal(app, config, store, meta, Some(capture));
    };

    if checkpoint.revision < meta.compacted_before_revision {
        return Err(StoreError::RecoveryMismatch {
            reason: format!(
                "latest app_state snapshot ({}) precedes compacted_before_revision ({})",
                checkpoint.revision, meta.compacted_before_revision
            ),
        }
        .into());
    }

    app.restore_state_snapshot(state_value)
        .map_err(|reason| StoreError::RecoveryMismatch {
            reason: format!(
                "failed to restore app_state snapshot at {}: {reason}",
                checkpoint.revision
            ),
        })?;

    let restored_tree = app.project_semantic_tree()?;
    if restored_tree != checkpoint.semantic_tree {
        return Err(StoreError::RecoveryMismatch {
            reason: format!(
                "projected SemanticTree after restoring app_state at {} does not match stored checkpoint",
                checkpoint.revision
            ),
        }
        .into());
    }

    let entries = store.entries()?;
    let mut kernel = AgentKernel {
        app,
        metadata,
        config,
        clock: LogicalTick::new(0),
        revision: checkpoint.revision,
        semantic_tree: restored_tree,
        leases: LeaseManager::new(),
        approvals: ApprovalManager::new(),
        store,
        next_log_seq: checkpoint.created_at_seq.saturating_add(1),
        last_patch: None,
        patch_window_floor_revision: meta.patch_window_floor_revision,
        compacted_before_revision: meta.compacted_before_revision,
        trace_observer: None,
        state_snapshot_capture: Some(capture),
    };

    let split_idx = entries.partition_point(|e| e.seq <= checkpoint.created_at_seq);
    let (pre_checkpoint, tail) = entries.split_at(split_idx);

    hydrate_approvals_before_checkpoint(&mut kernel, pre_checkpoint)?;
    replay_entries_without_persisting(&mut kernel, tail)?;

    finalize_and_verify_recovery(&mut kernel, &meta)?;
    Ok(kernel)
}

fn open_full_replay_internal<A: KernelApp, St: KernelStore>(
    app: A,
    config: KernelConfig,
    store: St,
    meta: StoreMetadata,
    state_snapshot_capture: Option<StateSnapshotCaptureFn<A>>,
) -> Result<AgentKernel<A, St>, KernelMountError> {
    let metadata = app.metadata();
    if meta.app.id != metadata.id {
        return Err(StoreError::RecoveryMismatch {
            reason: format!(
                "store app_id `{}` does not match kernel app `{}`",
                meta.app.id, metadata.id
            ),
        }
        .into());
    }

    if meta.compacted_before_revision > Revision::initial() {
        return Err(StoreError::RecoveryMismatch {
            reason: format!(
                "store has physically purged entries before {}; recovery requires SnapshotableKernelApp with an app_state checkpoint",
                meta.compacted_before_revision
            ),
        }
        .into());
    }

    let initial_tree = app.project_semantic_tree()?;
    let entries = store.entries()?;

    let mut kernel = AgentKernel {
        app,
        metadata,
        config,
        clock: LogicalTick::new(0),
        revision: Revision::initial(),
        semantic_tree: initial_tree,
        leases: LeaseManager::new(),
        approvals: ApprovalManager::new(),
        store,
        next_log_seq: 1,
        last_patch: None,
        patch_window_floor_revision: meta.patch_window_floor_revision,
        compacted_before_revision: meta.compacted_before_revision,
        trace_observer: None,
        state_snapshot_capture,
    };

    replay_entries_without_persisting(&mut kernel, &entries)?;
    finalize_and_verify_recovery(&mut kernel, &meta)?;
    Ok(kernel)
}

fn finalize_and_verify_recovery<A: KernelApp, St: KernelStore>(
    kernel: &mut AgentKernel<A, St>,
    meta: &StoreMetadata,
) -> Result<(), KernelMountError> {
    if meta.current_tick > kernel.clock {
        kernel.clock = meta.current_tick;
        kernel.approvals.expire_due(kernel.clock);
    }
    kernel.next_log_seq = kernel.next_log_seq.max(meta.next_log_seq);
    kernel.leases.clear();

    if kernel.revision != meta.current_revision {
        return Err(StoreError::RecoveryMismatch {
            reason: format!(
                "recovered revision {} does not match store metadata revision {}",
                kernel.revision, meta.current_revision
            ),
        }
        .into());
    }

    let projected = kernel.app.project_semantic_tree()?;
    if projected != kernel.semantic_tree {
        return Err(StoreError::RecoveryMismatch {
            reason: "recovered app projection diverged from replayed SemanticTree".to_string(),
        }
        .into());
    }

    match kernel.store.latest_snapshot()? {
        Some((snap_rev, snap_tree)) => {
            if snap_rev != kernel.revision || snap_tree != kernel.semantic_tree {
                return Err(StoreError::RecoveryMismatch {
                    reason: format!(
                        "recovered state ({}) does not match stored latest snapshot ({snap_rev})",
                        kernel.revision
                    ),
                }
                .into());
            }
        }
        None => {
            // NDJSON imports carry only ActionLogEntry records, so the first recovery materializes the snapshot.
            kernel
                .store
                .save_snapshot(kernel.revision, kernel.semantic_tree.clone())?;
        }
    }

    Ok(())
}
