use ironside_core::agent::{
    ActionLogEntry, ActionLogOutcome, ActionRequest, ApprovalDecision, ApprovalId, ApprovalRecord,
    ApprovalStatus, DispatchOutcome,
};

use crate::app::KernelApp;
use crate::config::KernelConfig;
use crate::observe::compute_rfc6902_patch;
use crate::pipeline::AgentKernel;
use crate::store::{KernelStore, StoreError, parse_action_log_ndjson};

/// Deterministically replays a standard NDJSON `ActionLog` into a fresh in-memory `AgentKernel`,
/// reconstructing committed state, `SemanticTree`, `Revision`, and approval statuses.
pub fn replay_action_log_ndjson<A: KernelApp>(
    app: A,
    config: KernelConfig,
    ndjson: &str,
) -> Result<AgentKernel<A>, String> {
    let entries = parse_action_log_ndjson(ndjson)?;
    let mut kernel = AgentKernel::mount_with_config(app, config).map_err(|err| err.to_string())?;

    for entry in entries {
        if entry.tick > kernel.clock() {
            let delta = entry.tick.value() - kernel.clock().value();
            kernel.advance_clock(delta);
        }

        match &entry.outcome {
            ActionLogOutcome::Applied { .. } => {
                // Non-audited actions advance `Revision` without writing `ActionLog` entries;
                // allow forward revision gaps while still catching backwards corruption.
                let req = build_replay_request(&entry, entry.revision_before <= kernel.revision());
                let outcome = kernel
                    .dispatch(req)
                    .map_err(|err| format!("replay seq {} failed: {err}", entry.seq))?;
                if !matches!(outcome, DispatchOutcome::Applied(_)) {
                    return Err(format!(
                        "replay seq {} expected immediate Applied outcome",
                        entry.seq
                    ));
                }
            }
            ActionLogOutcome::PendingApproval { approval_id } => {
                let req = build_replay_request(&entry, entry.revision_before <= kernel.revision());
                kernel
                    .replay_pending_approval(&req, *approval_id)
                    .map_err(|err| {
                        format!("replay seq {} pending approval failed: {err}", entry.seq)
                    })?;
            }
            ActionLogOutcome::ApprovalDecided {
                approval_id,
                status,
                decided_by,
                reason,
                ..
            } => {
                let decision = match status {
                    ApprovalStatus::Approved => ApprovalDecision::Approve {
                        reason: reason.clone(),
                    },
                    ApprovalStatus::Rejected => ApprovalDecision::Reject {
                        reason: reason.clone().unwrap_or_default(),
                    },
                    ApprovalStatus::Cancelled => ApprovalDecision::Cancel {
                        reason: reason.clone().unwrap_or_default(),
                    },
                    ApprovalStatus::Expired | ApprovalStatus::Pending => continue,
                };
                kernel
                    .decide_approval(*approval_id, decided_by.clone(), decision)
                    .map_err(|err| {
                        format!("replay seq {} approval decision failed: {err}", entry.seq)
                    })?;
            }
            ActionLogOutcome::Rejected { .. } => {}
        }
    }

    Ok(kernel)
}

