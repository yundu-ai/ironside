use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::graph::SourceNode;
use crate::observer::{
    SignalId, next_signal_id, notify_observer_list, subscribe_observer_list, track_source_read,
};
use crate::subscription::{
    Callback, SingleSubscription, SubscriberList, SubscriberNode, Subscription, subscribe_list,
};

pub(crate) struct SignalInner<T> {
    id: SignalId,
    version: Rc<Cell<u64>>,
    value: RefCell<T>,
    graph_subs: Rc<RefCell<SubscriberList>>,
    subscribers: Rc<RefCell<SubscriberList>>,
}

struct SignalSource {
    id: SignalId,
    version: Rc<Cell<u64>>,
    graph_subs: Rc<RefCell<SubscriberList>>,
    subscribers: Rc<RefCell<SubscriberList>>,
}

impl SourceNode for SignalSource {
    fn id(&self) -> SignalId {
        self.id
    }

    fn version(&self) -> u64 {
        self.version.get()
    }

    fn validate(&self) -> u64 {
        self.version.get()
    }

    fn subscribe_graph(&self, callback: Callback) -> SingleSubscription {
        subscribe_list(&self.graph_subs, callback)
    }

    fn subscribe_observer(&self, callback: Callback) -> SingleSubscription {
        subscribe_observer_list(&self.subscribers, callback)
    }
}

impl<T> SignalInner<T> {
    pub(crate) fn new(value: T) -> Self {
        Self {
            id: next_signal_id(),
            version: Rc::new(Cell::new(1)),
            value: RefCell::new(value),
            graph_subs: Rc::new(RefCell::new(SubscriberList::new())),
            subscribers: Rc::new(RefCell::new(SubscriberList::new())),
        }
    }

    fn notify(&self) {
        self.version.set(self.version.get().wrapping_add(1));

        // Phase 1: synchronously mark downstream Memos dirty and queue Effects.
        let graph_snapshot = self.graph_subs.borrow().snapshot();
        for node in graph_snapshot {
            if node.active.get() {
                (node.callback)();
            }
        }

        // Phase 2: notify direct observers (or queue if batched) and flush pending tasks.
        notify_observer_list(self.id, &self.subscribers);
    }

    fn track(&self) {
        let source: Rc<dyn SourceNode> = Rc::new(SignalSource {
            id: self.id,
            version: Rc::clone(&self.version),
            graph_subs: Rc::clone(&self.graph_subs),
            subscribers: Rc::clone(&self.subscribers),
        });
        track_source_read(&source);
    }

    pub(crate) fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let result = {
            let guard = self.value.borrow();
            f(&guard)
        };
        self.track();
        result
    }

    pub(crate) fn with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let guard = self.value.borrow();
        f(&guard)
    }

    pub(crate) fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(Clone::clone)
    }

    pub(crate) fn get_untracked(&self) -> T
    where
        T: Clone,
    {
        self.with_untracked(Clone::clone)
    }

    pub(crate) fn set(&self, value: T) {
        let old = std::mem::replace(&mut *self.value.borrow_mut(), value);
        drop(old);
        self.notify();
    }

    pub(crate) fn set_if_changed(&self, value: T) -> bool
    where
        T: PartialEq,
    {
        let changed = {
            let mut slot = self.value.borrow_mut();
            if *slot == value {
                false
            } else {
                *slot = value;
                true
            }
        };
        if changed {
            self.notify();
        }
        changed
    }

    pub(crate) fn update<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        let result = {
            let mut slot = self.value.borrow_mut();
            f(&mut slot)
        };
        self.notify();
        result
    }

    pub(crate) fn update_if_changed(&self, f: impl FnOnce(&mut T) -> bool) -> bool {
        let changed = {
            let mut slot = self.value.borrow_mut();
            f(&mut slot)
        };
        if changed {
            self.notify();
        }
        changed
    }

    pub(crate) fn subscribe(&self, f: impl Fn() + 'static) -> Subscription {
        Subscription::single(subscribe_list(&self.subscribers, SubscriberNode::new(f)))
    }
}
