//! Unified visual redraw dirty flags and dispatch-scoped deferred timer queue.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::fmt;
use std::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign};
use std::rc::Rc;
use std::time::Duration;

use ironside_core::types::WidgetId;

use super::TimerId;

/// Bitmask recording every visual or structural mutation on [`super::Runtime`] that requires
/// hosts to schedule a redraw (ADR-0022 §3).
#[derive(Clone, Copy, PartialEq, Eq, Default, Hash)]
pub struct RuntimeDirtyFlags(u32);

impl RuntimeDirtyFlags {
    pub const NONE: Self = Self(0);
    /// Widget tree mounted, unmounted, or reconciled with non-empty changes.
    pub const WIDGET_TREE: Self = Self(1 << 0);
    /// Hover, pressed, or disabled interaction state changed for a styled widget.
    pub const INTERACTION_STATE: Self = Self(1 << 1);
    /// Scroll offset, viewport offset, or scrollbar thumb drag state changed.
    pub const SCROLL: Self = Self(1 << 2);
    /// Declarative or imperative style transition started, stepped, or completed.
    pub const TRANSITION: Self = Self(1 << 3);
    /// Overlay stack opened, closed, reordered, or changed spec.
    pub const OVERLAY: Self = Self(1 << 4);
    /// Active keyboard focus target changed.
    pub const FOCUS: Self = Self(1 << 5);
    /// All visual dirty flags combined.
    pub const ALL: Self = Self(
        Self::WIDGET_TREE.0
            | Self::INTERACTION_STATE.0
            | Self::SCROLL.0
            | Self::TRANSITION.0
            | Self::OVERLAY.0
            | Self::FOCUS.0,
    );

    pub const fn empty() -> Self {
        Self::NONE
    }

    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    pub const fn contains(self, other: Self) -> bool {
        (self.0 & other.0) == other.0
    }

    pub const fn intersects(self, other: Self) -> bool {
        (self.0 & other.0) != 0
    }

    pub const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }

    pub fn insert(&mut self, other: Self) {
        self.0 |= other.0;
    }

    pub fn remove(&mut self, other: Self) {
        self.0 &= !other.0;
    }

    /// Returns `true` when layout synchronization/recomputation is required before painting.
    pub const fn needs_layout(self) -> bool {
        self.intersects(Self::WIDGET_TREE.union(Self::OVERLAY))
    }

    /// Returns `true` when hosts must render a new frame.
    pub const fn needs_redraw(self) -> bool {
        !self.is_empty()
    }
}

impl BitOr for RuntimeDirtyFlags {
    type Output = Self;

