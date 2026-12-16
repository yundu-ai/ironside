use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

pub use ironside_core::widget::WidgetChanges;

type ChangeListener = Rc<dyn Fn(&WidgetChanges)>;

#[derive(Clone, Copy, PartialEq, Eq)]
struct ListenerId(u64);

struct ListenerEntry {
    id: ListenerId,
    active: Rc<Cell<bool>>,
    listener: ChangeListener,
}

struct ChangeNotifierInner {
    next_id: u64,
    entries: Vec<ListenerEntry>,
}

impl ChangeNotifierInner {
    fn new() -> Self {
        Self {
            next_id: 1,
            entries: Vec::new(),
        }
    }

    fn insert(
        &mut self,
        listener: ChangeListener,
        notifier: Weak<RefCell<ChangeNotifierInner>>,
    ) -> ChangeSubscription {
        let id = ListenerId(self.next_id);
        self.next_id += 1;
        let active = Rc::new(Cell::new(true));
        self.entries.push(ListenerEntry {
            id,
            active: Rc::clone(&active),
            listener,
        });
        ChangeSubscription {
            id,
            active,
            notifier,
        }
    }

    fn remove(&mut self, id: ListenerId) -> Option<ListenerEntry> {
        self.entries
            .iter()
            .position(|entry| entry.id == id)
            .map(|idx| self.entries.remove(idx))
    }

    fn snapshot(&self) -> Vec<(Rc<Cell<bool>>, ChangeListener)> {
        self.entries
            .iter()
            .map(|entry| (Rc::clone(&entry.active), Rc::clone(&entry.listener)))
            .collect()
    }
}

/// Handle for a change-notification listener; cancels automatically on drop or [`ChangeSubscription::unsubscribe`].
#[must_use = "dropping a ChangeSubscription immediately cancels it"]
pub struct ChangeSubscription {
    id: ListenerId,
    active: Rc<Cell<bool>>,
    notifier: Weak<RefCell<ChangeNotifierInner>>,
}

impl ChangeSubscription {
    pub fn unsubscribe(mut self) {
        self.cancel();
    }

    fn cancel(&mut self) {
        if !self.active.replace(false) {
            return;
        }
        // Release RefMut before dropping the entry in case the listener captures a ChangeSubscription.
        let removed = self
            .notifier
            .upgrade()
            .and_then(|inner| inner.borrow_mut().remove(self.id));
        drop(removed);
    }
}

impl Drop for ChangeSubscription {
    fn drop(&mut self) {
        self.cancel();
    }
}

pub(crate) struct ChangeNotifier {
    inner: Rc<RefCell<ChangeNotifierInner>>,
}

impl ChangeNotifier {
    pub(crate) fn new() -> Self {
        Self {
            inner: Rc::new(RefCell::new(ChangeNotifierInner::new())),
        }
    }

    pub(crate) fn subscribe(
        &self,
        listener: impl Fn(&WidgetChanges) + 'static,
    ) -> ChangeSubscription {
        let weak = Rc::downgrade(&self.inner);
        self.inner.borrow_mut().insert(Rc::new(listener), weak)
    }

    pub(crate) fn notify(&self, changes: &WidgetChanges) {
        if changes.is_empty() {
            return;
        }
        let snapshot = self.inner.borrow().snapshot();
        for (active, listener) in snapshot {
            if active.get() {
                listener(changes);
            }
        }
    }
}
