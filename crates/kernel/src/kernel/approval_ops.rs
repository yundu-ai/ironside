use ironside_core::agent::{
    ActionError, ActionLogOutcome, ActionRequest, Actor, ActorKind, ApprovalDecision, ApprovalId,
    ApprovalStatus, LeaseConflictPolicy,
};

use crate::app::KernelApp;
use crate::store::KernelStore;
use crate::trace::{
    ApprovalDecideFinishContext, ApprovalDecideStartContext, ApprovalDecisionKind, TraceDiagnostic,
    action_error_code,
};

use super::{AgentKernel, ApprovalResolution};

impl<A: KernelApp, St: KernelStore> AgentKernel<A, St> {
    /// Decides a pending approval (`Approve`, `Reject`, or `Cancel`), preserving trace correlation
    /// and committing atomically via `KernelStore::commit_entry`.
    pub fn decide_approval(
        &mut self,
        id: ApprovalId,
        decided_by: Actor,
        decision: ApprovalDecision,
    ) -> Result<ApprovalResolution, ActionError> {
        self.leases.purge_expired(self.clock);
        self.approvals.expire_due(self.clock);

        let observer = self.trace_observer.clone();
        let rev_before = self.revision;
        let decision_kind = ApprovalDecisionKind::from_decision(&decision);
        let existing = self.approvals.get(id).cloned();

        let (origin_trace, parsed_origin_trace) =
            match existing.as_ref().and_then(|rec| rec.request.trace.as_ref()) {
                Some(raw) => {
                    let out = raw.normalize();
                    if let Some(obs) = observer.as_ref() {
                        for err in &out.diagnostics {
                            obs.on_invalid_trace(&TraceDiagnostic::from_error(*err));
                        }
                    }
                    (out.normalized, out.parsed_parent)
                }
                None => (None, None),
            };

        let span_token = observer.as_ref().and_then(|obs| {
            let start_ctx = ApprovalDecideStartContext {
                app: &self.metadata,
                approval_id: id,
                action: existing.as_ref().map(|r| r.request.action.as_str()),
                decided_by: &decided_by,
                decision: decision_kind,
                revision_before: rev_before,
                origin_trace: origin_trace.as_ref(),
                parsed_origin_trace,
            };
            obs.start_approval_decide_span(&start_ctx)
        });

        let effective_trace = span_token
            .as_ref()
            .and_then(|tok| tok.effective_trace.as_ref())
            .and_then(|t| t.normalize().normalized)
            .or(origin_trace);

        let mut patch_op_count: Option<usize> = None;
        let result = self.decide_approval_inner(
            id,
            &decided_by,
            decision,
            effective_trace,
            &mut patch_op_count,
        );

        if let (Some(obs), Some(token)) = (observer.as_ref(), span_token) {
            let (status, error_code) = match &result {
                Ok(res) => (Some(res.approval.status), None),
                Err(err) => (
                    self.approvals.get(id).map(|r| r.status),
                    Some(action_error_code(err)),
                ),
            };
            let finish_ctx = ApprovalDecideFinishContext {
                app: &self.metadata,
                approval_id: id,
                action: existing.as_ref().map(|r| r.request.action.as_str()),
                decided_by: &decided_by,
                decision: decision_kind,
                status,
                revision_before: rev_before,
                revision_after: self.revision,
                patch_op_count,
                error_code,
            };
            obs.finish_approval_decide_span(token, &finish_ctx);
        }

        result
    }

    fn decide_approval_inner(
        &mut self,
        id: ApprovalId,
        decided_by: &Actor,
        decision: ApprovalDecision,
        effective_trace: Option<ironside_core::agent::TraceContext>,
        patch_op_count: &mut Option<usize>,
    ) -> Result<ApprovalResolution, ActionError> {
        let mut snapshot = self.approvals.get_pending_mut(id)?.clone();
        snapshot.request.trace = effective_trace;

        // Security boundary: Approve/Reject require Human or System to prevent agent self-approval; Cancel also permits the original requester.
        let authorized_decider = match &decision {
            ApprovalDecision::Approve { .. } | ApprovalDecision::Reject { .. } => {
                matches!(decided_by.kind, ActorKind::Human | ActorKind::System)
            }
            ApprovalDecision::Cancel { .. } => {
                matches!(decided_by.kind, ActorKind::Human | ActorKind::System)
                    || decided_by == &snapshot.request.actor
            }
        };
        if !authorized_decider {
            return Err(ActionError::PermissionDenied {
                actor: decided_by.clone(),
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
                decided_by.clone(),
                reason,
            ),
            ApprovalDecision::Cancel { reason } => self.finalize_without_execution(
                id,
                &snapshot.request,
                ApprovalStatus::Cancelled,
                decided_by.clone(),
                reason,
            ),
            ApprovalDecision::Approve { reason } => {
                if snapshot.requested_at_revision != self.revision {
                    let stale_reason = format!(
                        "stale revision: requested at {}, current {}",
                        snapshot.requested_at_revision, self.revision
                    );
                    self.persist_non_mutating_entry(
                        &snapshot.request,
                        ActionLogOutcome::ApprovalDecided {
                            approval_id: id,
                            status: ApprovalStatus::Cancelled,
                            decided_by: decided_by.clone(),
                            reason: Some(stale_reason.clone()),
                            output: None,
                        },
                    )?;
                    let _ = self.approvals.finalize(
                        id,
                        ApprovalStatus::Cancelled,
                        decided_by.clone(),
                        Some(stale_reason),
                        self.clock,
                        None,
                    );
                    return Err(ActionError::ApprovalStale {
                        id,
                        requested_at: snapshot.requested_at_revision,
                        current: self.revision,
                    });
                }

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

                let decider_for_log = decided_by.clone();
                let reason_for_log = reason.clone();
                let (outcome, patch) =
                    self.commit_action_and_persist(&snapshot.request, |output| {
                        ActionLogOutcome::ApprovalDecided {
                            approval_id: id,
                            status: ApprovalStatus::Approved,
                            decided_by: decider_for_log,
                            reason: reason_for_log,
                            output: Some(output),
                        }
                    })?;
                *patch_op_count = Some(patch.operations.len());
                let record = self.approvals.finalize(
                    id,
                    ApprovalStatus::Approved,
                    decided_by.clone(),
                    reason,
                    self.clock,
                    Some(outcome.revision),
                )?;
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
        self.persist_non_mutating_entry(
            request,
            ActionLogOutcome::ApprovalDecided {
                approval_id: id,
                status,
                decided_by: decided_by.clone(),
                reason: Some(reason.clone()),
                output: None,
            },
        )?;
        let record =
            self.approvals
                .finalize(id, status, decided_by, Some(reason), self.clock, None)?;
        Ok(ApprovalResolution {
            approval: record,
            outcome: None,
        })
    }
}
