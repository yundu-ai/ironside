use ironside_core::agent::{
    ActionError, ActionLogOutcome, ActionRequest, Actor, ActorKind, ApprovalDecision, ApprovalId,
    ApprovalStatus, LeaseConflictPolicy,
};

use crate::app::KernelApp;
use crate::store::{EventStore, SnapshotStore};

use super::{AgentKernel, ApprovalResolution};

impl<A: KernelApp, E: EventStore, S: SnapshotStore> AgentKernel<A, E, S> {
    /// 裁决挂起的 `Approval` 单（批准执行、拒绝或取消）。
    pub fn decide_approval(
        &mut self,
        id: ApprovalId,
        decided_by: Actor,
        decision: ApprovalDecision,
    ) -> Result<ApprovalResolution, ActionError> {
        self.leases.purge_expired(self.clock);
        self.approvals.expire_due(self.clock);

        let snapshot = self.approvals.get_pending_mut(id)?.clone();

        // 安全边界校验：Approve / Reject 仅允许 Human 或 System 裁决，禁止 Agent / Plugin 自批；
        // Cancel 允许原发起主体、Human 或 System 执行。
        let authorized_decider = match &decision {
            ApprovalDecision::Approve { .. } | ApprovalDecision::Reject { .. } => {
                matches!(decided_by.kind, ActorKind::Human | ActorKind::System)
            }
            ApprovalDecision::Cancel { .. } => {
                matches!(decided_by.kind, ActorKind::Human | ActorKind::System)
                    || decided_by == snapshot.request.actor
            }
        };
        if !authorized_decider {
            return Err(ActionError::PermissionDenied {
                actor: decided_by,
                action: format!("approval.decide:{}", snapshot.request.action),
                reason: "only Human or System actors may approve or reject pending approvals"
                    .to_string(),
            });
        }

        match decision {
            ApprovalDecision::Reject { reason } => self.finalize_without_execution(
                id,
                &snapshot.request,
                ApprovalStatus::Rejected,
                decided_by,
                reason,
            ),
            ApprovalDecision::Cancel { reason } => self.finalize_without_execution(
                id,
                &snapshot.request,
                ApprovalStatus::Cancelled,
                decided_by,
                reason,
            ),
            ApprovalDecision::Approve { reason } => {
                // 防止基于过期上下文误执行：若状态版本已推进，作废该审批单并记入审计日志后返回过时错误
                if snapshot.requested_at_revision != self.revision {
                    let stale_reason = format!(
                        "stale revision: requested at {}, current {}",
                        snapshot.requested_at_revision, self.revision
                    );
                    let _ = self.approvals.finalize(
                        id,
                        ApprovalStatus::Cancelled,
                        decided_by.clone(),
                        Some(stale_reason.clone()),
                        self.clock,
                        None,
                    );
                    self.record_log(
                        &snapshot.request,
                        self.revision,
                        self.revision,
                        ActionLogOutcome::ApprovalDecided {
                            approval_id: id,
                            status: ApprovalStatus::Cancelled,
                            decided_by,
                            reason: Some(stale_reason),
                            output: None,
                        },
                        None,
                    );
                    return Err(ActionError::ApprovalStale {
                        id,
                        requested_at: snapshot.requested_at_revision,
                        current: self.revision,
                    });
                }

                // 复核是否仍存在活动 EditLease（统一覆盖显式 target、affected_targets 与无目标破坏性操作）
                if self.config.lease_conflict_policy == LeaseConflictPolicy::Reject
                    && let Some(conflict) =
                        self.find_lease_conflict(&snapshot.request, snapshot.risk)
                {
                    return Err(ActionError::LeaseConflict {
                        target: conflict.target,
                        held_by: conflict.holder,
                        expires_at: conflict.expires_at,
                    });
                }

                let rev_before = self.revision;
                let (outcome, patch) = self.commit_action(&snapshot.request)?;
                let record = self.approvals.finalize(
                    id,
                    ApprovalStatus::Approved,
                    decided_by.clone(),
                    reason.clone(),
                    self.clock,
                    Some(outcome.revision),
                )?;
                self.record_log(
                    &snapshot.request,
                    rev_before,
                    outcome.revision,
                    ActionLogOutcome::ApprovalDecided {
                        approval_id: id,
                        status: ApprovalStatus::Approved,
                        decided_by,
                        reason,
                        output: Some(outcome.output.clone()),
                    },
                    Some(patch),
                );
                Ok(ApprovalResolution {
                    approval: record,
                    outcome: Some(outcome),
                })
            }
        }
    }

    fn finalize_without_execution(
        &mut self,
        id: ApprovalId,
        request: &ActionRequest,
        status: ApprovalStatus,
        decided_by: Actor,
        reason: String,
    ) -> Result<ApprovalResolution, ActionError> {
        let record = self.approvals.finalize(
            id,
            status,
            decided_by.clone(),
            Some(reason.clone()),
            self.clock,
            None,
        )?;
        self.record_log(
            request,
            self.revision,
            self.revision,
            ActionLogOutcome::ApprovalDecided {
                approval_id: id,
                status,
                decided_by,
                reason: Some(reason),
                output: None,
            },
            None,
        );
        Ok(ApprovalResolution {
            approval: record,
            outcome: None,
        })
    }
}