/// Hydrates approval state, clock, sequence cursor, and `last_patch` from entries up to an
/// `app_state` checkpoint without re-invoking `KernelApp::execute`.
pub(crate) fn hydrate_approvals_before_checkpoint<A: KernelApp, St: KernelStore>(
    kernel: &mut AgentKernel<A, St>,
    entries: &[ActionLogEntry],
) -> Result<(), StoreError> {
    let mut prev_seq = 0u64;
    for entry in entries {
        if entry.seq <= prev_seq {
            return Err(StoreError::Corruption {
                detail: format!(
                    "action_log seq {} is not strictly increasing after {prev_seq}",
                    entry.seq
                ),
            });
        }
        prev_seq = entry.seq;

        if entry.tick > kernel.clock {
            kernel.clock = entry.tick;
            kernel.approvals.expire_due(kernel.clock);
        }
        kernel.next_log_seq = kernel.next_log_seq.max(entry.seq.saturating_add(1));
        if let Some(patch) = &entry.patch {
            kernel.last_patch = Some(patch.clone());
        }

        match &entry.outcome {
            ActionLogOutcome::PendingApproval { approval_id } => {
                restore_pending_approval_record(kernel, entry, *approval_id)?;
            }
            ActionLogOutcome::ApprovalDecided {
                approval_id,
                status,
                decided_by,
                reason,
                ..
            } => {
                let exec_rev =
                    (*status == ApprovalStatus::Approved).then_some(entry.revision_after);
                if kernel.approvals.get(*approval_id).is_some()
                    && matches!(
                        status,
                        ApprovalStatus::Approved
                            | ApprovalStatus::Rejected
                            | ApprovalStatus::Cancelled
                    )
                {
                    let _ = kernel.approvals.finalize(
                        *approval_id,
                        *status,
                        decided_by.clone(),
                        reason.clone(),
                        entry.tick,
                        exec_rev,
                    );
                }
                kernel.approvals.ensure_next_id_above(*approval_id);
            }
            ActionLogOutcome::Applied { .. } | ActionLogOutcome::Rejected { .. } => {}
        }
    }
    Ok(())
}

/// Deterministically replays persisted `ActionLogEntry` records into `kernel` WITHOUT writing
/// duplicate log rows back to `store` (used by `open_with_store` and `open_with_snapshotable_store`).
pub(crate) fn replay_entries_without_persisting<A: KernelApp, St: KernelStore>(
    kernel: &mut AgentKernel<A, St>,
    entries: &[ActionLogEntry],
) -> Result<(), StoreError> {
    let mut prev_seq = 0u64;
    for entry in entries {
        if entry.seq <= prev_seq {
            return Err(StoreError::Corruption {
                detail: format!(
                    "action_log seq {} is not strictly increasing after {prev_seq}",
                    entry.seq
                ),
            });
        }
        prev_seq = entry.seq;

        if entry.tick > kernel.clock {
            kernel.clock = entry.tick;
            kernel.approvals.expire_due(kernel.clock);
        }
        kernel.next_log_seq = kernel.next_log_seq.max(entry.seq.saturating_add(1));

        match &entry.outcome {
            ActionLogOutcome::Applied { .. } => {
                apply_committed_entry_no_persist(kernel, entry)?;
            }
            ActionLogOutcome::PendingApproval { approval_id } => {
                if entry.revision_before < kernel.revision
                    || entry.revision_after != entry.revision_before
                {
                    return Err(StoreError::RecoveryMismatch {
                        reason: format!(
                            "pending approval entry seq {} revision ({} -> {}) does not match kernel revision {}",
                            entry.seq, entry.revision_before, entry.revision_after, kernel.revision
                        ),
                    });
                }
                kernel.revision = entry.revision_after;
                restore_pending_approval_record(kernel, entry, *approval_id)?;
            }
            ActionLogOutcome::ApprovalDecided {
                approval_id,
                status,
                decided_by,
                reason,
                ..
            } => match status {
                ApprovalStatus::Approved => {
                    apply_committed_entry_no_persist(kernel, entry)?;
                    if kernel.approvals.get(*approval_id).is_some() {
                        let _ = kernel.approvals.finalize(
                            *approval_id,
                            ApprovalStatus::Approved,
                            decided_by.clone(),
                            reason.clone(),
                            entry.tick,
                            Some(entry.revision_after),
                        );
                    }
                    kernel.approvals.ensure_next_id_above(*approval_id);
                }
                ApprovalStatus::Rejected | ApprovalStatus::Cancelled => {
                    if entry.revision_before < kernel.revision
                        || entry.revision_after != entry.revision_before
                    {
                        return Err(StoreError::RecoveryMismatch {
                            reason: format!(
                                "approval decision seq {} revision ({} -> {}) does not match kernel revision {}",
                                entry.seq,
                                entry.revision_before,
                                entry.revision_after,
                                kernel.revision
                            ),
                        });
                    }
                    kernel.revision = entry.revision_after;
                    if kernel.approvals.get(*approval_id).is_some() {
                        let _ = kernel.approvals.finalize(
                            *approval_id,
                            *status,
                            decided_by.clone(),
                            reason.clone(),
                            entry.tick,
                            None,
                        );
                    }
                    kernel.approvals.ensure_next_id_above(*approval_id);
                }
                ApprovalStatus::Expired | ApprovalStatus::Pending => {
                    kernel.approvals.ensure_next_id_above(*approval_id);
                }
            },
            ActionLogOutcome::Rejected { .. } => {
                if entry.revision_before != kernel.revision
                    || entry.revision_after != kernel.revision
                {
                    return Err(StoreError::RecoveryMismatch {
                        reason: format!(
                            "rejected entry seq {} revision ({} -> {}) does not match kernel revision {}",
                            entry.seq, entry.revision_before, entry.revision_after, kernel.revision
                        ),
                    });
                }
            }
        }
    }
    Ok(())
}

