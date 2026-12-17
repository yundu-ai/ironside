use std::sync::Arc;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionLogEntry, ActionRequest, ActionRisk, Actor,
    ApprovalDecision, ApprovalId, ApprovalRecord, CapabilityEffect, CatchUpResponse,
    DispatchOutcome, EditLease, Revision, SemanticSubtree, SemanticSummary, SubtreeQuery,
};
use ironside_core::semantic::SemanticKey;

use crate::app::KernelApp;
use crate::kernel::{AgentKernel, ApprovalResolution, ClockAdvanceReport};
use crate::store::{CompactionPolicy, CompactionReport, KernelStore, StoreError};

use super::{KernelChangeEvent, KernelSnapshot, ResponseSlot};

pub(super) enum KernelCommand {
    Snapshot(Arc<ResponseSlot<KernelSnapshot>>),
    Actions(Option<Actor>, Arc<ResponseSlot<Vec<ActionDescriptor>>>),
    Approvals(Arc<ResponseSlot<Vec<ApprovalRecord>>>),
    EvaluateCapability {
        actor: Actor,
        action: String,
        risk: ActionRisk,
        target: Option<SemanticKey>,
        reply: Arc<ResponseSlot<CapabilityEffect>>,
    },
    ObserveSummary(Option<usize>, Arc<ResponseSlot<SemanticSummary>>),
    QuerySubtree(
        SubtreeQuery,
        Arc<ResponseSlot<Result<SemanticSubtree, ActionError>>>,
    ),
    Dispatch(
        ActionRequest,
        Arc<ResponseSlot<Result<DispatchOutcome, ActionError>>>,
    ),
    DecideApproval(
        ApprovalId,
        Actor,
        ApprovalDecision,
        Arc<ResponseSlot<Result<ApprovalResolution, ActionError>>>,
    ),
    AcquireLease(
        SemanticKey,
        Actor,
        u64,
        Arc<ResponseSlot<Result<EditLease, ActionError>>>,
    ),
    ReleaseLease(SemanticKey, Actor, Arc<ResponseSlot<bool>>),
    CatchUp(
        Revision,
        Arc<ResponseSlot<Result<CatchUpResponse, StoreError>>>,
    ),
    AdvanceClock(u64, Arc<ResponseSlot<ClockAdvanceReport>>),
    SetHumanAttached(bool, Arc<ResponseSlot<()>>),
    ActionLog(Arc<ResponseSlot<Result<Vec<ActionLogEntry>, StoreError>>>),
    ExportNdjson(Arc<ResponseSlot<Result<String, StoreError>>>),
    CompactLog(
        CompactionPolicy,
        Arc<ResponseSlot<Result<CompactionReport, StoreError>>>,
    ),
}

pub(super) trait LocalCommandRunner: Send {
    fn run(&mut self, cmd: KernelCommand) -> Option<KernelChangeEvent>;
}

pub(super) struct LocalKernelRunner<A: KernelApp, St: KernelStore> {
    pub(super) kernel: AgentKernel<A, St>,
}

impl<A, St> LocalCommandRunner for LocalKernelRunner<A, St>
where
    A: KernelApp + Send,
    St: KernelStore + Send,
{
    fn run(&mut self, cmd: KernelCommand) -> Option<KernelChangeEvent> {
        let mut pending_event = None;
        handle_command(&mut self.kernel, cmd, |event| {
            pending_event = Some(event);
        });
        pending_event
    }
}

pub(super) fn handle_command<A: KernelApp, St: KernelStore, F: FnOnce(KernelChangeEvent)>(
    kernel: &mut AgentKernel<A, St>,
    cmd: KernelCommand,
    on_changed: F,
) {
    let prev_rev = kernel.revision();
    let prev_pending = kernel.pending_approvals().len();

    match cmd {
        KernelCommand::Snapshot(reply) => reply.complete(KernelSnapshot {
            metadata: kernel.metadata().clone(),
            revision: kernel.revision(),
            semantic_tree: kernel.semantic_tree().clone(),
            pending_approvals: kernel.pending_approvals().into_iter().cloned().collect(),
            active_leases: kernel.active_leases().into_iter().cloned().collect(),
        }),
        KernelCommand::Actions(actor, reply) => reply.complete(match actor {
            Some(a) => kernel.authorized_actions_for(&a),
            None => kernel.actions(),
        }),
        KernelCommand::Approvals(reply) => {
            reply.complete(kernel.approvals().into_iter().cloned().collect());
        }
        KernelCommand::EvaluateCapability {
            actor,
            action,
            risk,
            target,
            reply,
        } => {
            reply.complete(
                kernel
                    .policy()
                    .evaluate(&actor, &action, risk, target.as_ref()),
            );
        }
        KernelCommand::ObserveSummary(threshold, reply) => reply.complete(match threshold {
            Some(t) => kernel.observe_summary_with_threshold(t),
            None => kernel.observe_summary(),
        }),
        KernelCommand::QuerySubtree(query, reply) => reply.complete(kernel.query_subtree(&query)),
        KernelCommand::Dispatch(request, reply) => {
            let result = kernel.dispatch(request);
            if let Some(event) = build_change_event(kernel, prev_rev, prev_pending) {
                on_changed(event);
            }
            reply.complete(result);
        }
        KernelCommand::DecideApproval(id, decided_by, decision, reply) => {
            let result = kernel.decide_approval(id, decided_by, decision);
            if let Some(event) = build_change_event(kernel, prev_rev, prev_pending) {
                on_changed(event);
            }
            reply.complete(result);
        }
        KernelCommand::AcquireLease(target, holder, ttl, reply) => {
            reply.complete(kernel.acquire_edit_lease(target, holder, ttl));
        }
        KernelCommand::ReleaseLease(target, holder, reply) => {
            reply.complete(kernel.release_edit_lease(&target, &holder));
        }
        KernelCommand::CatchUp(rev, reply) => reply.complete(kernel.catch_up_since(rev)),
        KernelCommand::AdvanceClock(delta, reply) => {
            let report = kernel.advance_clock(delta);
            if let Some(event) = build_change_event(kernel, prev_rev, prev_pending) {
                on_changed(event);
            }
            reply.complete(report);
        }
        KernelCommand::SetHumanAttached(attached, reply) => {
            kernel.set_human_attached(attached);
            reply.complete(());
        }
        KernelCommand::ActionLog(reply) => reply.complete(kernel.action_log()),
        KernelCommand::ExportNdjson(reply) => reply.complete(kernel.export_action_log_ndjson()),
        KernelCommand::CompactLog(policy, reply) => reply.complete(kernel.compact_log(policy)),
    }
}

fn build_change_event<A: KernelApp, St: KernelStore>(
    kernel: &AgentKernel<A, St>,
    prev_rev: Revision,
    prev_pending: usize,
) -> Option<KernelChangeEvent> {
    let new_rev = kernel.revision();
    let new_pending = kernel.pending_approvals().len();
    if new_rev == prev_rev && new_pending == prev_pending {
        return None;
    }
    Some(KernelChangeEvent {
        revision: new_rev,
        patch: (new_rev != prev_rev)
            .then(|| kernel.last_patch().cloned())
            .flatten(),
        pending_approvals: new_pending,
    })
}
