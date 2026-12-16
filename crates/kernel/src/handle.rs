//! Optional cross-thread async `KernelHandle` (zero `tokio` dependency, runtime-agnostic `Future`).

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::task::{Context, Poll, Waker};
use std::thread;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionLogEntry, ActionRequest, ActionRisk, Actor,
    ApprovalDecision, ApprovalId, ApprovalRecord, CapabilityEffect, CatchUpResponse,
    DispatchOutcome, EditLease, Revision, RevisionPatch, SemanticSubtree, SemanticSummary,
    SubtreeQuery,
};
use ironside_core::semantic::{SemanticKey, SemanticTree};

use crate::app::{KernelApp, KernelAppMetadata};
use crate::kernel::{AgentKernel, ApprovalResolution, ClockAdvanceReport};
use crate::store::{CompactionPolicy, CompactionReport, KernelStore, StoreError};

/// Kernel change broadcast event for protocol adapters and attached rendering surfaces.
#[derive(Debug, Clone, PartialEq)]
pub struct KernelChangeEvent {
    pub revision: Revision,
    pub patch: Option<RevisionPatch>,
    pub pending_approvals: usize,
}

/// Cross-thread consistent read snapshot.
#[derive(Debug, Clone, PartialEq)]
pub struct KernelSnapshot {
    pub metadata: KernelAppMetadata,
    pub revision: Revision,
    pub semantic_tree: SemanticTree,
    pub pending_approvals: Vec<ApprovalRecord>,
    pub active_leases: Vec<EditLease>,
}

struct ResponseSlot<T> {
    state: Mutex<(Option<T>, Option<Waker>)>,
    ready: Condvar,
}

impl<T> ResponseSlot<T> {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new((None, None)),
            ready: Condvar::new(),
        })
    }

    fn complete(&self, value: T) {
        let mut guard = self.state.lock().expect("response slot mutex poisoned");
        guard.0 = Some(value);
        if let Some(waker) = guard.1.take() {
            waker.wake();
        }
        self.ready.notify_all();
    }

    fn wait_blocking(&self) -> T {
        let mut guard = self.state.lock().expect("response slot mutex poisoned");
        while guard.0.is_none() {
            guard = self
                .ready
                .wait(guard)
                .expect("response slot condvar poisoned");
        }
        guard.0.take().expect("value verified present")
    }
}

/// Runtime-agnostic standard library `Future` supporting both `.await` and blocking `.wait()`.
pub struct KernelFuture<T> {
    slot: Arc<ResponseSlot<T>>,
}

impl<T> KernelFuture<T> {
    pub fn wait(self) -> T {
        self.slot.wait_blocking()
    }
}

