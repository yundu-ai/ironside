use std::cell::{Cell, RefCell};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::rc::{Rc, Weak};

use super::{PendingTask, SourceNode, next_task_id, schedule_task};
use crate::arena::{self, SlotKey};
use crate::observer::{
    ObserverGuard, SignalId, next_signal_id, subscribe_observer_list, track_source_read,
};
use crate::scope::{Scope, register_in_active_scope};
use crate::subscription::{
    Callback, SingleSubscription, SubscriberList, SubscriberNode, Subscription, subscribe_list,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum NodeState {
    Clean,
    Check,
    Dirty,
}

type ComputeFn<T> = Rc<dyn Fn() -> T>;

struct MemoInner<T> {
    id: SignalId,
    observer_task_id: u64,
    state: Cell<NodeState>,
    version: Cell<u64>,
    last_notified_version: Cell<u64>,
    disposed: Cell<bool>,
    compute: RefCell<Option<ComputeFn<T>>>,
    value: RefCell<Option<T>>,
    deps: RefCell<Vec<(Rc<dyn SourceNode>, u64)>>,
    dep_subs: RefCell<Vec<SingleSubscription>>,
    graph_subs: Rc<RefCell<SubscriberList>>,
    observer_subs: Rc<RefCell<SubscriberList>>,
}

impl<T: PartialEq + 'static> MemoInner<T> {
    fn mark_state(self: &Rc<Self>, next: NodeState) {
        if self.disposed.get() {
            return;
        }
        let prev = self.state.get();
        let upgraded = match (prev, next) {
            (NodeState::Dirty, _) => false,
            (NodeState::Check, NodeState::Check) => false,
            _ => {
                self.state.set(next);
                true
            }
        };
        if !upgraded {
            return;
        }

        let snapshot = self.graph_subs.borrow().snapshot();
        for node in snapshot {
            if node.active.get() {
                (node.callback)();
            }
        }

        if !self.observer_subs.borrow().is_empty() {
            let task: Rc<dyn PendingTask> = Rc::new(MemoObserverTask {
                task_id: self.observer_task_id,
                memo: Rc::downgrade(self),
            });
            schedule_task(task);
        }
    }

    fn ensure_valid(self: &Rc<Self>) -> u64 {
        if self.disposed.get() {
            return self.version.get();
        }
        match self.state.get() {
            NodeState::Clean => return self.version.get(),
            NodeState::Check => {
                let deps = self.deps.borrow().clone();
                let mut changed = false;
                for (source, seen_ver) in deps {
                    if source.validate() != seen_ver {
                        changed = true;
                        break;
                    }
                }
                if !changed {
                    self.state.set(NodeState::Clean);
                    return self.version.get();
                }
                self.state.set(NodeState::Dirty);
            }
            NodeState::Dirty => {}
        }

        let Some(compute) = self.compute.borrow().as_ref().map(Rc::clone) else {
            return self.version.get();
        };

        let guard = ObserverGuard::push_graph();
        let new_value = compute();
        let new_deps = guard.pop_graph();

        #[cfg(feature = "debug")]
        {
            let upstream: Vec<u64> = new_deps.iter().map(|(s, _)| s.id().as_u64()).collect();
            ironside_debug::record_reactivity_recompute(
                ironside_debug::ReactivityNodeKind::Memo,
                self.id.as_u64(),
                &upstream,
            );
        }

        if self.disposed.get() {
            return self.version.get();
        }

        let weak_self = Rc::downgrade(self);
        let mark_cb = SubscriberNode::new(move || {
            if let Some(inner) = weak_self.upgrade() {
                inner.mark_state(NodeState::Check);
            }
        });
        let mut new_subs = Vec::with_capacity(new_deps.len());
        for (source, _) in &new_deps {
            new_subs.push(source.subscribe_graph(Rc::clone(&mark_cb)));
        }
        *self.deps.borrow_mut() = new_deps;
        let old_subs = std::mem::replace(&mut *self.dep_subs.borrow_mut(), new_subs);
        drop(old_subs);

        let value_changed = {
            let mut slot = self.value.borrow_mut();
            match slot.as_ref() {
                Some(old) if *old == new_value => false,
                _ => {
                    *slot = Some(new_value);
                    true
                }
            }
        };
        if value_changed {
            self.version.set(self.version.get().wrapping_add(1));
        }
        self.state.set(NodeState::Clean);
        self.version.get()
    }

    fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        self.deps.borrow_mut().clear();
        let old_subs = std::mem::take(&mut *self.dep_subs.borrow_mut());
        let old_val = self.value.borrow_mut().take();
        let old_compute = self.compute.borrow_mut().take();
        drop(old_subs);
        drop(old_val);
        drop(old_compute);
    }
}

