use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::graph::Memo;
use crate::signal::Signal;
use crate::subscription::Subscription;

type CleanupFn = Box<dyn FnOnce()>;

pub(crate) struct ScopeInner {
    disposed: Cell<bool>,
    cleanups: RefCell<Vec<CleanupFn>>,
    subscriptions: RefCell<Vec<Subscription>>,
    children: RefCell<Vec<Rc<ScopeInner>>>,
}

impl ScopeInner {
    fn new() -> Self {
        Self {
            disposed: Cell::new(false),
            cleanups: RefCell::new(Vec::new()),
            subscriptions: RefCell::new(Vec::new()),
            children: RefCell::new(Vec::new()),
        }
    }

    pub(crate) fn add_cleanup(&self, cleanup: CleanupFn) {
        if self.disposed.get() {
            cleanup();
        } else {
            self.cleanups.borrow_mut().push(cleanup);
        }
    }

    pub(crate) fn keep_subscription(&self, sub: Subscription) {
        if self.disposed.get() {
            sub.unsubscribe();
        } else {
            self.subscriptions.borrow_mut().push(sub);
        }
    }

    pub(crate) fn dispose(&self) {
        if self.disposed.replace(true) {
            return;
        }
        let children = std::mem::take(&mut *self.children.borrow_mut());
        for child in children.into_iter().rev() {
            child.dispose();
        }
        let subs = std::mem::take(&mut *self.subscriptions.borrow_mut());
        for sub in subs.into_iter().rev() {
            sub.unsubscribe();
        }
        let cleanups = std::mem::take(&mut *self.cleanups.borrow_mut());
        for cleanup in cleanups.into_iter().rev() {
            cleanup();
        }
    }
}

enum CleanupTarget {
    Scope(Rc<ScopeInner>),
    Effect(Vec<CleanupFn>),
    Unscoped,
}

thread_local! {
    static CLEANUP_STACK: RefCell<Vec<CleanupTarget>> = const { RefCell::new(Vec::new()) };
}

struct ScopeRunGuard {
    popped: bool,
}

impl ScopeRunGuard {
    fn push(target: CleanupTarget) -> Self {
        CLEANUP_STACK.with(|stack| stack.borrow_mut().push(target));
        Self { popped: false }
    }

    fn push_scope(inner: Rc<ScopeInner>) -> Self {
        Self::push(CleanupTarget::Scope(inner))
    }

    fn push_unscoped() -> Self {
        Self::push(CleanupTarget::Unscoped)
    }

    fn pop(mut self) {
        self.popped = true;
        CLEANUP_STACK.with(|stack| {
            let _ = stack.borrow_mut().pop();
        });
    }
}

impl Drop for ScopeRunGuard {
    fn drop(&mut self) {
        if !self.popped {
            CLEANUP_STACK.with(|stack| {
                let _ = stack.borrow_mut().pop();
            });
        }
    }
}

pub(crate) struct EffectCleanupGuard {
    popped: bool,
}

impl EffectCleanupGuard {
    pub(crate) fn push() -> Self {
        CLEANUP_STACK.with(|stack| stack.borrow_mut().push(CleanupTarget::Effect(Vec::new())));
        Self { popped: false }
    }

    pub(crate) fn pop(mut self) -> Vec<CleanupFn> {
        self.popped = true;
        CLEANUP_STACK.with(|stack| match stack.borrow_mut().pop() {
            Some(CleanupTarget::Effect(list)) => list,
            _ => Vec::new(),
        })
    }
}

impl Drop for EffectCleanupGuard {
    fn drop(&mut self) {
        if !self.popped {
            let popped = CLEANUP_STACK.with(|stack| stack.borrow_mut().pop());
            if let Some(CleanupTarget::Effect(list)) = popped {
                for cleanup in list.into_iter().rev() {
                    cleanup();
                }
            }
        }
    }
}

pub(crate) fn register_in_active_scope(cleanup: impl FnOnce() + 'static) -> bool {
    let target = CLEANUP_STACK.with(|stack| {
        for entry in stack.borrow().iter().rev() {
            match entry {
                CleanupTarget::Scope(scope) => return Some(Rc::clone(scope)),
                CleanupTarget::Effect(_) => continue,
                CleanupTarget::Unscoped => return None,
            }
        }
        None
    });
    if let Some(scope) = target {
        scope.add_cleanup(Box::new(cleanup));
        true
    } else {
        false
    }
}