impl<T> Future for KernelFuture<T> {
    type Output = T;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut guard = self
            .slot
            .state
            .lock()
            .expect("response slot mutex poisoned");
        if let Some(value) = guard.0.take() {
            Poll::Ready(value)
        } else {
            guard.1 = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

type SubscriberEntry = (u64, Box<dyn Fn(&KernelChangeEvent) + Send + Sync>);

/// RAII token that unregisters a change subscription when dropped.
pub struct KernelSubscription {
    id: u64,
    subscribers: Arc<Mutex<Vec<SubscriberEntry>>>,
}

impl Drop for KernelSubscription {
    fn drop(&mut self) {
        if let Ok(mut list) = self.subscribers.lock() {
            list.retain(|(id, _)| *id != self.id);
        }
    }
}

enum KernelCommand {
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

/// Cross-thread cloneable single-writer handle to an `AgentKernel` (`Clone + Send + Sync`).
#[derive(Clone)]
pub struct KernelHandle {
    tx: mpsc::Sender<KernelCommand>,
    subscribers: Arc<Mutex<Vec<SubscriberEntry>>>,
    next_sub_id: Arc<Mutex<u64>>,
}

impl KernelHandle {
    /// Spawns a dedicated single-writer worker thread and returns a cloneable `KernelHandle`.
    pub fn spawn<A, St>(mut kernel: AgentKernel<A, St>) -> Self
    where
        A: KernelApp + Send + 'static,
        St: KernelStore + Send + 'static,
    {
        let (tx, rx) = mpsc::channel::<KernelCommand>();
        let subscribers: Arc<Mutex<Vec<SubscriberEntry>>> = Arc::new(Mutex::new(Vec::new()));
        let sub_ref = Arc::clone(&subscribers);

        thread::Builder::new()
            .name("ironside-agent-kernel".to_string())
            .spawn(move || {
                while let Ok(cmd) = rx.recv() {
                    handle_command(&mut kernel, cmd, &sub_ref);
                }
            })
            .expect("spawn ironside-agent-kernel worker thread");

        Self {
            tx,
            subscribers,
            next_sub_id: Arc::new(Mutex::new(1)),
        }
    }

    /// Registers a change listener invoked whenever revision or pending approval count changes.
    pub fn subscribe<F>(&self, callback: F) -> KernelSubscription
    where
        F: Fn(&KernelChangeEvent) + Send + Sync + 'static,
    {
        let id = {
            let mut guard = self.next_sub_id.lock().expect("sub id mutex poisoned");
            let id = *guard;
            *guard += 1;
            id
        };
        self.subscribers
            .lock()
            .expect("subscribers mutex poisoned")
            .push((id, Box::new(callback)));
        KernelSubscription {
            id,
            subscribers: Arc::clone(&self.subscribers),
        }
    }

    fn send<T>(
        &self,
        build: impl FnOnce(Arc<ResponseSlot<T>>) -> KernelCommand,
    ) -> KernelFuture<T> {
        let slot = ResponseSlot::new();
        let _ = self.tx.send(build(Arc::clone(&slot)));
        KernelFuture { slot }
    }

    pub fn snapshot(&self) -> KernelFuture<KernelSnapshot> {
        self.send(KernelCommand::Snapshot)
    }

    pub fn actions(&self, actor: Option<Actor>) -> KernelFuture<Vec<ActionDescriptor>> {
        self.send(|r| KernelCommand::Actions(actor, r))
    }

    /// Returns all approval records across all statuses (pending, approved, rejected, expired, cancelled).
    pub fn approvals(&self) -> KernelFuture<Vec<ApprovalRecord>> {
        self.send(KernelCommand::Approvals)
    }

    /// Evaluates the kernel's unified Default-Deny `CapabilityPolicy` for an actor/action/risk/target.
    pub fn evaluate_capability(
        &self,
        actor: Actor,
        action: String,
        risk: ActionRisk,
        target: Option<SemanticKey>,
    ) -> KernelFuture<CapabilityEffect> {
        self.send(|reply| KernelCommand::EvaluateCapability {
            actor,
            action,
            risk,
            target,
            reply,
        })
    }

    pub fn observe_summary(
        &self,
        collapse_threshold: Option<usize>,
    ) -> KernelFuture<SemanticSummary> {
        self.send(|r| KernelCommand::ObserveSummary(collapse_threshold, r))
    }

    pub fn query_subtree(
        &self,
        query: SubtreeQuery,
    ) -> KernelFuture<Result<SemanticSubtree, ActionError>> {
        self.send(|r| KernelCommand::QuerySubtree(query, r))
    }

    pub fn dispatch(
        &self,
        request: ActionRequest,
    ) -> KernelFuture<Result<DispatchOutcome, ActionError>> {
        self.send(|r| KernelCommand::Dispatch(request, r))
    }

    pub fn decide_approval(
        &self,
        id: ApprovalId,
        decided_by: Actor,
        decision: ApprovalDecision,
    ) -> KernelFuture<Result<ApprovalResolution, ActionError>> {
        self.send(|r| KernelCommand::DecideApproval(id, decided_by, decision, r))
    }

    pub fn acquire_edit_lease(
        &self,
        target: SemanticKey,
        holder: Actor,
        ttl_ticks: u64,
    ) -> KernelFuture<Result<EditLease, ActionError>> {
        self.send(|r| KernelCommand::AcquireLease(target, holder, ttl_ticks, r))
    }

    pub fn release_edit_lease(&self, target: SemanticKey, holder: Actor) -> KernelFuture<bool> {
        self.send(|r| KernelCommand::ReleaseLease(target, holder, r))
    }

    pub fn catch_up_since(
        &self,
        last_revision: Revision,
    ) -> KernelFuture<Result<CatchUpResponse, StoreError>> {
        self.send(|r| KernelCommand::CatchUp(last_revision, r))
    }

    pub fn advance_clock(&self, delta_ticks: u64) -> KernelFuture<ClockAdvanceReport> {
        self.send(|r| KernelCommand::AdvanceClock(delta_ticks, r))
    }

    pub fn set_human_attached(&self, attached: bool) -> KernelFuture<()> {
        self.send(|r| KernelCommand::SetHumanAttached(attached, r))
    }

    pub fn action_log(&self) -> KernelFuture<Result<Vec<ActionLogEntry>, StoreError>> {
        self.send(KernelCommand::ActionLog)
    }

    pub fn export_action_log_ndjson(&self) -> KernelFuture<Result<String, StoreError>> {
        self.send(KernelCommand::ExportNdjson)
    }

    pub fn compact_log(
        &self,
        policy: CompactionPolicy,
    ) -> KernelFuture<Result<CompactionReport, StoreError>> {
        self.send(|r| KernelCommand::CompactLog(policy, r))
    }
}

fn handle_command<A: KernelApp, St: KernelStore>(
    kernel: &mut AgentKernel<A, St>,
    cmd: KernelCommand,
    subscribers: &Arc<Mutex<Vec<SubscriberEntry>>>,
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
            notify_if_changed(kernel, prev_rev, prev_pending, subscribers);
            reply.complete(result);
        }
        KernelCommand::DecideApproval(id, decided_by, decision, reply) => {
            let result = kernel.decide_approval(id, decided_by, decision);
            notify_if_changed(kernel, prev_rev, prev_pending, subscribers);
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
            notify_if_changed(kernel, prev_rev, prev_pending, subscribers);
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

fn notify_if_changed<A: KernelApp, St: KernelStore>(
    kernel: &AgentKernel<A, St>,
    prev_rev: Revision,
    prev_pending: usize,
    subscribers: &Arc<Mutex<Vec<SubscriberEntry>>>,
) {
    let new_rev = kernel.revision();
    let new_pending = kernel.pending_approvals().len();
    if new_rev == prev_rev && new_pending == prev_pending {
        return;
    }
    let event = KernelChangeEvent {
        revision: new_rev,
        patch: (new_rev != prev_rev)
            .then(|| kernel.last_patch().cloned())
            .flatten(),
        pending_approvals: new_pending,
    };
    if let Ok(list) = subscribers.lock() {
        for (_, cb) in list.iter() {
            cb(&event);
        }
    }
}
