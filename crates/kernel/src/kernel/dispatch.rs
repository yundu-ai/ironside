use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionLogEntry, ActionLogOutcome, ActionOutcome, ActionRequest,
    ActionRisk, ApprovalId, ApprovalRecord, CapabilityEffect, DispatchOutcome, EditLease,
    HeadlessApprovalPolicy, LeaseConflictPolicy, Revision, RevisionPatch,
};
use ironside_core::semantic::SemanticKey;

use crate::app::KernelApp;
use crate::observe::compute_rfc6902_patch;
use crate::store::{EventStore, SnapshotStore};

use super::AgentKernel;

impl<A: KernelApp, E: EventStore, S: SnapshotStore> AgentKernel<A, E, S> {
    /// 固定 6 步单写者确定性管线，所有成功、挂起与拒绝均记入 `ActionLog`。
    pub fn dispatch(&mut self, request: ActionRequest) -> Result<DispatchOutcome, ActionError> {
        self.leases.purge_expired(self.clock);
        self.approvals.expire_due(self.clock);

        match self.dispatch_inner(&request) {
            Ok(outcome) => Ok(outcome),
            Err(err) => {
                self.record_log(
                    &request,
                    self.revision,
                    self.revision,
                    ActionLogOutcome::Rejected { error: err.clone() },
                    None,
                );
                Err(err)
            }
        }
    }

    fn dispatch_inner(&mut self, request: &ActionRequest) -> Result<DispatchOutcome, ActionError> {
        // 1. 动作目录、目标存在性与前置参数校验
        let descriptor = self
            .app
            .actions()
            .into_iter()
            .find(|desc| desc.name == request.action)
            .ok_or_else(|| ActionError::UnknownAction {
                action: request.action.clone(),
            })?;

        if let Some(target) = &request.target
            && self.semantic_tree.get_by_key(target).is_none()
        {
            return Err(ActionError::TargetNotFound {
                target: target.clone(),
            });
        }
        self.app.validate_params(request)?;

        // 2. 统一 Capability 权限拦截（先挡掉未授权动作，防止越权探测并发版本或活动 EditLease）
        let effect = self.config.policy.evaluate(
            &request.actor,
            &descriptor.name,
            descriptor.risk,
            request.target.as_ref(),
        );
        if effect == CapabilityEffect::Deny {
            return Err(ActionError::PermissionDenied {
                actor: request.actor.clone(),
                action: descriptor.name,
                reason: "blocked by Default-Deny capability policy".to_string(),
            });
        }

        // 3. 乐观并发检查
        if let Some(expected) = request.expected_revision
            && expected != self.revision
        {
            return Err(ActionError::RevisionConflict {
                expected,
                current: self.revision,
            });
        }

        // 4. EditLease 冲突检查（覆盖显式 target、应用推导的受影响节点以及无目标破坏性操作）
        let mut lease_escalation_reason: Option<String> = None;
        if let Some(conflict) = self.find_lease_conflict(request, descriptor.risk) {
            match self.config.lease_conflict_policy {
                LeaseConflictPolicy::Reject => {
                    return Err(ActionError::LeaseConflict {
                        target: conflict.target,
                        held_by: conflict.holder,
                        expires_at: conflict.expires_at,
                    });
                }
                LeaseConflictPolicy::EscalateToApproval => {
                    lease_escalation_reason = Some(format!(
                        "conflicts with active edit lease on `{}` held by `{}`",
                        conflict.target, conflict.holder.id
                    ));
                }
            }
        }

        // 5. 按需挂起原生 Approval（或应用无头审批策略）
        if effect == CapabilityEffect::RequireApproval || lease_escalation_reason.is_some() {
            if let Some(pending) =
                self.handle_approval_gate(request, &descriptor, lease_escalation_reason)?
            {
                self.record_log(
                    request,
                    self.revision,
                    self.revision,
                    ActionLogOutcome::PendingApproval {
                        approval_id: pending.id,
                    },
                    None,
                );
                return Ok(DispatchOutcome::PendingApproval(Box::new(pending)));
            }
        }

        // 6. 单写者提交、计算 RFC 6902 补丁并递增 Revision
        let rev_before = self.revision;
        let (outcome, patch) = self.commit_action(request)?;
        self.record_log(
            request,
            rev_before,
            outcome.revision,
            ActionLogOutcome::Applied {
                output: outcome.output.clone(),
            },
            Some(patch),
        );
        Ok(DispatchOutcome::Applied(outcome))
    }

