use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use crate::subscription::{
    Callback, SingleSubscription, SubscriberList, Subscription, subscribe_list,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct SignalId(u64);

pub(crate) struct ActiveObserver {
    on_notify: Callback,
    seen_signals: HashSet<SignalId>,
    subscriptions: Vec<SingleSubscription>,
}

impl ActiveObserver {
    fn try_record_signal(&mut self, id: SignalId) -> Option<Callback> {
        if self.seen_signals.insert(id) {
            Some(Rc::clone(&self.on_notify))
        } else {
            None
        }
    }

    fn add_subscription(&mut self, entry: SingleSubscription) {
        self.subscriptions.push(entry);
    }
}

thread_local! {
    static NEXT_SIGNAL_ID: Cell<u64> = const { Cell::new(1) };
    static OBSERVER_STACK: RefCell<Vec<Option<ActiveObserver>>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn next_signal_id() -> SignalId {
    NEXT_SIGNAL_ID.with(|next| {
        let id = next.get();
        next.set(id + 1);
        SignalId(id)
    })
}

pub(crate) struct ObserverGuard {
    popped: bool,
}

impl ObserverGuard {
    fn push(frame: Option<ActiveObserver>) -> Self {
        OBSERVER_STACK.with(|stack| stack.borrow_mut().push(frame));
        Self { popped: false }
    }

    pub(crate) fn pause() -> Self {
        Self::push(None)
    }

    fn pop(mut self) -> Option<ActiveObserver> {
        self.popped = true;
        OBSERVER_STACK.with(|stack| stack.borrow_mut().pop().flatten())
    }
}

impl Drop for ObserverGuard {
    fn drop(&mut self) {
        if !self.popped {
            // Unwind path (or pause guard drop): restore stack before cancelling subscriptions.
            let frame = OBSERVER_STACK.with(|stack| stack.borrow_mut().pop().flatten());
            if let Some(observer) = frame {
                drop(Subscription::from_entries(observer.subscriptions));
            }
        }
    }
}

pub(crate) fn track_signal_read(id: SignalId, subscribers: &Rc<RefCell<SubscriberList>>) {
    // Release the thread-local borrow before mutating subscribers.
    let callback = OBSERVER_STACK.with(|stack| {
        let mut stack = stack.borrow_mut();
        let observer = stack.last_mut()?.as_mut()?;
        observer.try_record_signal(id)
    });

    let Some(callback) = callback else {
        return;
    };

    let entry = subscribe_list(subscribers, callback);

    OBSERVER_STACK.with(|stack| {
        if let Some(Some(observer)) = stack.borrow_mut().last_mut() {
            observer.add_subscription(entry);
        }
    });
}

/// 在观察者作用域内执行 `f`，自动跟踪期间读取的所有信号。
///
/// 被跟踪的信号发生变化时调用 `on_notify`；作用域可嵌套，内层读取只登记给内层观察者。
pub fn with_observer<R>(
    on_notify: impl Fn() + 'static,
    f: impl FnOnce() -> R,
) -> (R, Subscription) {
    let observer = ActiveObserver {
        on_notify: Rc::new(on_notify),
        seen_signals: HashSet::new(),
        subscriptions: Vec::new(),
    };
    let guard = ObserverGuard::push(Some(observer));
    let result = f();
    let subscriptions = guard.pop().map(|obs| obs.subscriptions).unwrap_or_default();
    (result, Subscription::from_entries(subscriptions))
}