struct MemoObserverTask<T: PartialEq + 'static> {
    task_id: u64,
    memo: Weak<MemoInner<T>>,
}

impl<T: PartialEq + 'static> PendingTask for MemoObserverTask<T> {
    fn task_id(&self) -> u64 {
        self.task_id
    }

    fn run(&self) {
        let Some(inner) = self.memo.upgrade() else {
            return;
        };
        if inner.disposed.get() {
            return;
        }
        let ver = inner.ensure_valid();
        if ver != inner.last_notified_version.get() {
            inner.last_notified_version.set(ver);
            let snapshot = inner.observer_subs.borrow().snapshot();
            let _pause = ObserverGuard::pause();
            for node in snapshot {
                if node.active.get() {
                    (node.callback)();
                }
            }
        }
    }
}

struct MemoSource<T: PartialEq + 'static>(Rc<MemoInner<T>>);

impl<T: PartialEq + 'static> SourceNode for MemoSource<T> {
    fn id(&self) -> SignalId {
        self.0.id
    }

    fn version(&self) -> u64 {
        self.0.version.get()
    }

    fn validate(&self) -> u64 {
        self.0.ensure_valid()
    }

    fn subscribe_graph(&self, callback: Callback) -> SingleSubscription {
        subscribe_list(&self.0.graph_subs, callback)
    }

    fn subscribe_observer(&self, callback: Callback) -> SingleSubscription {
        subscribe_observer_list(&self.0.observer_subs, callback)
    }
}

/// `Copy` generational handle to a glitch-free, equality-gated derived computation cached across
/// reads.
pub struct Memo<T: PartialEq + 'static> {
    pub(crate) key: SlotKey,
    _marker: PhantomData<*const T>,
}

impl<T: PartialEq + 'static> Copy for Memo<T> {}

impl<T: PartialEq + 'static> Clone for Memo<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T: PartialEq + 'static> PartialEq for Memo<T> {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl<T: PartialEq + 'static> Eq for Memo<T> {}

impl<T: PartialEq + 'static> Hash for Memo<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
    }
}

impl<T: PartialEq + 'static> fmt::Debug for Memo<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Memo")
            .field("id", &self.key.id)
            .field("generation", &self.key.generation)
            .finish()
    }
}

