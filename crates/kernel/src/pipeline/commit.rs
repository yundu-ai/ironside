use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionLogEntry, ActionLogOutcome, ActionOutcome, ActionRequest,
    ActionRisk, ApprovalId, ApprovalRecord, CapabilityEffect, EditLease, HeadlessApprovalPolicy,
    LogicalTick, RevisionPatch,
};
use ironside_core::semantic::SemanticKey;
use serde_json::Value;

use crate::app::KernelApp;
use crate::observe::compute_rfc6902_patch;
use crate::store::{KernelStore, SnapshotRecord};

use super::AgentKernel;

impl<A: KernelApp, St: KernelStore> AgentKernel<A, St> {
    /// Reconstructs a `PendingApproval` during persisting NDJSON replay.
    pub(crate) fn replay_pending_approval(
        &mut self,
        request: &ActionRequest,
        expected_id: ApprovalId,
    ) -> Result<ApprovalRecord, ActionError> {
        self.leases.purge_expired(self.clock);
        self.approvals.expire_due(self.clock);

        let mut normalized_req = request.clone();
        normalized_req.trace = normalized_req
            .trace
            .take()
            .and_then(|t| t.normalize().normalized);

        let descriptor = self
            .app
            .actions()
            .into_iter()
            .find(|desc| desc.name == normalized_req.action)
            .ok_or_else(|| ActionError::UnknownAction {
                action: normalized_req.action.clone(),
            })?;

        if let Some(target) = &normalized_req.target
            && self.semantic_tree.get_by_key(target).is_none()
        {
            return Err(ActionError::TargetNotFound {
                target: target.clone(),
            });
        }
        self.app.validate_params(&normalized_req)?;

        let effect = self.config.policy.evaluate(
            &normalized_req.actor,
            &descriptor.name,
            descriptor.risk,
            normalized_req.target.as_ref(),
        );
        if effect == CapabilityEffect::Deny {
            return Err(ActionError::PermissionDenied {
                actor: normalized_req.actor.clone(),
                action: descriptor.name,
                reason: "blocked by Default-Deny capability policy".to_string(),
            });
        }

        if let Some(expected) = normalized_req.expected_revision
            && expected != self.revision
        {
            return Err(ActionError::RevisionConflict {
                expected,
                current: self.revision,
            });
        }

        let lease_reason = (effect != CapabilityEffect::RequireApproval)
            .then(|| "replayed lease-escalated approval".to_string());
        let pending = self
            .handle_approval_gate(&normalized_req, &descriptor, lease_reason)?
            .ok_or_else(|| ActionError::ExecutionFailed {
                reason: format!(
                    "replay expected pending approval `{expected_id}`, but headless policy auto-allowed `{}`",
                    normalized_req.action
                ),
            })?;
        if pending.id != expected_id {
            self.approvals.rollback_pending(pending.id);
            return Err(ActionError::ExecutionFailed {
                reason: format!(
                    "replay approval id mismatch: expected `{expected_id}`, got `{}`",
                    pending.id
                ),
            });
        }

        if let Err(err) = self.persist_non_mutating_entry(
            &normalized_req,
            ActionLogOutcome::PendingApproval {
                approval_id: pending.id,
            },
        ) {
            self.approvals.rollback_pending(pending.id);
            return Err(err);
        }
        Ok(pending)
    }

    pub(super) fn find_lease_conflict(
        &self,
        request: &ActionRequest,
        risk: ActionRisk,
    ) -> Option<EditLease> {
        if risk == ActionRisk::Read {
            return None;
        }
        let mut affected = self.app.affected_targets(request);
        if let Some(target) = &request.target
            && !affected.contains(target)
        {
            affected.push(target.clone());
        }
        affected
            .iter()
            .find_map(|key| {
                self.leases
                    .find_conflict(&request.actor, key, self.clock)
                    .cloned()
            })
            .or_else(|| {
                if affected.is_empty() && risk >= ActionRisk::Destructive {
                    self.leases
                        .active_leases(self.clock)
                        .into_iter()
                        .find(|lease| lease.holder != request.actor)
                        .cloned()
                } else {
                    None
                }
            })
    }

    pub(crate) fn approval_expiry_for_tick(&self, tick: LogicalTick) -> Option<LogicalTick> {
        if self.config.human_attached {
            self.config
                .default_approval_ttl_ticks
                .map(|ttl| tick.saturating_add(ttl.max(1)))
        } else {
            match &self.config.headless_approval_policy {
                HeadlessApprovalPolicy::PendingWithTimeout { ttl_ticks }
                | HeadlessApprovalPolicy::WhitelistOrTimeout { ttl_ticks, .. } => {
                    Some(tick.saturating_add((*ttl_ticks).max(1)))
                }
                HeadlessApprovalPolicy::ImmediateReject => self
                    .config
                    .default_approval_ttl_ticks
                    .map(|ttl| tick.saturating_add(ttl.max(1))),
            }
        }
    }

    pub(crate) fn format_approval_impact_summary(
        request: &ActionRequest,
        descriptor: &ActionDescriptor,
        lease_reason: Option<&str>,
    ) -> String {
        let target_label = request
            .target
            .as_ref()
            .map(SemanticKey::as_str)
            .unwrap_or("<app>");
        match lease_reason {
            Some(reason) => format!(
                "{} requests `{}` on `{target_label}` ({reason})",
                request.actor.id, descriptor.name
            ),
            None => format!(
                "{} requests {:?} action `{}` on `{target_label}`",
                request.actor.id, descriptor.risk, descriptor.name
            ),
        }
    }

