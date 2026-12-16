use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use crate::subscription::{
    Callback, SingleSubscription, SubscriberList, SubscriberNode, Subscription, subscribe_list,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct SignalId(u64);

pub(crate) struct ActiveObserver {
    on_notify: Callback,
    first_signal: Option<SignalId>,
    extra_signals: Option<HashSet<SignalId>>,
    first_sub: Option<SingleSubscription>,
    extra_subs: Vec<SingleSubscription>,
}

impl ActiveObserver {
    fn new(on_notify: Callback) -> Self {
        Self {
            on_notify,
            first_signal: None,
            extra_signals: None,
            first_sub: None,
            extra_subs: Vec::new(),
        }
    }

    fn try_record_signal(&mut self, id: SignalId) -> Option<Callback> {
        match self.first_signal {
            None => {
                self.first_signal = Some(id);
                Some(Rc::clone(&self.on_notify))
            }
            Some(first) if first == id => None,
            Some(first) => {
                let set = self.extra_signals.get_or_insert_with(|| {
                    let mut s = HashSet::with_capacity(4);
                    s.insert(first);
                    s
                });
                if set.insert(id) {
                    Some(Rc::clone(&self.on_notify))
                } else {
                    None
                }
            }
        }
    }

    fn add_subscription(&mut self, entry: SingleSubscription) {
        if self.first_sub.is_none() {
            self.first_sub = Some(entry);
        } else {
            self.extra_subs.push(entry);
        }
    }

    fn into_subscription(mut self) -> Subscription {
        if self.extra_subs.is_empty() {
            match self.first_sub.take() {
                Some(entry) => Subscription::single(entry),
                None => Subscription::empty(),
            }
        } else {
            let mut all = Vec::with_capacity(self.extra_subs.len() + 1);
            if let Some(first) = self.first_sub.take() {
                all.push(first);
            }
            all.append(&mut self.extra_subs);
            Subscription::from_entries(all)
        }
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
            // Pop the frame before dropping subscriptions so any signal read during Drop/unwind
            // cannot see a stale frame or re-borrow OBSERVER_STACK.
            let frame = OBSERVER_STACK.with(|stack| stack.borrow_mut().pop().flatten());
            if let Some(observer) = frame {
                drop(observer.into_subscription());
            }
        }
    }
}

pub(crate) fn track_signal_read(id: SignalId, subscribers: &Rc<RefCell<SubscriberList>>) {
    // Release OBSERVER_STACK's RefCell borrow before borrowing subscribers to keep borrows disjoint.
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

/// Runs `f` inside an observer scope, tracking all signals read directly during `f`.
///
/// Calls `on_notify` whenever any tracked signal changes. Scopes may nest; reads inside an
/// inner scope register only with the innermost active observer.
pub fn with_observer<R>(
    on_notify: impl Fn() + 'static,
    f: impl FnOnce() -> R,
) -> (R, Subscription) {
    let observer = ActiveObserver::new(SubscriberNode::new(on_notify));
    let guard = ObserverGuard::push(Some(observer));
    let result = f();
    let sub = guard
        .pop()
        .map(ActiveObserver::into_subscription)
        .unwrap_or_else(Subscription::empty);
    (result, sub)
}
