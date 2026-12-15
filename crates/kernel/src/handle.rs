//! 可选跨线程异步 `KernelHandle`（零 `tokio` 依赖，运行时无关的 `std::future::Future` 封装）。

use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Condvar, Mutex, mpsc};
use std::task::{Context, Poll, Waker};
use std::thread;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionLogEntry, ActionRequest, Actor, ApprovalDecision,
    ApprovalId, ApprovalRecord, CatchUpResponse, DispatchOutcome, EditLease, Revision,
    RevisionPatch, SemanticSubtree, SemanticSummary, SubtreeQuery,
};
use ironside_core::semantic::{SemanticKey, SemanticTree};

use crate::app::{KernelApp, KernelAppMetadata};
use crate::kernel::{AgentKernel, ApprovalResolution, ClockAdvanceReport};
use crate::store::{EventStore, SnapshotStore};

/// 内核变更广播事件（供外部协议适配器与附着 UI 渲染面实时消费）。
#[derive(Debug, Clone, PartialEq)]
pub struct KernelChangeEvent {
    pub revision: Revision,
    pub patch: Option<RevisionPatch>,
    pub pending_approvals: usize,
}

/// 跨线程快照读视图。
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

/// 运行时无关的标准库 `Future`，可被任意异步执行器 `.await` 或通过 `.wait()` 同步等待。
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

/// 取消注册监听回调的 RAII 订阅令牌。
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
    CatchUp(Revision, Arc<ResponseSlot<CatchUpResponse>>),
    AdvanceClock(u64, Arc<ResponseSlot<ClockAdvanceReport>>),
    SetHumanAttached(bool, Arc<ResponseSlot<()>>),
    ActionLog(Arc<ResponseSlot<Vec<ActionLogEntry>>>),
    ExportNdjson(Arc<ResponseSlot<Result<String, String>>>),
}

/// 跨线程共享的 `AgentKernel` 异步单写者句柄（`Clone + Send + Sync`，零 `tokio` 依赖）。
#[derive(Clone)]
pub struct KernelHandle {
    tx: mpsc::Sender<KernelCommand>,
    subscribers: Arc<Mutex<Vec<SubscriberEntry>>>,
    next_sub_id: Arc<Mutex<u64>>,
}

impl KernelHandle {
    /// 启动单写者专属后台循环并返回可跨线程克隆的 `KernelHandle`。
    pub fn spawn<A, E, S>(mut kernel: AgentKernel<A, E, S>) -> Self
    where
        A: KernelApp + Send + 'static,
        E: EventStore + Send + 'static,
        S: SnapshotStore + Send + 'static,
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

    /// 订阅内核变更事件（用于唤醒桌面 `EventLoopProxy`、终端多路循环或推送 MCP 通知）。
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

    pub fn catch_up_since(&self, last_revision: Revision) -> KernelFuture<CatchUpResponse> {
        self.send(|r| KernelCommand::CatchUp(last_revision, r))
    }

    pub fn advance_clock(&self, delta_ticks: u64) -> KernelFuture<ClockAdvanceReport> {
        self.send(|r| KernelCommand::AdvanceClock(delta_ticks, r))
    }

    pub fn set_human_attached(&self, attached: bool) -> KernelFuture<()> {
        self.send(|r| KernelCommand::SetHumanAttached(attached, r))
    }

    pub fn action_log(&self) -> KernelFuture<Vec<ActionLogEntry>> {
        self.send(KernelCommand::ActionLog)
    }

    pub fn export_action_log_ndjson(&self) -> KernelFuture<Result<String, String>> {
        self.send(KernelCommand::ExportNdjson)
    }
}

fn handle_command<A: KernelApp, E: EventStore, S: SnapshotStore>(
    kernel: &mut AgentKernel<A, E, S>,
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
    }
}

fn notify_if_changed<A: KernelApp, E: EventStore, S: SnapshotStore>(
    kernel: &AgentKernel<A, E, S>,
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