    fn bitor(self, rhs: Self) -> Self::Output {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for RuntimeDirtyFlags {
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for RuntimeDirtyFlags {
    type Output = Self;

    fn bitand(self, rhs: Self) -> Self::Output {
        Self(self.0 & rhs.0)
    }
}

impl BitAndAssign for RuntimeDirtyFlags {
    fn bitand_assign(&mut self, rhs: Self) {
        self.0 &= rhs.0;
    }
}

impl fmt::Debug for RuntimeDirtyFlags {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_empty() {
            return f.write_str("RuntimeDirtyFlags(NONE)");
        }
        let mut first = true;
        f.write_str("RuntimeDirtyFlags(")?;
        for (flag, name) in [
            (Self::WIDGET_TREE, "WIDGET_TREE"),
            (Self::INTERACTION_STATE, "INTERACTION_STATE"),
            (Self::SCROLL, "SCROLL"),
            (Self::TRANSITION, "TRANSITION"),
            (Self::OVERLAY, "OVERLAY"),
            (Self::FOCUS, "FOCUS"),
        ] {
            if self.contains(flag) {
                if !first {
                    f.write_str(" | ")?;
                }
                f.write_str(name)?;
                first = false;
            }
        }
        f.write_str(")")
    }
}

pub(crate) struct DeferredTimerEntry {
    pub(crate) handle: u64,
    pub(crate) owner: Option<WidgetId>,
    pub(crate) deadline: Duration,
    pub(crate) callback: Box<dyn FnOnce()>,
}

#[derive(Default)]
pub(crate) struct DeferredTimerQueue {
    pending: Vec<DeferredTimerEntry>,
    pending_cancels: Vec<u64>,
    active_clock_timers: HashMap<u64, (Option<WidgetId>, TimerId)>,
}

impl DeferredTimerQueue {
    pub(crate) fn clear(&mut self) {
        self.pending.clear();
        self.pending_cancels.clear();
        self.active_clock_timers.clear();
    }

    pub(crate) fn earliest_pending_deadline(&self) -> Option<Duration> {
        self.pending.iter().map(|e| e.deadline).min()
    }

    pub(crate) fn take_expired_pending(&mut self, now: Duration) -> Vec<DeferredTimerEntry> {
        let mut expired = Vec::new();
        let mut remaining = Vec::with_capacity(self.pending.len());
        for entry in self.pending.drain(..) {
            if entry.deadline <= now {
                expired.push(entry);
            } else {
                remaining.push(entry);
            }
        }
        self.pending = remaining;
        expired
    }

    pub(crate) fn take_pending_ops(&mut self) -> (Vec<u64>, Vec<DeferredTimerEntry>) {
        (
            std::mem::take(&mut self.pending_cancels),
            std::mem::take(&mut self.pending),
        )
    }

    pub(crate) fn register_clock_timer(
        &mut self,
        handle: u64,
        owner: Option<WidgetId>,
        timer_id: TimerId,
    ) {
        self.active_clock_timers.insert(handle, (owner, timer_id));
    }

    pub(crate) fn remove_clock_timer(&mut self, handle: u64) -> Option<TimerId> {
        self.active_clock_timers.remove(&handle).map(|(_, id)| id)
    }

    pub(crate) fn remove_for_widget(&mut self, widget_id: WidgetId) -> Vec<TimerId> {
        self.pending.retain(|e| e.owner != Some(widget_id));
        let mut cancelled = Vec::new();
        self.active_clock_timers.retain(|_, (owner, timer_id)| {
            if *owner == Some(widget_id) {
                cancelled.push(*timer_id);
                false
            } else {
                true
            }
        });
        cancelled
    }
}

struct ActiveTimerContext {
    queue: Rc<RefCell<DeferredTimerQueue>>,
    now: Duration,
    current_widget: Option<WidgetId>,
}

thread_local! {
    static NEXT_DEFERRED_HANDLE: Cell<u64> = const { Cell::new(1) };
    static ACTIVE_TIMER_CTX: RefCell<Option<ActiveTimerContext>> = const { RefCell::new(None) };
}

fn next_deferred_handle() -> u64 {
    NEXT_DEFERRED_HANDLE.with(|cell| {
        let id = cell.get();
        cell.set(id.saturating_add(1).max(1));
        id
    })
}

/// Panic-safe RAII guard binding the currently dispatching `Runtime`'s deferred timer queue.
pub(crate) struct DeferredTimerScope {
    prev: Option<ActiveTimerContext>,
}

impl DeferredTimerScope {
    pub(crate) fn enter(queue: &Rc<RefCell<DeferredTimerQueue>>, now: Duration) -> Self {
        let prev = ACTIVE_TIMER_CTX.with(|slot| {
            slot.borrow_mut().replace(ActiveTimerContext {
                queue: Rc::clone(queue),
                now,
                current_widget: None,
            })
        });
        Self { prev }
    }
}

impl Drop for DeferredTimerScope {
    fn drop(&mut self) {
        let prev = self.prev.take();
        ACTIVE_TIMER_CTX.with(|slot| {
            *slot.borrow_mut() = prev;
        });
    }
}

/// Scopes `current_widget` while invoking event handlers on a single widget during dispatch.
pub(crate) struct ActiveWidgetScope {
    prev: Option<WidgetId>,
}

impl ActiveWidgetScope {
    pub(crate) fn enter(widget_id: WidgetId) -> Self {
        let prev = ACTIVE_TIMER_CTX.with(|slot| {
            slot.borrow_mut()
                .as_mut()
                .and_then(|ctx| ctx.current_widget.replace(widget_id))
        });
        Self { prev }
    }
}

impl Drop for ActiveWidgetScope {
    fn drop(&mut self) {
        let prev = self.prev;
        ACTIVE_TIMER_CTX.with(|slot| {
            if let Some(ctx) = slot.borrow_mut().as_mut() {
                ctx.current_widget = prev;
            }
        });
    }
}

/// Schedules a Sans-I/O timer on the currently dispatching [`super::Runtime`], if any.
pub(crate) fn schedule_in_active_runtime(
    delay: Duration,
    callback: impl FnOnce() + 'static,
) -> Option<u64> {
    ACTIVE_TIMER_CTX.with(|slot| {
        let binding = slot.borrow();
        let ctx = binding.as_ref()?;
        let handle = next_deferred_handle();
        let deadline = ctx.now.saturating_add(delay);
        ctx.queue.borrow_mut().pending.push(DeferredTimerEntry {
            handle,
            owner: ctx.current_widget,
            deadline,
            callback: Box::new(callback),
        });
        Some(handle)
    })
}

/// Schedules a Sans-I/O timer on the currently active [`super::Runtime`], if any.
pub fn schedule_deferred_timer(delay: Duration, callback: impl FnOnce() + 'static) -> Option<u64> {
    schedule_in_active_runtime(delay, callback)
}

/// Schedules a Sans-I/O timer on the currently active [`super::Runtime`] without binding its
/// lifetime to a transient child widget (so child rebuilds during animation never cancel it).
pub fn schedule_unowned_timer(delay: Duration, callback: impl FnOnce() + 'static) -> Option<u64> {
    ACTIVE_TIMER_CTX.with(|slot| {
        let binding = slot.borrow();
        let ctx = binding.as_ref()?;
        let handle = next_deferred_handle();
        let deadline = ctx.now.saturating_add(delay);
        ctx.queue.borrow_mut().pending.push(DeferredTimerEntry {
            handle,
            owner: None,
            deadline,
            callback: Box::new(callback),
        });
        Some(handle)
    })
}

/// Cancels a timer previously scheduled via [`schedule_deferred_timer`].
pub fn cancel_deferred_timer(handle: u64) {
    cancel_in_active_runtime(handle);
}

#[derive(Clone, Copy)]
pub(crate) enum PointerCaptureOp {
    Capture(u64, WidgetId),
    Release(u64),
}

thread_local! {
    static PENDING_POINTER_CAPTURES: RefCell<Vec<PointerCaptureOp>> = const { RefCell::new(Vec::new()) };
}

/// Requests pointer capture for `widget_id` on `pointer_id` during event dispatch.
pub fn request_pointer_capture(pointer_id: u64, widget_id: WidgetId) {
    PENDING_POINTER_CAPTURES.with(|ops| {
        ops.borrow_mut()
            .push(PointerCaptureOp::Capture(pointer_id, widget_id));
    });
}

/// Releases pointer capture for `pointer_id` during event dispatch.
pub fn release_pointer_capture(pointer_id: u64) {
    PENDING_POINTER_CAPTURES.with(|ops| {
        ops.borrow_mut().push(PointerCaptureOp::Release(pointer_id));
    });
}

pub(crate) fn take_pending_pointer_captures() -> Vec<PointerCaptureOp> {
    PENDING_POINTER_CAPTURES.with(|ops| std::mem::take(&mut *ops.borrow_mut()))
}

/// Cancels a timer previously scheduled via [`schedule_in_active_runtime`].
pub(crate) fn cancel_in_active_runtime(handle: u64) {
    ACTIVE_TIMER_CTX.with(|slot| {
        let binding = slot.borrow();
        let Some(ctx) = binding.as_ref() else {
            return;
        };
        let mut q = ctx.queue.borrow_mut();
        q.pending.retain(|e| e.handle != handle);
        q.pending_cancels.push(handle);
    });
}

impl super::Runtime {
    pub(crate) fn mark_dirty(&mut self, flags: RuntimeDirtyFlags) {
        self.dirty_flags.insert(flags);
    }

    /// Returns the accumulated visual dirty flags since the last [`Self::take_dirty_flags`].
    pub fn dirty_flags(&self) -> RuntimeDirtyFlags {
        let mut flags = self.dirty_flags;
        if self.transitions.is_dirty() {
            flags.insert(RuntimeDirtyFlags::TRANSITION);
        }
        flags
    }

    /// Returns `true` whenever any visual or structural state changed since the last frame flush.
    pub fn has_visual_dirty(&self) -> bool {
        self.dirty_flags().needs_redraw()
    }

    /// Returns and clears all accumulated visual dirty flags.
    pub fn take_dirty_flags(&mut self) -> RuntimeDirtyFlags {
        let mut flags = std::mem::replace(&mut self.dirty_flags, RuntimeDirtyFlags::NONE);
        if self.transitions.take_dirty() {
            flags.insert(RuntimeDirtyFlags::TRANSITION);
        }
        flags
    }

    pub(crate) fn flush_deferred_timers(&mut self) {
        let (cancels, pending) = self.deferred_timers.borrow_mut().take_pending_ops();
        for handle in cancels {
            if let Some(timer_id) = self.deferred_timers.borrow_mut().remove_clock_timer(handle) {
                self.clock.cancel(timer_id);
            }
        }
        for entry in pending {
            let queue_ref = Rc::clone(&self.deferred_timers);
            let handle = entry.handle;
            let owner = entry.owner;
            let cb = entry.callback;
            let timer_id = self.clock.schedule_at(entry.deadline, move || {
                queue_ref.borrow_mut().remove_clock_timer(handle);
                cb();
            });
            self.deferred_timers
                .borrow_mut()
                .register_clock_timer(handle, owner, timer_id);
        }
    }

    pub(crate) fn cancel_deferred_timers_for_widget(&mut self, widget_id: WidgetId) {
        let cancelled = self
            .deferred_timers
            .borrow_mut()
            .remove_for_widget(widget_id);
        for timer_id in cancelled {
            self.clock.cancel(timer_id);
        }
    }
}
