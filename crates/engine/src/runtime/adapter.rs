use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::types::WidgetId;
use ironside_reactivity::{Subscription, with_observer};

use crate::{WidgetMap, WidgetSet};

/// 某次组件构建期间自动收集的依赖句柄（对 Runtime 保持不透明）。
pub(crate) struct TrackedDependencies(Subscription);

/// ADR-002 Reactivity ↔ Runtime Adapter
///
/// 隔离 `ironside-reactivity` 细节：在组件构建期间建立观察者作用域，
/// 托管每个 Widget 的订阅生命周期，并将信号变化转换为对应 Widget 的脏标记。
pub(crate) struct ReactiveAdapter {
    dirty: Rc<RefCell<WidgetSet>>,
    subscriptions: WidgetMap<Subscription>,
}

impl ReactiveAdapter {
    pub(crate) fn new() -> Self {
        Self {
            dirty: Rc::new(RefCell::new(WidgetSet::default())),
            subscriptions: WidgetMap::default(),
        }
    }

    pub(crate) fn reserve(&mut self, additional: usize) {
        self.subscriptions.reserve(additional);
    }

    pub(crate) fn track_build<R>(
        &self,
        widget_id: WidgetId,
        build: impl FnOnce() -> R,
    ) -> (R, TrackedDependencies) {
        let dirty = Rc::clone(&self.dirty);
        let (result, subscription) = with_observer(
            move || {
                dirty.borrow_mut().insert(widget_id);
            },
            build,
        );
        (result, TrackedDependencies(subscription))
    }

    pub(crate) fn set_dependencies(&mut self, widget_id: WidgetId, deps: TrackedDependencies) {
        self.subscriptions.insert(widget_id, deps.0);
    }

    pub(crate) fn remove_widget(&mut self, widget_id: WidgetId) {
        self.subscriptions.remove(&widget_id);
        self.dirty.borrow_mut().remove(&widget_id);
    }

    pub(crate) fn dirty_snapshot(&self) -> Vec<WidgetId> {
        self.dirty.borrow().iter().copied().collect()
    }

    pub(crate) fn unmark_dirty(&self, widget_id: WidgetId) {
        self.dirty.borrow_mut().remove(&widget_id);
    }

    pub(crate) fn clear(&mut self) {
        self.subscriptions.clear();
        self.dirty.borrow_mut().clear();
    }
}
