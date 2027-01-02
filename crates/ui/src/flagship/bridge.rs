//! UI-thread bridge connecting [`super::DaypulseApp`] components to the single [`AgentKernel`]
//! source of truth, reactive revision signals, and deduplicated 120Hz spring animation pump.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};
use std::time::Duration;

use ironside_core::agent::{ActionRequest, Actor, ApprovalDecision, ApprovalId, ApprovalRecord};
use ironside_engine::runtime::schedule_unowned_timer;
use ironside_kernel::{KernelHandle, KernelSubscription};
use ironside_reactivity::{Signal, Subscription};
use serde_json::Value;

use super::audit::{ActionLogSummary, summarize_action_log};
use super::model::DaypulseState;

const AUDIT_FEED_LIMIT: usize = 8;

static NEXT_APP_ID: AtomicU64 = AtomicU64::new(1);

type LocalSyncHook = Rc<dyn Fn(u64)>;

thread_local! {
    static LOCAL_SYNC_HOOKS: RefCell<HashMap<u64, LocalSyncHook>> = RefCell::new(HashMap::new());
}

fn notify_local_sync_hook(app_id: u64, rev: u64) {
    let hook = LOCAL_SYNC_HOOKS
        .try_with(|map| map.try_borrow().ok().and_then(|m| m.get(&app_id).cloned()))
        .ok()
        .flatten();
    if let Some(cb) = hook {
        cb(rev);
    }
}

pub(super) struct SyncHookGuard {
    app_id: u64,
}

impl Drop for SyncHookGuard {
    fn drop(&mut self) {
        let _ = LOCAL_SYNC_HOOKS.try_with(|map| {
            if let Ok(mut m) = map.try_borrow_mut() {
                m.remove(&self.app_id);
            }
        });
    }
}

/// Cloneable UI-thread bridge bound to one [`KernelHandle`] and its shared [`DaypulseState`].
#[derive(Clone)]
pub(super) struct DaypulseContext {
    pub(super) kernel: KernelHandle,
    pub(super) shared_state: Arc<RwLock<DaypulseState>>,
    pub(super) revision: Signal<u64>,
    pub(super) anim_tick: Signal<u64>,
    pub(super) latest_revision: Arc<AtomicU64>,
    pub(super) mirror_state: Signal<DaypulseState>,
    pub(super) audit_summary: Signal<ActionLogSummary>,
    pub(super) pending_approvals: Signal<Vec<ApprovalRecord>>,
    syncing_mirror: Rc<Cell<bool>>,
    anim_pump_pending: Rc<Cell<bool>>,
}

impl DaypulseContext {
    pub(super) fn attach(
        kernel: KernelHandle,
        shared_state: Arc<RwLock<DaypulseState>>,
    ) -> (Self, KernelSubscription, Subscription, SyncHookGuard) {
        let initial_kernel_snap = kernel.snapshot().wait();
        let initial_rev = initial_kernel_snap.revision.value();
        let initial_pending = initial_kernel_snap.pending_approvals;
        let initial_entries = kernel.action_log().wait().unwrap_or_default();
        let initial_audit = summarize_action_log(
            &initial_entries,
            initial_rev,
            initial_pending.len(),
            AUDIT_FEED_LIMIT,
        );
        let initial_snap = shared_state
            .read()
            .expect("daypulse state rwlock poisoned")
            .clone();

        let revision = Signal::new(initial_rev);
        let anim_tick = Signal::new(0_u64);
        let latest_revision = Arc::new(AtomicU64::new(initial_rev));
        let mirror_state = Signal::new(initial_snap);
        let audit_summary = Signal::new(initial_audit);
        let pending_approvals = Signal::new(initial_pending);
        let syncing_mirror = Rc::new(Cell::new(false));
        let anim_pump_pending = Rc::new(Cell::new(false));

        let ctx = Self {
            kernel: kernel.clone(),
            shared_state: Arc::clone(&shared_state),
            revision,
            anim_tick,
            latest_revision: Arc::clone(&latest_revision),
            mirror_state,
            audit_summary,
            pending_approvals,
            syncing_mirror: Rc::clone(&syncing_mirror),
            anim_pump_pending,
        };

        let app_id = NEXT_APP_ID.fetch_add(1, Ordering::Relaxed);
        let ctx_for_hook = ctx.clone();
        LOCAL_SYNC_HOOKS.with(|map| {
            map.borrow_mut().insert(
                app_id,
                Rc::new(move |rev| {
                    ctx_for_hook.apply_synced_revision(rev);
                }),
            );
        });

        let latest_for_sub = Arc::clone(&latest_revision);
        let kernel_sub = kernel.subscribe(move |ev| {
            let rev = ev.revision.value();
            latest_for_sub.store(rev, Ordering::Release);
            notify_local_sync_hook(app_id, rev);
        });

        // Legacy bidirectional bridge for external callers mutating `app.state_signal()`.
        let shared_for_mirror = Arc::clone(&shared_state);
        let syncing_for_mirror = Rc::clone(&syncing_mirror);
        let mirror_sub = mirror_state.subscribe(move || {
            if syncing_for_mirror.get() {
                return;
            }
            let updated = mirror_state.get_untracked();
            if let Ok(mut guard) = shared_for_mirror.write() {
                *guard = updated;
            }
            if !anim_tick.is_disposed() {
                anim_tick.update(|t| *t = t.wrapping_add(1));
            }
        });

        (ctx, kernel_sub, mirror_sub, SyncHookGuard { app_id })
    }

