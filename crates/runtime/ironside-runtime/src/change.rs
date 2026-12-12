use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::{Rc, Weak};

use ironside_types::WidgetId;

/// 某次 `Runtime::update` 刷新后发生变化的 WidgetId 集合。
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WidgetChanges {
    /// 本次刷新中新增的 WidgetId。
    pub added: HashSet<WidgetId>,
    /// 本次刷新中移除的 WidgetId（包含随父节点级联卸载的后代）。
    pub removed: HashSet<WidgetId>,
    /// 本次刷新中被重建或更新的既有 WidgetId。
    pub rebuilt: HashSet<WidgetId>,
}

impl WidgetChanges {
    /// 若本次刷新没有任何 Widget 变化则返回 `true`。
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty() && self.rebuilt.is_empty()
    }

    /// 合并单次重建的变化并保持 `added` / `removed` / `rebuilt` 两两互斥。
    pub(crate) fn merge(
        &mut self,
        added: impl IntoIterator<Item = WidgetId>,
        removed: impl IntoIterator<Item = WidgetId>,
        rebuilt: impl IntoIterator<Item = WidgetId>,
    ) {
        for id in added {
            self.removed.remove(&id);
            self.rebuilt.remove(&id);
            self.added.insert(id);
        }
        for id in removed {
            self.rebuilt.remove(&id);
            if !self.added.remove(&id) {
                self.removed.insert(id);
            }
        }
        for id in rebuilt {
            if !self.added.contains(&id) && !self.removed.contains(&id) {
                self.rebuilt.insert(id);
            }
        }
    }
}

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

/// 变化通知订阅句柄
///
/// 被销毁（Drop）或显式调用 [`ChangeSubscription::unsubscribe`] 时自动取消订阅。
#[must_use = "dropping a ChangeSubscription immediately cancels it"]
pub struct ChangeSubscription {
    id: ListenerId,
    active: Rc<Cell<bool>>,
    notifier: Weak<RefCell<ChangeNotifierInner>>,
}

impl ChangeSubscription {
    /// 立即取消订阅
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
