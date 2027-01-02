//! Thread-safe 1-slot conflating mailbox and consecutive error tracker for decoupled rendering.

use std::sync::{Arc, Condvar, Mutex};

use super::{RenderFrameSnapshot, RenderThreadStats, RenderThreadStatus};

#[derive(Debug)]
struct MailboxState {
    pending: Option<RenderFrameSnapshot>,
    submitted_frames: u64,
    rendered_frames: u64,
    dropped_frames: u64,
    last_rendered_frame_id: Option<u64>,
    status: RenderThreadStatus,
    closed: bool,
}

impl MailboxState {
    fn new() -> Self {
        Self {
            pending: None,
            submitted_frames: 0,
            rendered_frames: 0,
            dropped_frames: 0,
            last_rendered_frame_id: None,
            status: RenderThreadStatus::Running,
            closed: false,
        }
    }

    fn stats(&self) -> RenderThreadStats {
        RenderThreadStats {
            submitted_frames: self.submitted_frames,
            rendered_frames: self.rendered_frames,
            dropped_frames: self.dropped_frames,
            last_rendered_frame_id: self.last_rendered_frame_id,
            status: self.status,
        }
    }
}

/// Thread-safe 1-slot latest-frame conflating mailbox.
///
/// Whenever a new [`RenderFrameSnapshot`] arrives while a prior unconsumed frame is still waiting
/// in the slot, the stale frame is atomically replaced and counted in `dropped_frames`, preventing
/// unbounded queue buildup and input lag.
#[derive(Clone, Debug)]
pub struct ConflatingMailbox {
    state: Arc<Mutex<MailboxState>>,
    wake: Arc<Condvar>,
}

impl ConflatingMailbox {
    /// Creates an open, empty 1-slot conflating mailbox in [`RenderThreadStatus::Running`].
    pub fn new() -> Self {
        Self {
            state: Arc::new(Mutex::new(MailboxState::new())),
            wake: Arc::new(Condvar::new()),
        }
    }

    /// Submits a frame snapshot without blocking.
    ///
    /// Overwrites any unconsumed pending frame (incrementing `dropped_frames`). Returns `false`
    /// without queuing if the mailbox is closed or in [`RenderThreadStatus::DeviceLost`].
    pub fn submit(&self, snapshot: RenderFrameSnapshot) -> bool {
        let Ok(mut state) = self.state.lock() else {
            return false;
        };
        if state.closed || state.status == RenderThreadStatus::DeviceLost {
            return false;
        }
        state.submitted_frames = state.submitted_frames.saturating_add(1);
        if state.status == RenderThreadStatus::Suspended {
            state.dropped_frames = state.dropped_frames.saturating_add(1);
            return false;
        }
        if state.pending.replace(snapshot).is_some() {
            state.dropped_frames = state.dropped_frames.saturating_add(1);
        }
        drop(state);
        self.wake.notify_one();
        true
    }

    /// Non-blockingly takes the latest pending frame snapshot, if any.
    pub fn try_take(&self) -> Option<RenderFrameSnapshot> {
        self.state.lock().ok()?.pending.take()
    }

    /// Blocks until a frame snapshot becomes available or the mailbox is closed.
    #[cfg(not(target_arch = "wasm32"))]
    pub fn wait_take(&self) -> Option<RenderFrameSnapshot> {
        let mut state = self.state.lock().ok()?;
        loop {
            if let Some(frame) = state.pending.take() {
                return Some(frame);
            }
            if state.closed {
                return None;
            }
            state = self.wake.wait(state).ok()?;
        }
    }

    /// Records that a taken frame snapshot completed rendering.
    pub fn mark_rendered(&self, frame_id: u64) {
        if let Ok(mut state) = self.state.lock() {
            state.rendered_frames = state.rendered_frames.saturating_add(1);
            state.last_rendered_frame_id = Some(frame_id);
        }
    }

