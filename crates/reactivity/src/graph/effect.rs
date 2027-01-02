use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::{PendingTask, SourceNode, next_task_id, schedule_task};
use crate::observer::ObserverGuard;
use crate::scope::{EffectCleanupGuard, register_in_active_scope};
use crate::subscription::{SingleSubscription, SubscriberNode};

struct EffectInner {
    task_id: u64,
    disposed: Cell<bool>,
    dirty: Cell<bool>,
    effect_fn: RefCell<Box<dyn FnMut()>>,
    deps: RefCell<Vec<(Rc<dyn SourceNode>, u64)>>,
    dep_subs: RefCell<Vec<SingleSubscription>>,
    cleanups: RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl EffectInner {
    fn run_cleanups(&self) {
        let cleanups = std::mem::take(&mut *self.cleanups.borrow_mut());
        for cleanup in cleanups.into_iter().rev() {
            cleanup();
        }
    }

    fn execute(self: &Rc<Self>, force: bool) {
        if self.disposed.get() {
            return;
        }
        if !force {
            if !self.dirty.get() {
                return;
            }
            let deps = self.deps.borrow().clone();
            let mut any_changed = false;
            for (source, seen_ver) in deps {
                if source.validate() != seen_ver {
                    any_changed = true;
                    break;
                }
            }
            self.dirty.set(false);
            if !any_changed {
                return;
            }
        } else {
            self.dirty.set(false);
        }

        self.run_cleanups();
        let cleanup_guard = EffectCleanupGuard::push();
        let track_guard = ObserverGuard::push_graph();
        (self.effect_fn.borrow_mut())();
        let new_deps = track_guard.pop_graph();
        let new_cleanups = cleanup_guard.pop();

        #[cfg(feature = "debug")]
        {
            let upstream: Vec<u64> = new_deps.iter().map(|(s, _)| s.id().as_u64()).collect();
            ironside_debug::record_reactivity_recompute(
                ironside_debug::ReactivityNodeKind::Effect,
                self.task_id,
                &upstream,
            );
        }

        if self.disposed.get() {
            for cleanup in new_cleanups.into_iter().rev() {
                cleanup();
            }
            return;
        }

        *self.cleanups.borrow_mut() = new_cleanups;

        let weak_self = Rc::downgrade(self);
        let mark_cb = SubscriberNode::new(move || {
            if let Some(inner) = weak_self.upgrade()
                && !inner.disposed.get()
            {
                inner.dirty.set(true);
                let task: Rc<dyn PendingTask> = Rc::new(EffectTask(inner));
                schedule_task(task);
            }
        });
        let mut new_subs = Vec::with_capacity(new_deps.len());
        for (source, _) in &new_deps {
            new_subs.push(source.subscribe_graph(Rc::clone(&mark_cb)));
        }
        *self.deps.borrow_mut() = new_deps;
        let old_subs = std::mem::replace(&mut *self.dep_subs.borrow_mut(), new_subs);
        drop(old_subs);
    }

    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        self.deps.borrow_mut().clear();
        let old_subs = std::mem::take(&mut *self.dep_subs.borrow_mut());
        drop(old_subs);
        self.run_cleanups();
    }
}

struct EffectTask(Rc<EffectInner>);

impl PendingTask for EffectTask {
    fn task_id(&self) -> u64 {
        self.0.task_id
    }

    fn run(&self) {
        self.0.execute(false);
    }
}

/// Reactive side-effect that automatically tracks dependencies, re-runs glitch-free when they
/// change, and invokes [`on_cleanup`](crate::on_cleanup) callbacks before each re-run or disposal.
pub struct Effect {
    inner: Rc<EffectInner>,
    owned: bool,
}

impl Effect {
    /// Creates and immediately runs a reactive effect.
    ///
    /// When created inside a [`Scope::run`](crate::Scope::run), its lifetime is bound to that
    /// scope. Otherwise, dropping the returned handle disposes the effect.
    pub fn new(f: impl FnMut() + 'static) -> Self {
        let inner = Rc::new(EffectInner {
            task_id: next_task_id(),
            disposed: Cell::new(false),
            dirty: Cell::new(false),
            effect_fn: RefCell::new(Box::new(f)),
            deps: RefCell::new(Vec::new()),
            dep_subs: RefCell::new(Vec::new()),
            cleanups: RefCell::new(Vec::new()),
        });
        inner.execute(true);

        let owned_ref = Rc::clone(&inner);
        let attached_to_scope = register_in_active_scope(move || {
            owned_ref.dispose();
        });

        Self {
            inner,
            owned: !attached_to_scope,
        }
    }

    /// Explicitly disposes this effect, unsubscribing from all dependencies and running cleanups.
    pub fn dispose(self) {
        self.inner.dispose();
    }
}

impl Drop for Effect {
    fn drop(&mut self) {
        if self.owned {
            self.inner.dispose();
        }
    }
}
