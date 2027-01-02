use std::fmt;
use std::hash::{Hash, Hasher};
use std::marker::PhantomData;
use std::rc::Rc;

use crate::arena::{self, SlotKey};
use crate::subscription::Subscription;

use super::Signal;
use super::inner::SignalInner;

/// `Copy` read-only handle to a reactive [`Signal`] stored in the thread-local arena.
pub struct ReadSignal<T> {
    pub(crate) key: SlotKey,
    pub(crate) _marker: PhantomData<*const T>,
}

impl<T> Copy for ReadSignal<T> {}

impl<T> Clone for ReadSignal<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> PartialEq for ReadSignal<T> {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl<T> Eq for ReadSignal<T> {}

impl<T> Hash for ReadSignal<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
    }
}

impl<T> fmt::Debug for ReadSignal<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ReadSignal")
            .field("id", &self.key.id)
            .field("generation", &self.key.generation)
            .finish()
    }
}

impl<T> From<Signal<T>> for ReadSignal<T> {
    fn from(sig: Signal<T>) -> Self {
        sig.read_only()
    }
}

impl<T> ReadSignal<T> {
    pub(crate) const fn from_key(key: SlotKey) -> Self {
        Self {
            key,
            _marker: PhantomData,
        }
    }

    /// Returns `true` if the underlying signal slot has been disposed.
    pub fn is_disposed(&self) -> bool {
        !arena::is_alive(self.key)
    }
}

impl<T: 'static> ReadSignal<T> {
    fn inner(&self) -> Option<Rc<SignalInner<T>>> {
        arena::get::<SignalInner<T>>(self.key)
    }

    fn expect_inner(&self, op: &str) -> Rc<SignalInner<T>> {
        self.inner().unwrap_or_else(|| {
            panic!(
                "attempted to {op} a disposed ReadSignal (slot={}, generation={})",
                self.key.id, self.key.generation
            )
        })
    }

    pub fn with<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        self.expect_inner("read").with(f)
    }

    pub fn try_with<R>(&self, f: impl FnOnce(&T) -> R) -> Option<R> {
        self.inner().map(|inner| inner.with(f))
    }

    pub fn with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> R {
        self.expect_inner("read").with_untracked(f)
    }

    pub fn try_with_untracked<R>(&self, f: impl FnOnce(&T) -> R) -> Option<R> {
        self.inner().map(|inner| inner.with_untracked(f))
    }

    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.expect_inner("read").get()
    }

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
}

/// `Copy` write-only handle to a reactive [`Signal`] stored in the thread-local arena.
pub struct WriteSignal<T> {
    pub(crate) key: SlotKey,
    pub(crate) _marker: PhantomData<*mut T>,
}

impl<T> Copy for WriteSignal<T> {}

impl<T> Clone for WriteSignal<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> PartialEq for WriteSignal<T> {
    fn eq(&self, other: &Self) -> bool {
        self.key == other.key
    }
}

impl<T> Eq for WriteSignal<T> {}

impl<T> Hash for WriteSignal<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.key.hash(state);
    }
}

impl<T> fmt::Debug for WriteSignal<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("WriteSignal")
            .field("id", &self.key.id)
            .field("generation", &self.key.generation)
            .finish()
    }
}

impl<T> From<Signal<T>> for WriteSignal<T> {
    fn from(sig: Signal<T>) -> Self {
        sig.write_only()
    }
}

impl<T> WriteSignal<T> {
    pub(crate) const fn from_key(key: SlotKey) -> Self {
        Self {
            key,
            _marker: PhantomData,
        }
    }

    /// Returns `true` if the underlying signal slot has been disposed.
    pub fn is_disposed(&self) -> bool {
        !arena::is_alive(self.key)
    }
}

impl<T: 'static> WriteSignal<T> {
    fn inner(&self) -> Option<Rc<SignalInner<T>>> {
        arena::get::<SignalInner<T>>(self.key)
    }

    fn expect_inner(&self, op: &str) -> Rc<SignalInner<T>> {
        self.inner().unwrap_or_else(|| {
            panic!(
                "attempted to {op} a disposed WriteSignal (slot={}, generation={})",
                self.key.id, self.key.generation
            )
        })
    }

    pub fn set(&self, value: T) {
        self.expect_inner("write").set(value);
    }

    pub fn try_set(&self, value: T) -> bool {
        match self.inner() {
            Some(inner) => {
                inner.set(value);
                true
            }
            None => false,
        }
    }

    pub fn set_if_changed(&self, value: T) -> bool
    where
        T: PartialEq,
    {
        self.expect_inner("write").set_if_changed(value)
    }

    pub fn try_set_if_changed(&self, value: T) -> Option<bool>
    where
        T: PartialEq,
    {
        self.inner().map(|inner| inner.set_if_changed(value))
    }

    pub fn update<R>(&self, f: impl FnOnce(&mut T) -> R) -> R {
        self.expect_inner("update").update(f)
    }

    pub fn try_update<R>(&self, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        self.inner().map(|inner| inner.update(f))
    }

    pub fn update_if_changed(&self, f: impl FnOnce(&mut T) -> bool) -> bool {
        self.expect_inner("update").update_if_changed(f)
    }

    pub fn try_update_if_changed(&self, f: impl FnOnce(&mut T) -> bool) -> Option<bool> {
        self.inner().map(|inner| inner.update_if_changed(f))
    }

    /// Returns a `'static` event callback mutating this signal in place.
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

impl WriteSignal<bool> {
    /// Returns a `'static` event callback toggling this boolean signal.
    pub fn toggler(&self) -> impl Fn() + 'static {
        self.updater(|v| *v = !*v)
    }
}
