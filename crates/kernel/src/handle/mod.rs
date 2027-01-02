//! Optional runtime-agnostic `KernelHandle` supporting both cross-thread worker execution
//! (`spawn`) and single-threaded local execution (`local`, available on `wasm32`).

mod command;

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::{Condvar, mpsc};
use std::task::{Context, Poll, Waker};
#[cfg(not(target_arch = "wasm32"))]
use std::thread;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionLogEntry, ActionRequest, ActionRisk, Actor,
    ApprovalDecision, ApprovalId, ApprovalRecord, CapabilityEffect, CatchUpResponse,
    DispatchOutcome, EditLease, Revision, RevisionPatch, SemanticSubtree, SemanticSummary,
    SubtreeQuery,
};
use ironside_core::semantic::{SemanticKey, SemanticTree};

use crate::app::{KernelApp, KernelAppMetadata};
use crate::pipeline::{AgentKernel, ApprovalResolution, ClockAdvanceReport};
use crate::store::{CompactionPolicy, CompactionReport, KernelStore, StoreError};

#[cfg(not(target_arch = "wasm32"))]
use command::handle_command;
use command::{KernelCommand, LocalCommandRunner, LocalKernelRunner};

/// Kernel change broadcast event for protocol adapters and attached rendering surfaces.
#[derive(Debug, Clone, PartialEq)]
pub struct KernelChangeEvent {
    pub revision: Revision,
    pub patch: Option<RevisionPatch>,
    pub pending_approvals: usize,
}

/// Consistent read snapshot returned by [`KernelHandle::snapshot`].
#[derive(Debug, Clone, PartialEq)]
pub struct KernelSnapshot {
    pub metadata: KernelAppMetadata,
    pub revision: Revision,
    pub semantic_tree: SemanticTree,
    pub pending_approvals: Vec<ApprovalRecord>,
    pub active_leases: Vec<EditLease>,
}

pub(super) struct ResponseSlot<T> {
    state: Mutex<(Option<T>, Option<Waker>)>,
    #[cfg(not(target_arch = "wasm32"))]
    ready: Condvar,
}

impl<T> ResponseSlot<T> {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            state: Mutex::new((None, None)),
            #[cfg(not(target_arch = "wasm32"))]
            ready: Condvar::new(),
        })
    }

    pub(super) fn complete(&self, value: T) {
        let mut guard = self.state.lock().expect("response slot mutex poisoned");
        guard.0 = Some(value);
        if let Some(waker) = guard.1.take() {
            waker.wake();
        }
        #[cfg(not(target_arch = "wasm32"))]
        self.ready.notify_all();
    }

    fn wait_blocking(&self) -> T {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let mut guard = self.state.lock().expect("response slot mutex poisoned");
            while guard.0.is_none() {
                guard = self
                    .ready
                    .wait(guard)
                    .expect("response slot condvar poisoned");
            }
            guard.0.take().expect("value verified present")
        }
        #[cfg(target_arch = "wasm32")]
        {
            self.state
                .lock()
                .expect("response slot mutex poisoned")
                .0
                .take()
                .expect("local kernel future is always ready")
        }
    }
}

/// Runtime-agnostic standard library `Future` supporting both `.await` and `.wait()`.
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

type SubscriberCallback = Arc<dyn Fn(&KernelChangeEvent) + Send + Sync>;
type SubscriberEntry = (u64, SubscriberCallback);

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

#[derive(Clone)]
enum KernelBackend {
    #[cfg(not(target_arch = "wasm32"))]
    Threaded(mpsc::Sender<KernelCommand>),
    Local(Arc<Mutex<dyn LocalCommandRunner>>),
}

/// Cloneable single-writer handle to an `AgentKernel` (`Clone + Send + Sync`).
#[derive(Clone)]
pub struct KernelHandle {
    backend: KernelBackend,
    subscribers: Arc<Mutex<Vec<SubscriberEntry>>>,
    next_sub_id: Arc<Mutex<u64>>,
}

impl KernelHandle {
    /// Spawns a dedicated single-writer worker thread and returns a cloneable `KernelHandle`.
    ///
    /// Unavailable on `wasm32` targets where OS threads are unsupported; use [`Self::local`].
    #[cfg(not(target_arch = "wasm32"))]
    #[allow(clippy::disallowed_methods)]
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
                    handle_command(&mut kernel, cmd, |event| {
                        notify_subscribers(&event, &sub_ref);
                    });
                }
            })
            .expect("spawn ironside-agent-kernel worker thread");

        Self {
            backend: KernelBackend::Threaded(tx),
            subscribers,
            next_sub_id: Arc::new(Mutex::new(1)),
        }
    }

    /// Creates a single-threaded `KernelHandle` that executes commands synchronously on the
    /// caller's thread, returning immediately ready [`KernelFuture`] values without blocking.
    pub fn local<A, St>(kernel: AgentKernel<A, St>) -> Self
    where
        A: KernelApp + Send + 'static,
        St: KernelStore + Send + 'static,
    {
        let runner: Arc<Mutex<dyn LocalCommandRunner>> =
            Arc::new(Mutex::new(LocalKernelRunner { kernel }));
        Self {
            backend: KernelBackend::Local(runner),
            subscribers: Arc::new(Mutex::new(Vec::new())),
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
            .push((id, Arc::new(callback)));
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
        let cmd = build(Arc::clone(&slot));
        match &self.backend {
            #[cfg(not(target_arch = "wasm32"))]
            KernelBackend::Threaded(tx) => {
                let _ = tx.send(cmd);
            }
            KernelBackend::Local(runner) => {
                let event = runner.lock().expect("local kernel mutex poisoned").run(cmd);
                if let Some(event) = event {
                    notify_subscribers(&event, &self.subscribers);
                }
            }
        }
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

fn notify_subscribers(event: &KernelChangeEvent, subscribers: &Arc<Mutex<Vec<SubscriberEntry>>>) {
    let callbacks: Vec<SubscriberCallback> = match subscribers.lock() {
        Ok(list) => list.iter().map(|(_, cb)| Arc::clone(cb)).collect(),
        Err(_) => return,
    };
    for cb in callbacks {
        cb(event);
    }
}
