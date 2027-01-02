mod handles;
mod inner;

use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::rc::Rc;

use crate::arena::{self, SlotKey};
use crate::scope::{Scope, register_in_active_scope};
use crate::subscription::Subscription;

pub use handles::{ReadSignal, WriteSignal};
use inner::SignalInner;

/// `Copy` generational handle to a reactive signal stored in the thread-local arena.
///
/// Copying a `Signal<T>` never requires `T: Copy` and never clones `T`; closures can capture the
/// same handle directly without `.clone()`.
pub struct Signal<T> {
    pub(crate) key: SlotKey,
    _marker: PhantomData<*mut T>,
}

impl<T> Copy for Signal<T> {}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> PartialEq for Signal<T> {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl<T> Eq for Signal<T> {}

impl<T> Hash for Signal<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
    }
}

impl<T> fmt::Debug for Signal<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Signal")
            .field("id", &self.key.id)
            .field("generation", &self.key.generation)
            .finish()
    }
}

impl<T> Signal<T> {
    /// Returns a `Copy` read-only handle to this signal.
    pub const fn read_only(&self) -> ReadSignal<T> {
        ReadSignal::from_key(self.key)
    }

    /// Returns a `Copy` write-only handle to this signal.
    pub const fn write_only(&self) -> WriteSignal<T> {
        WriteSignal::from_key(self.key)
    }

    /// Splits this signal into `(ReadSignal<T>, WriteSignal<T>)` handles.
    pub const fn split(self) -> (ReadSignal<T>, WriteSignal<T>) {
        (self.read_only(), self.write_only())
    }

    /// Returns `true` if this signal's arena slot has been disposed.
    pub fn is_disposed(&self) -> bool {
        !arena::is_alive(self.key)
    }

    /// Explicitly disposes this signal, freeing its arena slot, stored value, and subscribers.
    ///
    /// Subsequent calls on the same handle or copies of it are safe no-ops.
    pub fn dispose(self) {
        let _ = arena::remove(self.key);
    }
}