    pub(super) fn handle_approval_gate(
        &mut self,
        request: &ActionRequest,
        descriptor: &ActionDescriptor,
        lease_reason: Option<String>,
    ) -> Result<Option<ApprovalRecord>, ActionError> {
        if !self.config.human_attached {
            match &self.config.headless_approval_policy {
                HeadlessApprovalPolicy::ImmediateReject => {
                    return Err(ActionError::PermissionDenied {
                        actor: request.actor.clone(),
                        action: descriptor.name.clone(),
                        reason: "approval required in headless mode with ImmediateReject policy"
                            .to_string(),
                    });
                }
                HeadlessApprovalPolicy::WhitelistOrTimeout {
                    whitelisted_actions,
                    ..
                } => {
                    if lease_reason.is_none()
                        && whitelisted_actions
                            .iter()
                            .any(|allowed| allowed == &descriptor.name)
                    {
                        return Ok(None);
                    }
                }
                HeadlessApprovalPolicy::PendingWithTimeout { .. } => {}
            }
        }

        let expires_at = self.approval_expiry_for_tick(self.clock);
        let impact_summary =
            Self::format_approval_impact_summary(request, descriptor, lease_reason.as_deref());

        Ok(Some(self.approvals.create(
            request.clone(),
            descriptor.risk,
            impact_summary,
            self.revision,
            self.clock,
            expires_at,
        )))
    }

    /// Executes `app.execute`, projects the new semantic tree, computes RFC 6902 patch,
    /// atomically commits log + snapshot + metadata to `store`, and only then advances memory state.
    pub(super) fn commit_action_and_persist(
        &mut self,
        request: &ActionRequest,
        build_outcome: impl FnOnce(Value) -> ActionLogOutcome,
    ) -> Result<(ActionOutcome, RevisionPatch), ActionError> {
        let output = self.app.execute(request)?;
        let next_tree =
            self.app
                .project_semantic_tree()
                .map_err(|err| ActionError::InvalidSemanticTree {
                    reason: err.to_string(),
                })?;
        let app_state = match self.state_snapshot_capture {
            Some(capture) => {
                Some(
                    capture(&self.app).map_err(|reason| ActionError::StorageFailed {
                        reason: format!("failed to capture app state snapshot: {reason}"),
                    })?,
                )
            }
            None => None,
        };
        let next_revision = self.revision.next();
        let patch = compute_rfc6902_patch(
            &self.semantic_tree,
            &next_tree,
            self.revision,
            next_revision,
        );
        let seq = self.next_log_seq;
        let entry = ActionLogEntry {
            seq,
            revision_before: self.revision,
            revision_after: next_revision,
            tick: self.clock,
            actor: request.actor.clone(),
            action: request.action.clone(),
            target: request.target.clone(),
            params: request.params.clone(),
            outcome: build_outcome(output.clone()),
            trace: request.trace.clone(),
            patch: Some(patch.clone()),
        };
        let meta = self.build_store_metadata(next_revision, seq.saturating_add(1));
        let snapshot = SnapshotRecord {
            revision: next_revision,
            semantic_tree: next_tree.clone(),
            app_state,
            created_at_seq: seq,
        };

        self.store
            .commit_entry(entry, &meta, Some(snapshot))
            .map_err(|err| ActionError::StorageFailed {
                reason: err.to_string(),
            })?;

        self.semantic_tree = next_tree;
        self.revision = next_revision;
        self.last_patch = Some(patch.clone());
        self.next_log_seq = seq.saturating_add(1);

        Ok((
            ActionOutcome {
                revision: next_revision,
                output,
            },
            patch,
        ))
    }

    /// Executes a non-audited `Action`, projects the new semantic tree, computes the RFC 6902
    /// patch, and advances in-memory `Revision` without writing to `ActionLog`.
    pub(super) fn commit_action_without_audit(
        &mut self,
        request: &ActionRequest,
    ) -> Result<(ActionOutcome, RevisionPatch), ActionError> {
        let output = self.app.execute(request)?;
        let next_tree =
            self.app
                .project_semantic_tree()
                .map_err(|err| ActionError::InvalidSemanticTree {
                    reason: err.to_string(),
                })?;
        let next_revision = self.revision.next();
        let patch = compute_rfc6902_patch(
            &self.semantic_tree,
            &next_tree,
            self.revision,
            next_revision,
        );

        self.semantic_tree = next_tree;
        self.revision = next_revision;
        self.last_patch = Some(patch.clone());

        Ok((
            ActionOutcome {
                revision: next_revision,
                output,
            },
            patch,
        ))
    }

    pub(super) fn persist_non_mutating_entry(
        &mut self,
        request: &ActionRequest,
        outcome: ActionLogOutcome,
    ) -> Result<(), ActionError> {
        let seq = self.next_log_seq;
        let entry = ActionLogEntry {
            seq,
            revision_before: self.revision,
            revision_after: self.revision,
            tick: self.clock,
            actor: request.actor.clone(),
            action: request.action.clone(),
            target: request.target.clone(),
            params: request.params.clone(),
            outcome,
            trace: request.trace.clone(),
            patch: None,
        };
        let meta = self.build_store_metadata(self.revision, seq.saturating_add(1));
        self.store
            .commit_entry(entry, &meta, None)
            .map_err(|err| ActionError::StorageFailed {
                reason: err.to_string(),
            })?;
        self.next_log_seq = seq.saturating_add(1);
        Ok(())
    }
}