    /// Records a synchronous direct render (e.g. readback barrier) in cumulative counters.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn record_direct_render(&self, frame_id: u64) {
        if let Ok(mut state) = self.state.lock() {
            state.submitted_frames = state.submitted_frames.saturating_add(1);
            state.rendered_frames = state.rendered_frames.saturating_add(1);
            state.last_rendered_frame_id = Some(frame_id);
        }
    }

    /// Records that a previously taken frame was dropped (e.g. suspended or failed before present).
    pub fn mark_dropped(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.dropped_frames = state.dropped_frames.saturating_add(1);
        }
    }

    /// Discards any unconsumed frame currently sitting in the slot, incrementing `dropped_frames`.
    pub fn discard_pending(&self) -> u64 {
        let Ok(mut state) = self.state.lock() else {
            return 0;
        };
        if state.pending.take().is_some() {
            state.dropped_frames = state.dropped_frames.saturating_add(1);
            1
        } else {
            0
        }
    }

    /// Returns `true` when an unconsumed frame snapshot is currently stored in the slot.
    pub fn has_pending(&self) -> bool {
        self.state
            .lock()
            .map(|s| s.pending.is_some())
            .unwrap_or(false)
    }

    /// Returns a snapshot of cumulative counters and lifecycle status.
    pub fn stats(&self) -> RenderThreadStats {
        self.state
            .lock()
            .map(|s| s.stats())
            .unwrap_or_else(|_| RenderThreadStats::default())
    }

    /// Returns the current lifecycle status.
    pub fn status(&self) -> RenderThreadStatus {
        self.state
            .lock()
            .map(|s| s.status)
            .unwrap_or(RenderThreadStatus::ShutDown)
    }

    /// Transitions lifecycle status and returns the previous status if changed.
    pub fn set_status(&self, next: RenderThreadStatus) -> Option<RenderThreadStatus> {
        let Ok(mut state) = self.state.lock() else {
            return None;
        };
        if state.status == next {
            return None;
        }
        let prev = state.status;
        state.status = next;
        if matches!(
            next,
            RenderThreadStatus::Suspended
                | RenderThreadStatus::DeviceLost
                | RenderThreadStatus::ShutDown
        ) && state.pending.take().is_some()
        {
            state.dropped_frames = state.dropped_frames.saturating_add(1);
        }
        drop(state);
        self.wake.notify_all();
        Some(prev)
    }

    /// Closes the mailbox, discards any unconsumed pending frame, and wakes blocked consumers.
    pub fn close(&self) {
        if let Ok(mut state) = self.state.lock() {
            state.closed = true;
            if state.status != RenderThreadStatus::DeviceLost {
                state.status = RenderThreadStatus::ShutDown;
            }
            if state.pending.take().is_some() {
                state.dropped_frames = state.dropped_frames.saturating_add(1);
            }
        }
        self.wake.notify_all();
    }

    /// Returns `true` after [`Self::close`] has been invoked.
    pub fn is_closed(&self) -> bool {
        self.state.lock().map(|s| s.closed).unwrap_or(true)
    }
}

impl Default for ConflatingMailbox {
    fn default() -> Self {
        Self::new()
    }
}

/// Tracks consecutive unrecoverable render failures to escalate to [`RenderThreadStatus::DeviceLost`].
#[cfg(any(not(target_arch = "wasm32"), test))]
#[derive(Debug, Clone, Copy)]
pub(crate) struct ConsecutiveErrorTracker {
    consecutive: u32,
    threshold: u32,
}

#[cfg(any(not(target_arch = "wasm32"), test))]
impl ConsecutiveErrorTracker {
    pub(crate) const DEFAULT_THRESHOLD: u32 = 3;

    pub(crate) const fn new(threshold: u32) -> Self {
        let clamped = if threshold == 0 { 1 } else { threshold };
        Self {
            consecutive: 0,
            threshold: clamped,
        }
    }

    pub(crate) fn record_success(&mut self) {
        self.consecutive = 0;
    }

    /// Increments the consecutive failure count and returns `true` once the escalation threshold
    /// is reached.
    pub(crate) fn record_failure(&mut self) -> bool {
        self.consecutive = self.consecutive.saturating_add(1);
        self.consecutive >= self.threshold
    }
}