impl<T: 'static> Signal<T> {
    /// Creates a new reactive signal.
    ///
    /// When called inside an active [`Scope::run`], the signal automatically attaches to that
    /// scope and is disposed when the scope ends. Outside any scope, it lives in the root arena
    /// until [`Signal::dispose`] is called.
    pub fn new(value: T) -> Self {
        let key = arena::alloc(Rc::new(SignalInner::new(value)));
        let _ = register_in_active_scope(move || {
            let _ = arena::remove(key);
        });
        Self {
            key,
            _marker: PhantomData,
        }
    }

    /// Creates a signal in the root arena without attaching to any enclosing [`Scope`].
    ///
    /// Use this for process- or thread-lifetime global singletons (e.g. `thread_local!` theme
    /// signals) that may be lazily initialized inside a transient component build scope.
    pub fn new_unscoped(value: T) -> Self {
        let key = arena::alloc(Rc::new(SignalInner::new(value)));
        Self {
            key,
            _marker: PhantomData,
        }
    }

    /// Creates a signal explicitly owned by `scope`, regardless of the current active scope.
    pub fn new_in_scope(scope: &Scope, value: T) -> Self {
        let key = arena::alloc(Rc::new(SignalInner::new(value)));
        scope.on_cleanup(move || {
            let _ = arena::remove(key);
        });
        Self {
            key,
            _marker: PhantomData,
        }
    }

    fn inner(&self) -> Option<Rc<SignalInner<T>>> {
        arena::get::<SignalInner<T>>(self.key)
    }

    fn expect_inner(&self, op: &str) -> Rc<SignalInner<T>> {
        self.inner().unwrap_or_else(|| {
            panic!(
                "attempted to {op} a disposed Signal (slot={}, generation={})",
                self.key.id, self.key.generation
            )
        })
    }

    pub fn set(&self, value: T) {
        self.expect_inner("write").set(value);
    }

    /// Replaces the stored value if alive; returns `false` if this signal has been disposed.
    pub fn try_set(&self, value: T) -> bool {
        match self.inner() {
            Some(inner) => {
                inner.set(value);
                true
            }
            None => false,
        }
    }

    /// Replaces the value and notifies subscribers only when `value != current`.
    pub fn set_if_changed(&self, value: T) -> bool
    where
        T: PartialEq,
    {
        self.expect_inner("write").set_if_changed(value)
    }

    /// Like [`Signal::set_if_changed`], returning `None` if this signal has been disposed.
    pub fn try_set_if_changed(&self, value: T) -> Option<bool>
    where
        T: PartialEq,
    {
        self.inner().map(|inner| inner.set_if_changed(value))
    }

    /// Mutates the stored value in place without cloning and notifies subscribers.
    pub fn update<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        self.expect_inner("update").update(f)
    }

    /// Like [`Signal::update`], returning `None` if this signal has been disposed.
    pub fn try_update<R>(&self, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        self.inner().map(|inner| inner.update(f))
    }

    /// Mutates the stored value in place and notifies subscribers only when `f` returns `true`.
    pub fn update_if_changed(&self, f: impl FnOnce(&mut T) -> bool) -> bool {
        self.expect_inner("update").update_if_changed(f)
    }

    /// Like [`Signal::update_if_changed`], returning `None` if this signal has been disposed.
    pub fn try_update_if_changed(&self, f: impl FnOnce(&mut T) -> bool) -> Option<bool> {
        self.inner().map(|inner| inner.update_if_changed(f))
    }

    /// Borrows the stored value without cloning and tracks this read in the active observer/graph.
    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        self.expect_inner("read").with(f)
    }

    /// Like [`Signal::with`], returning `None` if this signal has been disposed.
    pub fn try_with<R>(&self, f: impl FnOnce(&T) -> R) -> Option<R> {
        self.inner().map(|inner| inner.with(f))
    }

    /// Borrows the stored value without cloning and without registering a reactive dependency.
    pub fn with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        self.expect_inner("read").with_untracked(f)
    }

    /// Like [`Signal::with_untracked`], returning `None` if this signal has been disposed.
    pub fn try_with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> Option<R> {
        self.inner().map(|inner| inner.with_untracked(f))
    }

    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.expect_inner("read").get()
    }

    /// Like [`Signal::get`], returning `None` if this signal has been disposed.
    pub fn try_get(&self) -> Option<T>
    where
        T: Clone,
    {
        self.inner().map(|inner| inner.get())
    }

    pub fn get_untracked(&self) -> T
    where
        T: Clone,
    {
        self.expect_inner("read").get_untracked()
    }

    /// Like [`Signal::get_untracked`], returning `None` if this signal has been disposed.
    pub fn try_get_untracked(&self) -> Option<T>
    where
        T: Clone,
    {
        self.inner().map(|inner| inner.get_untracked())
    }

    pub fn subscribe(&self, f: impl Fn() + 'static) -> Subscription {
        match self.inner() {
            Some(inner) => inner.subscribe(f),
            None => Subscription::empty(),
        }
    }

    /// Returns a `'static` event callback mutating this signal in place without manual cloning.
    pub fn updater(&self, f: impl Fn(&mut T) + 'static) -> impl Fn() + 'static {
        let sig = *self;
        move || {
            let _ = sig.try_update(|v| f(v));
        }
    }

    /// Returns a `'static` event callback setting this signal to `value`.
    pub fn setter(&self, value: T) -> impl Fn() + 'static
    where
        T: Clone,
    {
        let sig = *self;
        move || {
            let _ = sig.try_set(value.clone());
        }
    }
}

impl Signal<bool> {
    /// Returns a `'static` event callback toggling this boolean signal.
    pub fn toggler(&self) -> impl Fn() + 'static {
        self.updater(|v| *v = !*v)
    }
}

pub fn split_signal<T>(sig: Signal<T>) -> (ReadSignal<T>, WriteSignal<T>) {
    sig.split()
}

pub fn signal<T: 'static>(value: T) -> Signal<T> {
    Signal::new(value)
}