    /// 在确定性重放期间复原原始日志中的 `PendingApproval` 记录（覆盖策略拦截与临时 `EditLease` 升级）。
    pub(crate) fn replay_pending_approval(
        &mut self,
        request: &ActionRequest,
        expected_id: ApprovalId,
    ) -> Result<ApprovalRecord, ActionError> {
        self.leases.purge_expired(self.clock);
        self.approvals.expire_due(self.clock);

        let descriptor = self
            .app
            .actions()
            .into_iter()
            .find(|desc| desc.name == request.action)
            .ok_or_else(|| ActionError::UnknownAction {
                action: request.action.clone(),
            })?;

        if let Some(target) = &request.target
            && self.semantic_tree.get_by_key(target).is_none()
        {
            return Err(ActionError::TargetNotFound {
                target: target.clone(),
            });
        }
        self.app.validate_params(request)?;

        let effect = self.config.policy.evaluate(
            &request.actor,
            &descriptor.name,
            descriptor.risk,
            request.target.as_ref(),
        );
        if effect == CapabilityEffect::Deny {
            return Err(ActionError::PermissionDenied {
                actor: request.actor.clone(),
                action: descriptor.name,
                reason: "blocked by Default-Deny capability policy".to_string(),
            });
        }

        if let Some(expected) = request.expected_revision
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
            .handle_approval_gate(request, &descriptor, lease_reason)?
            .ok_or_else(|| ActionError::ExecutionFailed {
                reason: format!(
                    "replay expected pending approval `{expected_id}`, but headless policy auto-allowed `{}`",
                    request.action
                ),
            })?;
        if pending.id != expected_id {
            return Err(ActionError::ExecutionFailed {
                reason: format!(
                    "replay approval id mismatch: expected `{expected_id}`, got `{}`",
                    pending.id
                ),
            });
        }

        self.record_log(
            request,
            self.revision,
            self.revision,
            ActionLogOutcome::PendingApproval {
                approval_id: pending.id,
            },
            None,
        );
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

    fn handle_approval_gate(
        &mut self,
        request: &ActionRequest,
        descriptor: &ActionDescriptor,
        lease_reason: Option<String>,
    ) -> Result<Option<ApprovalRecord>, ActionError> {
        let expires_at = if self.config.human_attached {
            self.config
                .default_approval_ttl_ticks
                .map(|ttl| self.clock.saturating_add(ttl.max(1)))
        } else {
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
                    ttl_ticks,
                } => {
                    if lease_reason.is_none()
                        && whitelisted_actions
                            .iter()
                            .any(|allowed| allowed == &descriptor.name)
                    {
                        return Ok(None);
                    }
                    Some(self.clock.saturating_add((*ttl_ticks).max(1)))
                }
                HeadlessApprovalPolicy::PendingWithTimeout { ttl_ticks } => {
                    Some(self.clock.saturating_add((*ttl_ticks).max(1)))
                }
            }
        };

        let target_label = request
            .target
            .as_ref()
            .map(SemanticKey::as_str)
            .unwrap_or("<app>");
        let impact_summary = match lease_reason {
            Some(reason) => format!(
                "{} requests `{}` on `{target_label}` ({reason})",
                request.actor.id, descriptor.name
            ),
            None => format!(
                "{} requests {:?} action `{}` on `{target_label}`",
                request.actor.id, descriptor.risk, descriptor.name
            ),
        };

        Ok(Some(self.approvals.create(
            request.clone(),
            descriptor.risk,
            impact_summary,
            self.revision,
            self.clock,
            expires_at,
        )))
    }

    pub(super) fn commit_action(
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
        self.semantic_tree = next_tree.clone();
        self.revision = next_revision;
        self.last_patch = Some(patch.clone());
        self.snapshot_store.save_snapshot(next_revision, next_tree);
        Ok((
            ActionOutcome {
                revision: next_revision,
                output,
            },
            patch,
        ))
    }

    pub(super) fn record_log(
        &mut self,
        request: &ActionRequest,
        revision_before: Revision,
        revision_after: Revision,
        outcome: ActionLogOutcome,
        patch: Option<RevisionPatch>,
    ) {
        let seq = self.next_log_seq;
        self.next_log_seq += 1;
        self.event_store.append(ActionLogEntry {
            seq,
            revision_before,
            revision_after,
            tick: self.clock,
            actor: request.actor.clone(),
            action: request.action.clone(),
            target: request.target.clone(),
            params: request.params.clone(),
            outcome,
            trace: request.trace.clone(),
            patch,
        });
    }
}
