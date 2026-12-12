//! Ironside 响应式基础设施
//!
//! 独立的响应式系统，可与 Ironside UI Runtime 通过 Adapter 集成。

use std::cell::RefCell;
use std::rc::Rc;

/// 信号内部状态
struct SignalInner<T> {
    value: T,
    subscribers: Vec<Rc<dyn Fn()>>,
}

/// 响应式信号
#[derive(Clone)]
pub struct Signal<T> {
    inner: Rc<RefCell<SignalInner<T>>>,
}

impl<T> Signal<T> {
    /// 创建新信号
    pub fn new(value: T) -> Self {
        Self {
            inner: Rc::new(RefCell::new(SignalInner {
                value,
                subscribers: Vec::new(),
            })),
        }
    }

    /// 设置新值
    pub fn set(&self, value: T) {
        let mut inner = self.inner.borrow_mut();
        inner.value = value;
        for sub in &inner.subscribers {
            sub();
        }
    }

    /// 获取当前值
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.inner.borrow().value.clone()
    }

    /// 订阅信号变化
    pub fn subscribe(&self, f: Rc<dyn Fn()>) {
        self.inner.borrow_mut().subscribers.push(f);
    }
}

/// 只读信号引用
pub struct ReadSignal<T> {
    inner: Rc<RefCell<SignalInner<T>>>,
}

impl<T> ReadSignal<T> {
    pub fn get(&self) -> T
    where
        T: Clone,
    {
        self.inner.borrow().value.clone()
    }
}

impl<T> Clone for ReadSignal<T> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

/// 只写信号引用
pub struct WriteSignal<T> {
    inner: Rc<RefCell<SignalInner<T>>>,
}

impl<T> WriteSignal<T> {
    pub fn set(&self, value: T) {
        let mut inner = self.inner.borrow_mut();
        inner.value = value;
    }
}

impl<T> Clone for WriteSignal<T> {
    fn clone(&self) -> Self {
        Self {
            inner: self.inner.clone(),
        }
    }
}

/// 创建信号并返回读写引用
pub fn split_signal<T>(sig: Signal<T>) -> (ReadSignal<T>, WriteSignal<T>) {
    (ReadSignal { inner: sig.inner.clone() }, WriteSignal { inner: sig.inner })
}

/// 创建新信号（便捷函数）
pub fn signal<T>(value: T) -> Signal<T> {
    Signal::new(value)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_signal_basic() {
        let sig = Signal::new(5);
        assert_eq!(sig.get(), 5);
        sig.set(10);
        assert_eq!(sig.get(), 10);
    }
}
