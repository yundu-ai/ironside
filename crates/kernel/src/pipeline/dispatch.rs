use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionLogOutcome, ActionRequest, ActionRisk, ApprovalId,
    CapabilityEffect, DispatchOutcome, LeaseConflictPolicy,
};

use crate::app::KernelApp;
use crate::store::KernelStore;
use crate::trace::{
    ActionFinishContext, ActionFinishOutcome, ActionStage, ActionStageOutcome, ActionStartContext,
    KernelTraceObserver, KernelTraceSpanToken, ParamsMetadata, TraceDiagnostic, action_error_code,
};

use super::AgentKernel;

#[derive(Default)]
struct DispatchTraceState {
    risk: Option<ActionRisk>,
    capability_effect: Option<CapabilityEffect>,
    lease_conflict: bool,
    lease_escalated: bool,
    approval_id: Option<ApprovalId>,
    patch_op_count: Option<usize>,
}

#[cfg(all(feature = "debug", debug_assertions))]
struct DebugTraceIdGuard {
    previous: Option<String>,
}

#[cfg(all(feature = "debug", debug_assertions))]
impl DebugTraceIdGuard {
    fn enter(trace_id: Option<String>) -> Self {
        let previous = ironside_debug::current_trace_id();
        if trace_id.is_some() {
            ironside_debug::set_trace_id(trace_id);
        }
        Self { previous }
    }
}

#[cfg(all(feature = "debug", debug_assertions))]
impl Drop for DebugTraceIdGuard {
    fn drop(&mut self) {
        ironside_debug::set_trace_id(self.previous.take());
    }
}

