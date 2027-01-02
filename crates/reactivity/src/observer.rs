use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use crate::graph::{SourceNode, flush_pending, in_batch, queue_observer_callbacks};
use crate::subscription::{
    Callback, SingleSubscription, SubscriberList, SubscriberNode, Subscription, subscribe_list,
};

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) struct SignalId(u64);

impl SignalId {
    #[cfg_attr(not(all(feature = "debug", debug_assertions)), allow(dead_code))]
    pub(crate) const fn as_u64(self) -> u64 {
        self.0
    }
}

pub(crate) struct ActiveObserver {
    on_notify: Callback,
    first_signal: Option<SignalId>,
    extra_signals: Option<HashSet<SignalId>>,
    first_sub: Option<SingleSubscription>,
    extra_subs: Vec<SingleSubscription>,
}

impl ActiveObserver {
    fn new(on_notify: Callback) -> Self {
        Self {
            on_notify,
            first_signal: None,
            extra_signals: None,
            first_sub: None,
            extra_subs: Vec::new(),
        }
    }

    fn try_record_signal(&mut self, id: SignalId) -> Option<Callback> {
        match self.first_signal {
            None => {
                self.first_signal = Some(id);
                Some(Rc::clone(&self.on_notify))
            }
            Some(first) if first == id => None,
            Some(first) => {
                let set = self.extra_signals.get_or_insert_with(|| {
                    let mut s = HashSet::with_capacity(4);
                    s.insert(first);
                    s
                });
                if set.insert(id) {
                    Some(Rc::clone(&self.on_notify))
                } else {
                    None
                }
            }
        }
    }

    fn add_subscription(&mut self, entry: SingleSubscription) {
        if self.first_sub.is_none() {
            self.first_sub = Some(entry);
        } else {
            self.extra_subs.push(entry);
        }
    }

    fn into_subscription(mut self) -> Subscription {
        if self.extra_subs.is_empty() {
            match self.first_sub.take() {
                Some(entry) => Subscription::single(entry),
                None => Subscription::empty(),
            }
        } else {
            let mut all = Vec::with_capacity(self.extra_subs.len() + 1);
            if let Some(first) = self.first_sub.take() {
                all.push(first);
            }
            all.append(&mut self.extra_subs);
            Subscription::from_entries(all)
        }
    }
}

pub(crate) struct TrackedDeps {
    pub(crate) sources: Vec<(Rc<dyn SourceNode>, u64)>,
    seen: HashSet<SignalId>,
}

impl TrackedDeps {
    pub(crate) fn new() -> Self {
        Self {
            sources: Vec::new(),
            seen: HashSet::new(),
        }
    }

    fn record(&mut self, source: Rc<dyn SourceNode>) {
        let id = source.id();
        if self.seen.insert(id) {
            let version = source.version();
            self.sources.push((source, version));
        }
    }
}

pub(crate) enum TrackingFrame {
    Paused,
    Observer(ActiveObserver),
    Graph(TrackedDeps),
}

