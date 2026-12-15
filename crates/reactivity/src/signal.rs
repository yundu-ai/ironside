use std::cell::RefCell;
use std::rc::Rc;

use crate::observer::{ObserverGuard, SignalId, next_signal_id, track_signal_read};
use crate::subscription::{SubscriberList, SubscriberNode, Subscription, subscribe_list};

struct SignalInner<T> {
    id: SignalId,
    value: RefCell<T>,
    subscribers: Rc<RefCell<SubscriberList>>,
}

impl<T> SignalInner<T> {
    fn new(value: T) -> Self {
        Self {
            id: next_signal_id(),
            value: RefCell::new(value),
            subscribers: Rc::new(RefCell::new(SubscriberList::new())),
        }
    }

    fn set(&self, value: T) {
        let old = std::mem::replace(&mut *self.value.borrow_mut(), value);
        drop(old);

        let snapshot = self.subscribers.borrow().snapshot();
        if snapshot.is_empty() {
            return;
        }

        let _pause = ObserverGuard::pause();
        for node in snapshot {
            if node.active.get() {
                (node.callback)();
            }
        }
    }

    fn get(&self) -> T
    where
        T: Clone,
    {
        let value = self.value.borrow().clone();
        track_signal_read(self.id, &self.subscribers);
        value
    }

    fn subscribe(&self, f: impl Fn() + 'static) -> Subscription {
        Subscription::single(subscribe_list(&self.subscribers, SubscriberNode::new(f)))
    }
}

/// 响应式信号
pub struct Signal<T> {
    inner: Rc<SignalInner<T>>,
}

impl<T> Clone for Signal<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Rc::clone(&self.inner),
        }
    }
}

impl<T> Signal<T> {
    /// 创建新信号
    pub fn new(value: T) -> Self {
        Self {
            inner: Rc::new(SignalInner::new(value)),
        }
    }

    /// 设置新值
    pub fn set(&self, value: T) {
        self.inner.set(value);
    }

    /// 获取当前值
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.inner.get()
    }

    /// 订阅信号变化
    pub fn subscribe(&self, f: impl Fn() + 'static) -> Subscription {
        self.inner.subscribe(f)
    }
}

/// 只读信号引用
pub struct ReadSignal<T> {
    inner: Rc<SignalInner<T>>,
}

impl<T> ReadSignal<T> {
    /// 获取当前值
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.inner.get()
    }

    /// 订阅信号变化
    pub fn subscribe(&self, f: impl Fn() + 'static) -> Subscription {
        self.inner.subscribe(f)
    }
}

impl<T> Clone for ReadSignal<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Rc::clone(&self.inner),
        }
    }
}

/// 只写信号引用
pub struct WriteSignal<T> {
    inner: Rc<SignalInner<T>>,
}

impl<T> WriteSignal<T> {
    /// 设置新值
    pub fn set(&self, value: T) {
        self.inner.set(value);
    }
}

impl<T> Clone for WriteSignal<T> {
    fn clone(&self) -> Self {
        Self {
            inner: Rc::clone(&self.inner),
        }
    }
}

/// 分离信号的读写引用
pub fn split_signal<T>(sig: Signal<T>) -> (ReadSignal<T>, WriteSignal<T>) {
    (
        ReadSignal {
            inner: Rc::clone(&sig.inner),
        },
        WriteSignal { inner: sig.inner },
    )
}

/// 创建新信号（便捷函数）
pub fn signal<T>(value: T) -> Signal<T> {
    Signal::new(value)
}