impl<A: KernelApp, St: KernelStore> AgentKernel<A, St> {
    /// Fixed 6-step single-writer deterministic pipeline; every applied, pending, or rejected
    /// request is normalized for W3C Trace Context and atomically recorded in `ActionLog`.
    pub fn dispatch(&mut self, mut request: ActionRequest) -> Result<DispatchOutcome, ActionError> {
        self.leases.purge_expired(self.clock);
        self.approvals.expire_due(self.clock);

        let observer = self.trace_observer.clone();
        let rev_before = self.revision;

        // Enforce W3C Trace Context Level 1 normalization at kernel entry so invalid inputs
        // never block business execution and never pollute ActionLog.
        let (normalized_trace, parsed_parent) = match request.trace.take() {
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
        request.trace = normalized_trace;

        let descriptor = self
            .app
            .actions()
            .into_iter()
            .find(|desc| desc.name == request.action);

        let mut trace_state = DispatchTraceState {
            risk: descriptor.as_ref().map(|d| d.risk),
            ..DispatchTraceState::default()
        };

        let span_token = observer.as_ref().and_then(|obs| {
            let start_ctx = ActionStartContext {
                app: &self.metadata,
                action: &request.action,
                risk: trace_state.risk,
                actor: &request.actor,
                target: request.target.as_ref(),
                expected_revision: request.expected_revision,
                revision_before: rev_before,
                params: ParamsMetadata::from_value(&request.params),
                parent_trace: request.trace.as_ref(),
                parsed_parent,
            };
            obs.start_action_span(&start_ctx)
        });

        let mut effective_parsed_parent = parsed_parent;
        if let Some(eff_trace) = span_token
            .as_ref()
            .and_then(|tok| tok.effective_trace.as_ref())
        {
            let norm = eff_trace.normalize();
            if let Some(canon) = norm.normalized {
                request.trace = Some(canon);
                effective_parsed_parent = norm.parsed_parent;
            }
        }
        #[cfg(not(all(feature = "debug", debug_assertions)))]
        let _ = effective_parsed_parent;

        // Propagate normalized W3C trace_id before entering the RAII span so the span drops
        // first while trace_id is still active, then the previous trace_id is restored.
        #[cfg(all(feature = "debug", debug_assertions))]
        let _debug_trace_guard =
            DebugTraceIdGuard::enter(effective_parsed_parent.map(|p| p.trace_id_hex()));
        #[cfg(feature = "debug")]
        let _debug_span = ironside_debug::debug_span!(
            ironside_debug::DebugLayer::Kernel,
            ironside_debug::DebugEventKind::KernelAction,
            "kernel.action.dispatch",
            format!("actor={} rev={}", request.actor.id, self.revision.value());
            "action.name" => request.action.as_str(),
            "actor.id" => request.actor.id.as_str(),
            "kernel.revision" => self.revision.value(),
        );

        let should_audit = descriptor.as_ref().is_none_or(|d| d.audit);
        let mut result = self.dispatch_inner(
            &request,
            descriptor,
            observer.as_deref(),
            span_token.as_ref(),
            &mut trace_state,
        );

        if should_audit
            && let Err(err) = &result
            && !matches!(err, ActionError::StorageFailed { .. })
            && let Err(store_err) = self.persist_non_mutating_entry(
                &request,
                ActionLogOutcome::Rejected { error: err.clone() },
            )
        {
            result = Err(store_err);
        }

        if let (Some(obs), Some(token)) = (observer.as_ref(), span_token) {
            let (finish_outcome, error_code) = match &result {
                Ok(DispatchOutcome::Applied(_)) => (ActionFinishOutcome::Applied, None),
                Ok(DispatchOutcome::PendingApproval(_)) => {
                    (ActionFinishOutcome::PendingApproval, None)
                }
                Err(err) => (ActionFinishOutcome::Rejected, Some(action_error_code(err))),
            };
            let finish_ctx = ActionFinishContext {
                app: &self.metadata,
                action: &request.action,
                risk: trace_state.risk,
                actor: &request.actor,
                target: request.target.as_ref(),
                expected_revision: request.expected_revision,
                revision_before: rev_before,
                revision_after: self.revision,
                outcome: finish_outcome,
                capability_effect: trace_state.capability_effect,
                lease_conflict: trace_state.lease_conflict,
                lease_escalated: trace_state.lease_escalated,
                approval_id: trace_state.approval_id,
                patch_op_count: trace_state.patch_op_count,
                error_code,
            };
            obs.finish_action_span(token, &finish_ctx);
        }

        result
    }

    fn dispatch_inner(
        &mut self,
        request: &ActionRequest,
        descriptor: Option<ActionDescriptor>,
        observer: Option<&dyn KernelTraceObserver>,
        token: Option<&KernelTraceSpanToken>,
        trace_state: &mut DispatchTraceState,
    ) -> Result<DispatchOutcome, ActionError> {
        let descriptor = match self.validate_stage(request, descriptor) {
            Ok(desc) => {
                emit_stage(
                    observer,
                    token,
                    ActionStage::Validate,
                    ActionStageOutcome::status("ok"),
                );
                desc
            }
            Err(err) => {
                emit_rejected(observer, token, ActionStage::Validate, &err);
                return Err(err);
            }
        };

        let effect = self.config.policy.evaluate(
            &request.actor,
            &descriptor.name,
            descriptor.risk,
            request.target.as_ref(),
        );
        trace_state.capability_effect = Some(effect);
        if effect == CapabilityEffect::Deny {
            let err = ActionError::PermissionDenied {
                actor: request.actor.clone(),
                action: descriptor.name,
                reason: "blocked by Default-Deny capability policy".to_string(),
            };
            emit_stage(
                observer,
                token,
                ActionStage::Capability,
                ActionStageOutcome {
                    capability_effect: Some(effect),
                    error_code: Some(action_error_code(&err)),
                    ..ActionStageOutcome::status("rejected")
                },
            );
            return Err(err);
        }
        emit_stage(
            observer,
            token,
            ActionStage::Capability,
            ActionStageOutcome {
                capability_effect: Some(effect),
                ..ActionStageOutcome::status("ok")
            },
        );

        match request.expected_revision {
            Some(expected) if expected != self.revision => {
                let err = ActionError::RevisionConflict {
                    expected,
                    current: self.revision,
                };
                emit_stage(
                    observer,
                    token,
                    ActionStage::Concurrency,
                    ActionStageOutcome {
                        expected_revision: Some(expected),
                        revision_before: Some(self.revision),
                        error_code: Some(action_error_code(&err)),
                        ..ActionStageOutcome::status("conflict")
                    },
                );
                return Err(err);
            }
            Some(expected) => emit_stage(
                observer,
                token,
                ActionStage::Concurrency,
                ActionStageOutcome {
                    expected_revision: Some(expected),
                    revision_before: Some(self.revision),
                    ..ActionStageOutcome::status("ok")
                },
            ),
            None => emit_stage(
                observer,
                token,
                ActionStage::Concurrency,
                ActionStageOutcome {
                    revision_before: Some(self.revision),
                    ..ActionStageOutcome::status("skipped")
                },
            ),
        }

        let mut lease_escalation_reason: Option<String> = None;
        if let Some(conflict) = self.find_lease_conflict(request, descriptor.risk) {
            trace_state.lease_conflict = true;
            match self.config.lease_conflict_policy {
                LeaseConflictPolicy::Reject => {
                    let err = ActionError::LeaseConflict {
                        target: conflict.target,
                        held_by: conflict.holder,
                        expires_at: conflict.expires_at,
                    };
                    emit_stage(
                        observer,
                        token,
                        ActionStage::EditLease,
                        ActionStageOutcome {
                            lease_conflict: Some(true),
                            error_code: Some(action_error_code(&err)),
                            ..ActionStageOutcome::status("rejected")
                        },
                    );
                    return Err(err);
                }
                LeaseConflictPolicy::EscalateToApproval => {
                    trace_state.lease_escalated = true;
                    lease_escalation_reason = Some(format!(
                        "conflicts with active edit lease on `{}` held by `{}`",
                        conflict.target, conflict.holder.id
                    ));
                    emit_stage(
                        observer,
                        token,
                        ActionStage::EditLease,
                        ActionStageOutcome {
                            lease_conflict: Some(true),
                            ..ActionStageOutcome::status("escalated")
                        },
                    );
                }
            }
        } else {
            emit_stage(
                observer,
                token,
                ActionStage::EditLease,
                ActionStageOutcome {
                    lease_conflict: Some(false),
                    ..ActionStageOutcome::status("ok")
                },
            );
        }

        if effect == CapabilityEffect::RequireApproval || lease_escalation_reason.is_some() {
            if !descriptor.audit {
                let err = ActionError::PermissionDenied {
                    actor: request.actor.clone(),
                    action: descriptor.name,
                    reason: "non-audited action cannot require approval".to_string(),
                };
                emit_rejected(observer, token, ActionStage::ApprovalGate, &err);
                return Err(err);
            }
            match self.handle_approval_gate(request, &descriptor, lease_escalation_reason) {
                Ok(Some(pending)) => {
                    if let Err(err) = self.persist_non_mutating_entry(
                        request,
                        ActionLogOutcome::PendingApproval {
                            approval_id: pending.id,
                        },
                    ) {
                        self.approvals.rollback_pending(pending.id);
                        emit_rejected(observer, token, ActionStage::ApprovalGate, &err);
                        return Err(err);
                    }
                    trace_state.approval_id = Some(pending.id);
                    emit_stage(
                        observer,
                        token,
                        ActionStage::ApprovalGate,
                        ActionStageOutcome {
                            approval_id: Some(pending.id),
                            ..ActionStageOutcome::status("pending")
                        },
                    );
                    return Ok(DispatchOutcome::PendingApproval(Box::new(pending)));
                }
                Ok(None) => emit_stage(
                    observer,
                    token,
                    ActionStage::ApprovalGate,
                    ActionStageOutcome::status("whitelisted"),
                ),
                Err(err) => {
                    emit_rejected(observer, token, ActionStage::ApprovalGate, &err);
                    return Err(err);
                }
            }
        } else {
            emit_stage(
                observer,
                token,
                ActionStage::ApprovalGate,
                ActionStageOutcome::status("skipped"),
            );
        }

        let rev_before = self.revision;
        let commit_result = if descriptor.audit {
            self.commit_action_and_persist(request, |output| ActionLogOutcome::Applied { output })
        } else {
            self.commit_action_without_audit(request)
        };
        match commit_result {
            Ok((outcome, patch)) => {
                trace_state.patch_op_count = Some(patch.operations.len());
                emit_stage(
                    observer,
                    token,
                    ActionStage::Commit,
                    ActionStageOutcome {
                        revision_before: Some(rev_before),
                        revision_after: Some(outcome.revision),
                        patch_op_count: Some(patch.operations.len()),
                        ..ActionStageOutcome::status("ok")
                    },
                );
                Ok(DispatchOutcome::Applied(outcome))
            }
            Err(err) => {
                emit_stage(
                    observer,
                    token,
                    ActionStage::Commit,
                    ActionStageOutcome {
                        revision_before: Some(rev_before),
                        revision_after: Some(self.revision),
                        error_code: Some(action_error_code(&err)),
                        ..ActionStageOutcome::status("rejected")
                    },
                );
                Err(err)
            }
        }
    }

    fn validate_stage(
        &self,
        request: &ActionRequest,
        descriptor: Option<ActionDescriptor>,
    ) -> Result<ActionDescriptor, ActionError> {
        let descriptor = descriptor.ok_or_else(|| ActionError::UnknownAction {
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
        Ok(descriptor)
    }
}

fn emit_stage(
    observer: Option<&dyn KernelTraceObserver>,
    token: Option<&KernelTraceSpanToken>,
    stage: ActionStage,
    outcome: ActionStageOutcome,
) {
    if let (Some(obs), Some(tok)) = (observer, token) {
        obs.on_action_stage(tok, stage, &outcome);
    }
}

fn emit_rejected(
    observer: Option<&dyn KernelTraceObserver>,
    token: Option<&KernelTraceSpanToken>,
    stage: ActionStage,
    err: &ActionError,
) {
    emit_stage(
        observer,
        token,
        stage,
        ActionStageOutcome {
            error_code: Some(action_error_code(err)),
            ..ActionStageOutcome::status("rejected")
        },
    );
}