thread_local! {
    static NEXT_SIGNAL_ID: Cell<u64> = const { Cell::new(1) };
    static OBSERVER_STACK: RefCell<Vec<TrackingFrame>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn next_signal_id() -> SignalId {
    NEXT_SIGNAL_ID.with(|next| {
        let id = next.get();
        next.set(id + 1);
        SignalId(id)
    })
}

pub(crate) struct ObserverGuard {
    popped: bool,
}

impl ObserverGuard {
    fn push(frame: TrackingFrame) -> Self {
        OBSERVER_STACK.with(|stack| stack.borrow_mut().push(frame));
        Self { popped: false }
    }

    pub(crate) fn pause() -> Self {
        Self::push(TrackingFrame::Paused)
    }

    pub(crate) fn push_graph() -> Self {
        Self::push(TrackingFrame::Graph(TrackedDeps::new()))
    }

    fn pop(mut self) -> Option<TrackingFrame> {
        self.popped = true;
        OBSERVER_STACK.with(|stack| stack.borrow_mut().pop())
    }

    pub(crate) fn pop_graph(self) -> Vec<(Rc<dyn SourceNode>, u64)> {
        match self.pop() {
            Some(TrackingFrame::Graph(deps)) => deps.sources,
            _ => Vec::new(),
        }
    }
}

impl Drop for ObserverGuard {
    fn drop(&mut self) {
        if !self.popped {
            // Pop the frame before dropping subscriptions so any signal read during Drop/unwind
            // cannot see a stale frame or re-borrow OBSERVER_STACK.
            let frame = OBSERVER_STACK.with(|stack| stack.borrow_mut().pop());
            if let Some(TrackingFrame::Observer(observer)) = frame {
                drop(observer.into_subscription());
            }
        }
    }
}

pub(crate) fn track_source_read(source: &Rc<dyn SourceNode>) {
    // Release OBSERVER_STACK's RefCell borrow before borrowing subscriber lists.
    let observer_cb = OBSERVER_STACK.with(|stack| {
        let mut stack = stack.borrow_mut();
        match stack.last_mut()? {
            TrackingFrame::Paused => None,
            TrackingFrame::Graph(deps) => {
                deps.record(Rc::clone(source));
                None
            }
            TrackingFrame::Observer(observer) => observer.try_record_signal(source.id()),
        }
    });

    let Some(callback) = observer_cb else {
        return;
    };

    let entry = source.subscribe_observer(callback);

    OBSERVER_STACK.with(|stack| {
        if let Some(TrackingFrame::Observer(observer)) = stack.borrow_mut().last_mut() {
            observer.add_subscription(entry);
        }
    });
}

pub(crate) fn notify_observer_list(signal_id: SignalId, subscribers: &Rc<RefCell<SubscriberList>>) {
    let snapshot = subscribers.borrow().snapshot();
    #[cfg(feature = "debug")]
    {
        ironside_debug::record_reactivity_write(signal_id.as_u64(), snapshot.len());
        ironside_debug::debug_event!(
            ironside_debug::DebugLayer::Reactivity,
            ironside_debug::DebugEventKind::SignalWrite,
            "ui.signal.write",
            format!("signal:{} subscribers={}", signal_id.as_u64(), snapshot.len());
            "signal.id" => signal_id.as_u64(),
            "signal.subscribers" => snapshot.len(),
        );
    }
    let _ = signal_id;

    if snapshot.is_empty() {
        if !in_batch() {
            flush_pending();
        }
        return;
    }

    if in_batch() {
        queue_observer_callbacks(snapshot);
        return;
    }

    let _pause = ObserverGuard::pause();
    for node in snapshot {
        if node.active.get() {
            #[cfg(feature = "debug")]
            ironside_debug::debug_event!(
                ironside_debug::DebugLayer::Reactivity,
                ironside_debug::DebugEventKind::EffectRun,
                "ui.effect.run",
                format!("signal:{} notify subscriber", signal_id.as_u64());
                "signal.id" => signal_id.as_u64(),
            );
            (node.callback)();
        }
    }
    drop(_pause);
    flush_pending();
}

pub(crate) fn subscribe_observer_list(
    subscribers: &Rc<RefCell<SubscriberList>>,
    callback: Callback,
) -> SingleSubscription {
    subscribe_list(subscribers, callback)
}

/// Runs `f` inside an observer scope, tracking all signals and memos read directly during `f`.
///
/// Calls `on_notify` whenever any tracked source changes. Scopes may nest; reads inside an
/// inner scope register only with the innermost active observer.
pub fn with_observer<R>(
    on_notify: impl Fn() + 'static,
    f: impl FnOnce() -> R,
) -> (R, Subscription) {
    let observer = ActiveObserver::new(SubscriberNode::new(on_notify));
    let guard = ObserverGuard::push(TrackingFrame::Observer(observer));
    let result = f();
    let sub = match guard.pop() {
        Some(TrackingFrame::Observer(obs)) => obs.into_subscription(),
        _ => Subscription::empty(),
    };
    (result, sub)
}

/// Runs `f` without tracking any reactive reads in the enclosing observer, memo, or effect.
pub fn untrack<R>(f: impl FnOnce() -> R) -> R {
    let _pause = ObserverGuard::pause();
    f()
}
