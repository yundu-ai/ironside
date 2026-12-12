use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

pub(crate) type Callback = Rc<dyn Fn()>;

#[derive(Clone, Copy, PartialEq, Eq)]
struct SubscriptionId(u64);

struct SubscriberEntry {
    id: SubscriptionId,
    active: Rc<Cell<bool>>,
    callback: Callback,
}

pub(crate) struct SubscriberList {
    next_id: u64,
    entries: Vec<SubscriberEntry>,
}

impl SubscriberList {
    pub(crate) fn new() -> Self {
        Self {
            next_id: 1,
            entries: Vec::new(),
        }
    }

    fn insert(
        &mut self,
        callback: Callback,
        list: Weak<RefCell<SubscriberList>>,
    ) -> SingleSubscription {
        let id = SubscriptionId(self.next_id);
        self.next_id += 1;
        let active = Rc::new(Cell::new(true));
        self.entries.push(SubscriberEntry {
            id,
            active: Rc::clone(&active),
            callback,
        });
        SingleSubscription { id, active, list }
    }

    fn remove(&mut self, id: SubscriptionId) -> Option<SubscriberEntry> {
        self.entries
            .iter()
            .position(|entry| entry.id == id)
            .map(|idx| self.entries.remove(idx))
    }

    pub(crate) fn snapshot(&self) -> Vec<(Rc<Cell<bool>>, Callback)> {
        self.entries
            .iter()
            .map(|entry| (Rc::clone(&entry.active), Rc::clone(&entry.callback)))
            .collect()
    }
}

pub(crate) struct SingleSubscription {
    id: SubscriptionId,
    active: Rc<Cell<bool>>,
    list: Weak<RefCell<SubscriberList>>,
}

impl SingleSubscription {
    fn cancel(&self) {
        if !self.active.replace(false) {
            return;
        }
        // Release RefMut before dropping the entry in case the callback captures a Subscription.
        let removed = self
            .list
            .upgrade()
            .and_then(|list| list.borrow_mut().remove(self.id));
        drop(removed);
    }
}

/// 信号订阅句柄
///
/// 被销毁（Drop）或显式调用 [`Subscription::unsubscribe`] 时自动取消所有关联订阅。
#[must_use = "dropping a Subscription immediately cancels it"]
pub struct Subscription {
    entries: Vec<SingleSubscription>,
}

impl Subscription {
    pub(crate) fn single(entry: SingleSubscription) -> Self {
        Self {
            entries: vec![entry],
        }
    }

    pub(crate) fn from_entries(entries: Vec<SingleSubscription>) -> Self {
        Self { entries }
    }

    /// 立即取消所有关联订阅
    pub fn unsubscribe(mut self) {
        self.cancel_all();
    }

    fn cancel_all(&mut self) {
        for entry in self.entries.drain(..) {
            entry.cancel();
        }
    }
}

impl Drop for Subscription {
    fn drop(&mut self) {
        self.cancel_all();
    }
}

pub(crate) fn subscribe_list(
    list: &Rc<RefCell<SubscriberList>>,
    callback: Callback,
) -> SingleSubscription {
    list.borrow_mut().insert(callback, Rc::downgrade(list))
}