impl<T: PartialEq + 'static> Memo<T> {
    fn alloc_inner(compute: impl Fn() -> T + 'static) -> SlotKey {
        let inner = Rc::new(MemoInner {
            id: next_signal_id(),
            observer_task_id: next_task_id(),
            state: Cell::new(NodeState::Dirty),
            version: Cell::new(0),
            last_notified_version: Cell::new(0),
            disposed: Cell::new(false),
            compute: RefCell::new(Some(Rc::new(compute))),
            value: RefCell::new(None),
            deps: RefCell::new(Vec::new()),
            dep_subs: RefCell::new(Vec::new()),
            graph_subs: Rc::new(RefCell::new(SubscriberList::new())),
            observer_subs: Rc::new(RefCell::new(SubscriberList::new())),
        });
        let ver = inner.ensure_valid();
        inner.last_notified_version.set(ver);
        arena::alloc(inner)
    }

    fn dispose_key(key: SlotKey) {
        if let Some(inner) = arena::remove_typed::<MemoInner<T>>(key) {
            inner.dispose();
        }
    }

    /// Creates a new derived memo. Automatically detaches upstream dependencies and frees its
    /// cached value when an enclosing [`Scope`](crate::Scope) is disposed.
    pub fn new(compute: impl Fn() -> T + 'static) -> Self {
        let key = Self::alloc_inner(compute);
        let _ = register_in_active_scope(move || Self::dispose_key(key));
        Self {
            key,
            _marker: PhantomData,
        }
    }

    /// Creates a derived memo detached from any enclosing [`Scope`].
    pub fn new_unscoped(compute: impl Fn() -> T + 'static) -> Self {
        Self {
            key: Self::alloc_inner(compute),
            _marker: PhantomData,
        }
    }

    /// Creates a derived memo explicitly owned by `scope`.
    pub fn new_in_scope(scope: &Scope, compute: impl Fn() -> T + 'static) -> Self {
        let key = Self::alloc_inner(compute);
        scope.on_cleanup(move || Self::dispose_key(key));
        Self {
            key,
            _marker: PhantomData,
        }
    }

    fn inner(&self) -> Option<Rc<MemoInner<T>>> {
        arena::get::<MemoInner<T>>(self.key)
    }

    fn expect_inner(&self, op: &str) -> Rc<MemoInner<T>> {
        self.inner().unwrap_or_else(|| {
            panic!(
                "attempted to {op} a disposed Memo (slot={}, generation={})",
                self.key.id, self.key.generation
            )
        })
    }

    /// Returns `true` if this memo has been disposed.
    pub fn is_disposed(&self) -> bool {
        !arena::is_alive(self.key)
    }

    /// Explicitly disposes this memo, unsubscribing from upstream sources and freeing its value.
    pub fn dispose(self) {
        Self::dispose_key(self.key);
    }

    /// Borrows the current memoized value without cloning it, tracking this memo as a dependency.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let inner = self.expect_inner("read");
        Self::with_inner(&inner, f, true)
    }

    /// Like [`Memo::with`], returning `None` if this memo has been disposed.
    pub fn try_with<R>(&self, f: impl FnOnce(&T) -> R) -> Option<R> {
        let inner = self.inner()?;
        Some(Self::with_inner(&inner, f, true))
    }

    /// Borrows the current memoized value without registering a reactive dependency.
    pub fn with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        let inner = self.expect_inner("read");
        Self::with_inner(&inner, f, false)
    }

    /// Like [`Memo::with_untracked`], returning `None` if this memo has been disposed.
    pub fn try_with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> Option<R> {
        let inner = self.inner()?;
        Some(Self::with_inner(&inner, f, false))
    }

    fn with_inner<R>(inner: &Rc<MemoInner<T>>, f: impl FnOnce(&T) -> R, track: bool) -> R {
        inner.ensure_valid();
        let result = {
            let guard = inner.value.borrow();
            let val = guard.as_ref().expect("memo value initialized");
            f(val)
        };
        if track {
            let source: Rc<dyn SourceNode> = Rc::new(MemoSource(Rc::clone(inner)));
            track_source_read(&source);
        }
        result
    }

    /// Returns a cloned copy of the current memoized value, tracking this memo as a dependency.
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.with(Clone::clone)
    }

    /// Like [`Memo::get`], returning `None` if this memo has been disposed.
    pub fn try_get(&self) -> Option<T>
    where
        T: Clone,
    {
        self.try_with(Clone::clone)
    }

    /// Returns a cloned copy of the current memoized value without registering a dependency.
    pub fn get_untracked(&self) -> T
    where
        T: Clone,
    {
        self.with_untracked(Clone::clone)
    }

    /// Like [`Memo::get_untracked`], returning `None` if this memo has been disposed.
    pub fn try_get_untracked(&self) -> Option<T>
    where
        T: Clone,
    {
        self.try_with_untracked(Clone::clone)
    }

    /// Subscribes to changes in this memo's computed value.
    pub fn subscribe(&self, f: impl Fn() + 'static) -> Subscription {
        match self.inner() {
            Some(inner) => {
                Subscription::single(subscribe_list(&inner.observer_subs, SubscriberNode::new(f)))
            }
            None => Subscription::empty(),
        }
    }
}
