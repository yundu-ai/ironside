mod effect;
mod memo;

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use crate::observer::{ObserverGuard, SignalId};
use crate::subscription::{Callback, SingleSubscription};

pub use effect::Effect;
pub use memo::Memo;

/// Internal reactive source abstraction shared by [`Signal`](crate::Signal) and [`Memo`].
pub(crate) trait SourceNode {
    fn id(&self) -> SignalId;
    fn version(&self) -> u64;
    fn validate(&self) -> u64;
    fn subscribe_graph(&self, callback: Callback) -> SingleSubscription;
    fn subscribe_observer(&self, callback: Callback) -> SingleSubscription;
}

pub(crate) trait PendingTask {
    fn task_id(&self) -> u64;
    fn run(&self);
}

thread_local! {
    static NEXT_TASK_ID: Cell<u64> = const { Cell::new(1) };
    static BATCH_DEPTH: Cell<usize> = const { Cell::new(0) };
    static FLUSHING: Cell<bool> = const { Cell::new(false) };
    static PENDING_TASKS: RefCell<Vec<Rc<dyn PendingTask>>> = const { RefCell::new(Vec::new()) };
    static PENDING_TASK_IDS: RefCell<HashSet<u64>> = RefCell::new(HashSet::new());
    static PENDING_CALLBACKS: RefCell<Vec<Callback>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn next_task_id() -> u64 {
    NEXT_TASK_ID.with(|next| {
        let id = next.get();
        next.set(id + 1);
        id
    })
}

pub(crate) fn in_batch() -> bool {
    BATCH_DEPTH.with(Cell::get) > 0
}

pub(crate) fn queue_observer_callbacks(callbacks: Vec<Callback>) {
    PENDING_CALLBACKS.with(|queue| {
        let mut queue = queue.borrow_mut();
        for cb in callbacks {
            let ptr = Rc::as_ptr(&cb);
            if !queue
                .iter()
                .any(|existing| std::ptr::addr_eq(Rc::as_ptr(existing), ptr))
            {
                queue.push(cb);
            }
        }
    });
}

pub(crate) fn schedule_task(task: Rc<dyn PendingTask>) {
    let id = task.task_id();
    let inserted = PENDING_TASK_IDS.with(|set| set.borrow_mut().insert(id));
    if inserted {
        PENDING_TASKS.with(|queue| queue.borrow_mut().push(task));
    }
}

pub(crate) fn flush_pending() {
    if in_batch() {
        return;
    }
    let already_flushing = FLUSHING.with(|flag| flag.replace(true));
    if already_flushing {
        return;
    }

    struct FlushReset;
    impl Drop for FlushReset {
        fn drop(&mut self) {
            FLUSHING.with(|flag| flag.set(false));
        }
    }
    let _reset = FlushReset;

    loop {
        let callbacks = PENDING_CALLBACKS.with(|q| std::mem::take(&mut *q.borrow_mut()));
        let tasks = PENDING_TASKS.with(|q| std::mem::take(&mut *q.borrow_mut()));
        PENDING_TASK_IDS.with(|set| set.borrow_mut().clear());

        if callbacks.is_empty() && tasks.is_empty() {
            break;
        }

        if !callbacks.is_empty() {
            let _pause = ObserverGuard::pause();
            for node in callbacks {
                if node.active.get() {
                    (node.callback)();
                }
            }
        }

        for task in tasks {
            task.run();
        }
    }
}

/// Batches multiple signal writes into a single transaction.
///
/// Downstream [`Memo`] nodes are marked dirty immediately, while [`Effect`] re-runs and observer
/// notifications are coalesced and flushed once when the outermost `batch` exits.
pub fn batch<R>(f: impl FnOnce() -> R) -> R {
    struct BatchGuard;
    impl Drop for BatchGuard {
        fn drop(&mut self) {
            let remaining = BATCH_DEPTH.with(|depth| {
                let next = depth.get().saturating_sub(1);
                depth.set(next);
                next
            });
            if remaining == 0 {
                flush_pending();
            }
        }
    }

    BATCH_DEPTH.with(|depth| depth.set(depth.get() + 1));
    let _guard = BatchGuard;
    f()
}