fn apply_committed_entry_no_persist<A: KernelApp, St: KernelStore>(
    kernel: &mut AgentKernel<A, St>,
    entry: &ActionLogEntry,
) -> Result<(), StoreError> {
    if entry.revision_before < kernel.revision {
        return Err(StoreError::RecoveryMismatch {
            reason: format!(
                "committed entry seq {} expects revision {}, but kernel is at {}",
                entry.seq, entry.revision_before, kernel.revision
            ),
        });
    }
    let req = build_replay_request(entry, false);
    kernel
        .app
        .execute(&req)
        .map_err(|err| StoreError::RecoveryMismatch {
            reason: format!("replay execute failed at seq {}: {err}", entry.seq),
        })?;
    let next_tree =
        kernel
            .app
            .project_semantic_tree()
            .map_err(|err| StoreError::RecoveryMismatch {
                reason: format!("replay projection failed at seq {}: {err}", entry.seq),
            })?;
    let expected_next_rev = entry.revision_before.next();
    if expected_next_rev != entry.revision_after {
        return Err(StoreError::RecoveryMismatch {
            reason: format!(
                "committed entry seq {} has revision_after {}, expected {expected_next_rev}",
                entry.seq, entry.revision_after
            ),
        });
    }
    let patch = entry.patch.clone().unwrap_or_else(|| {
        compute_rfc6902_patch(
            &kernel.semantic_tree,
            &next_tree,
            entry.revision_before,
            expected_next_rev,
        )
    });
    kernel.semantic_tree = next_tree;
    kernel.revision = expected_next_rev;
    kernel.last_patch = Some(patch);
    Ok(())
}

fn restore_pending_approval_record<A: KernelApp, St: KernelStore>(
    kernel: &mut AgentKernel<A, St>,
    entry: &ActionLogEntry,
    approval_id: ApprovalId,
) -> Result<(), StoreError> {
    let descriptor = kernel
        .app
        .actions()
        .into_iter()
        .find(|d| d.name == entry.action)
        .ok_or_else(|| StoreError::RecoveryMismatch {
            reason: format!(
                "pending approval seq {} references unknown action `{}`",
                entry.seq, entry.action
            ),
        })?;
    let req = build_replay_request(entry, false);
    let expires_at = kernel.approval_expiry_for_tick(entry.tick);
    let impact_summary =
        AgentKernel::<A, St>::format_approval_impact_summary(&req, &descriptor, None);
    let record = ApprovalRecord {
        id: approval_id,
        request: req,
        risk: descriptor.risk,
        impact_summary,
        requested_at_revision: entry.revision_before,
        created_at: entry.tick,
        expires_at,
        status: ApprovalStatus::Pending,
        decided_by: None,
        decision_reason: None,
        decided_at: None,
        execution_revision: None,
    };
    kernel.approvals.insert_restored(record);
    Ok(())
}

fn build_replay_request(entry: &ActionLogEntry, with_expected_revision: bool) -> ActionRequest {
    let mut req = ActionRequest::new(
        entry.actor.clone(),
        entry.action.clone(),
        entry.params.clone(),
    );
    if with_expected_revision {
        req = req.with_expected_revision(entry.revision_before);
    }
    if let Some(target) = &entry.target {
        req = req.with_target(target.clone());
    }
    if let Some(trace) = &entry.trace {
        req = req.with_trace(trace.clone());
    }
    req
}