/// Runs `f` detached from any enclosing [`Scope`] so signals, memos, and effects created inside
/// `f` live in the root arena instead of being disposed when the outer scope ends.
///
/// Reactive dependency tracking (`with_observer` / `Memo` / `Effect`) is unaffected.
pub fn unscoped<R>(f: impl FnOnce() -> R) -> R {
    let guard = ScopeRunGuard::push_unscoped();
    let result = f();
    guard.pop();
    result
}

/// Registers a cleanup callback on the innermost active [`Effect`](crate::Effect) run or
/// [`Scope`].
///
/// Inside an effect, registered callbacks run in LIFO order before the next re-execution and when
/// the effect is disposed. Inside a [`Scope`], they run in LIFO order when the scope is disposed.
pub fn on_cleanup(f: impl FnOnce() + 'static) {
    let mut cleanup: Option<CleanupFn> = Some(Box::new(f));
    let target = CLEANUP_STACK.with(|stack| {
        let mut stack = stack.borrow_mut();
        match stack.last_mut() {
            Some(CleanupTarget::Effect(list)) => {
                if let Some(cb) = cleanup.take() {
                    list.push(cb);
                }
                None
            }
            Some(CleanupTarget::Scope(scope)) => Some(Rc::clone(scope)),
            Some(CleanupTarget::Unscoped) | None => None,
        }
    });
    if let (Some(scope), Some(cb)) = (target, cleanup) {
        scope.add_cleanup(cb);
    }
}

/// Reactive ownership scope that automatically disposes all registered signals, subscriptions,
/// memos, effects, child scopes, and cleanup callbacks when dropped or explicitly disposed.
pub struct Scope {
    inner: Rc<ScopeInner>,
    owned: bool,
}

impl Scope {
    /// Creates a new root reactive scope.
    pub fn new() -> Self {
        Self {
            inner: Rc::new(ScopeInner::new()),
            owned: true,
        }
    }

    /// Creates a child scope whose lifetime is bound to `self`.
    pub fn child(&self) -> Self {
        let child = Rc::new(ScopeInner::new());
        if self.inner.disposed.get() {
            child.dispose();
        } else {
            self.inner.children.borrow_mut().push(Rc::clone(&child));
        }
        Self {
            inner: child,
            owned: false,
        }
    }

    /// Runs `f` with this scope active so newly created signals, effects, memos, and
    /// [`on_cleanup`] callbacks attach to it automatically.
    pub fn run<R>(&self, f: impl FnOnce() -> R) -> R {
        let guard = ScopeRunGuard::push_scope(Rc::clone(&self.inner));
        let result = f();
        guard.pop();
        result
    }

    /// Creates a [`Signal`] owned by this scope; its arena slot and stored value are freed when
    /// this scope is disposed.
    pub fn create_signal<T: 'static>(&self, value: T) -> Signal<T> {
        Signal::new_in_scope(self, value)
    }

    /// Creates a [`Memo`] owned by this scope; its upstream subscriptions and cached value are
    /// freed when this scope is disposed.
    pub fn create_memo<T: PartialEq + 'static>(
        &self,
        compute: impl Fn() -> T + 'static,
    ) -> Memo<T> {
        Memo::new_in_scope(self, compute)
    }

    /// Attaches a [`Subscription`] to this scope so it is unsubscribed on disposal.
    pub fn keep(&self, sub: Subscription) {
        self.inner.keep_subscription(sub);
    }

    /// Registers a cleanup callback to execute when this scope is disposed.
    pub fn on_cleanup(&self, f: impl FnOnce() + 'static) {
        self.inner.add_cleanup(Box::new(f));
    }

    /// Returns whether this scope has already been disposed.
    pub fn is_disposed(&self) -> bool {
        self.inner.disposed.get()
    }

    /// Explicitly disposes this scope and all resources attached to it.
    pub fn dispose(self) {
        self.inner.dispose();
    }
}

impl Default for Scope {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        if self.owned {
            self.inner.dispose();
        }
    }
}