    fn apply_synced_revision(&self, rev: u64) {
        let snap = self.snapshot();
        self.sync_mirror(snap);
        self.refresh_audit_signals(rev);
        if !self.revision.is_disposed() && self.revision.get_untracked() != rev {
            self.revision.set(rev);
        }
    }

    fn refresh_audit_signals(&self, rev: u64) {
        let kernel_snap = self.kernel.snapshot().wait();
        let effective_rev = rev.max(kernel_snap.revision.value());
        let pending = kernel_snap.pending_approvals;
        let entries = self.kernel.action_log().wait().unwrap_or_default();
        let summary =
            summarize_action_log(&entries, effective_rev, pending.len(), AUDIT_FEED_LIMIT);
        if !self.pending_approvals.is_disposed()
            && self.pending_approvals.get_untracked() != pending
        {
            self.pending_approvals.set(pending);
        }
        if !self.audit_summary.is_disposed() && self.audit_summary.get_untracked() != summary {
            self.audit_summary.set(summary);
        }
    }

    pub(super) fn action_log_summary(&self, max_recent: usize) -> ActionLogSummary {
        let kernel_snap = self.kernel.snapshot().wait();
        let entries = self.kernel.action_log().wait().unwrap_or_default();
        summarize_action_log(
            &entries,
            kernel_snap.revision.value(),
            kernel_snap.pending_approvals.len(),
            max_recent,
        )
    }

    pub(super) fn decide_approval(&self, id: ApprovalId, approve: bool) {
        let decision = if approve {
            ApprovalDecision::Approve {
                reason: Some("Approved by human in Daypulse UI".to_string()),
            }
        } else {
            ApprovalDecision::Reject {
                reason: "Rejected by human in Daypulse UI".to_string(),
            }
        };
        let _ = self
            .kernel
            .decide_approval(id, Actor::human("daypulse-ui"), decision)
            .wait();
        self.sync_from_kernel();
    }

    fn sync_mirror(&self, snap: DaypulseState) {
        if self.mirror_state.is_disposed() {
            return;
        }
        self.syncing_mirror.set(true);
        self.mirror_state.set(snap);
        self.syncing_mirror.set(false);
    }

    /// Reads a cloned snapshot of the live shared state.
    pub(super) fn snapshot(&self) -> DaypulseState {
        self.shared_state
            .read()
            .expect("daypulse state rwlock poisoned")
            .clone()
    }

    /// Synchronizes the latest `AgentKernel` revision into the reactive UI signals.
    pub(super) fn sync_from_kernel(&self) -> u64 {
        let snap_rev = self.kernel.snapshot().wait().revision.value();
        let rev = self.latest_revision.load(Ordering::Acquire).max(snap_rev);
        self.latest_revision.store(rev, Ordering::Release);
        self.apply_synced_revision(rev);
        rev
    }

    /// Dispatches a human UI action through the single [`AgentKernel`] and syncs UI state.
    pub(super) fn dispatch_human(&self, action: &str, params: Value) {
        let _ = self
            .kernel
            .dispatch(ActionRequest::new(
                Actor::human("daypulse-ui"),
                action,
                params,
            ))
            .wait();
        self.sync_from_kernel();
    }

    /// Mutates ephemeral motion/gesture state (120Hz spring stepping or active finger drag)
    /// directly on the shared state without spamming the persistent Action Log.
    pub(super) fn mutate_ephemeral<R>(&self, f: impl FnOnce(&mut DaypulseState) -> R) -> R {
        let (res, snap) = {
            let mut guard = self
                .shared_state
                .write()
                .expect("daypulse state rwlock poisoned");
            let res = f(&mut guard);
            (res, guard.clone())
        };
        self.sync_mirror(snap);
        if !self.anim_tick.is_disposed() {
            self.anim_tick.update(|t| *t = t.wrapping_add(1));
        }
        res
    }

    /// Starts a deduplicated recursive 120Hz (8ms) Sans-I/O timer pump owned by the runtime so
    /// rebuilding buttons or cards never cancels active spring motion.
    pub(super) fn pump_animations(&self) {
        if self.anim_pump_pending.replace(true) {
            return;
        }
        let ctx = self.clone();
        let scheduled = schedule_unowned_timer(Duration::from_millis(8), move || {
            ctx.anim_pump_pending.set(false);
            let keep_going = ctx.mutate_ephemeral(|s| {
                s.step_animations(8);
                s.has_active_animation()
            });
            if keep_going {
                ctx.pump_animations();
            }
        });
        if scheduled.is_none() {
            self.anim_pump_pending.set(false);
        }
    }
}
