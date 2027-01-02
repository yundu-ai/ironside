//! Bounded drop-oldest ring buffer, thread-local span/trace/frame context, and debug runtime.

use std::cell::RefCell;
use std::collections::VecDeque;
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
use std::time::Instant;

use super::sink::DebugSink;
use crate::event::{
    DebugEvent, DebugEventKind, DebugLayer, DebugSeverity, DebugValue, LayerMask,
    layer_mask_from_env,
};

/// Default maximum number of buffered debug events per thread (64K per ADR-0019 §4).
pub const DEFAULT_CAPACITY: usize = 65_536;

/// Bounded FIFO ring buffer that drops the oldest event on overflow and tracks drops.
#[derive(Debug, Clone)]
pub struct DebugRingBuffer {
    events: VecDeque<DebugEvent>,
    capacity: usize,
    dropped: u64,
    next_seq: u64,
}

impl DebugRingBuffer {
    /// Creates an empty ring buffer with the given capacity (clamped to at least 1).
    pub fn with_capacity(capacity: usize) -> Self {
        let cap = capacity.max(1);
        Self {
            events: VecDeque::with_capacity(cap.min(1024)),
            capacity: cap,
            dropped: 0,
            next_seq: 1,
        }
    }

    /// Pushes an event, assigning a monotonic sequence number if `event.seq == 0`
    /// and evicting the oldest event when full.
    pub fn push(&mut self, mut event: DebugEvent) {
        if event.seq == 0 {
            event.seq = self.next_seq;
            self.next_seq = self.next_seq.saturating_add(1);
        } else if event.seq >= self.next_seq {
            self.next_seq = event.seq.saturating_add(1);
        }

        if self.events.len() >= self.capacity {
            let _ = self.events.pop_front();
            self.dropped = self.dropped.saturating_add(1);
        }
        self.events.push_back(event);
    }

    /// Drains all currently buffered events in FIFO order.
    pub fn drain(&mut self) -> Vec<DebugEvent> {
        self.events.drain(..).collect()
    }

    /// Resizes capacity, evicting the oldest buffered events if the new capacity is smaller.
    pub fn set_capacity(&mut self, capacity: usize) {
        let cap = capacity.max(1);
        self.capacity = cap;
        while self.events.len() > cap {
            let _ = self.events.pop_front();
            self.dropped = self.dropped.saturating_add(1);
        }
    }

    pub fn len(&self) -> usize {
        self.events.len()
    }

    pub fn is_empty(&self) -> bool {
        self.events.is_empty()
    }

    pub fn capacity(&self) -> usize {
        self.capacity
    }

    pub fn dropped_count(&self) -> u64 {
        self.dropped
    }

    pub fn reset_dropped_count(&mut self) {
        self.dropped = 0;
    }
}

impl Default for DebugRingBuffer {
    fn default() -> Self {
        Self::with_capacity(DEFAULT_CAPACITY)
    }
}

struct ThreadDebugState {
    ring: DebugRingBuffer,
    layer_mask: LayerMask,
    sinks: Vec<Box<dyn DebugSink>>,
    frame_id: u64,
    next_span_id: u64,
    span_stack: Vec<u64>,
    current_trace_id: Option<String>,
    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    origin: Instant,
    #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
    synthetic_clock_us: u64,
}

impl ThreadDebugState {
    fn new() -> Self {
        Self {
            ring: DebugRingBuffer::default(),
            layer_mask: layer_mask_from_env(),
            sinks: Vec::new(),
            frame_id: 0,
            next_span_id: 1,
            span_stack: Vec::new(),
            current_trace_id: None,
            #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
            origin: Instant::now(),
            #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
            synthetic_clock_us: 0,
        }
    }

    fn now_us(&mut self) -> u64 {
        #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
        {
            let micros = self.origin.elapsed().as_micros();
            u64::try_from(micros).unwrap_or(u64::MAX)
        }
        #[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
        {
            self.synthetic_clock_us = self.synthetic_clock_us.saturating_add(1);
            self.synthetic_clock_us
        }
    }

    fn populate_context(&self, event: &mut DebugEvent) {
        if event.frame_id == 0 {
            event.frame_id = self.frame_id;
        }
        if event.parent_span_id.is_none() {
            event.parent_span_id = self.span_stack.last().copied();
        }
        if event.trace_id.is_none() {
            event.trace_id = self.current_trace_id.clone();
        }
    }
}

thread_local! {
    static DEBUG_STATE: RefCell<ThreadDebugState> = RefCell::new(ThreadDebugState::new());
}

/// Returns monotonic microseconds since thread initialization.
///
/// Uses `std::time::Instant` on native and `wasm32-wasip2`, and a monotonic synthetic counter on
/// `wasm32-unknown-unknown` where `Instant::now()` is unavailable.
pub fn monotonic_micros() -> u64 {
    DEBUG_STATE.with(|cell| cell.borrow_mut().now_us())
}

/// Advances and returns the current thread's monotonic render frame identifier.
pub fn begin_frame() -> u64 {
    DEBUG_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        state.frame_id = state.frame_id.saturating_add(1);
        state.frame_id
    })
}

/// Returns the current thread's active render frame identifier (`0` before [`begin_frame`]).
pub fn current_frame_id() -> u64 {
    DEBUG_STATE.with(|cell| cell.borrow().frame_id)
}

/// Sets or clears the active W3C Trace Context `trace_id` for the current thread.
pub fn set_trace_id(trace_id: Option<String>) {
    DEBUG_STATE.with(|cell| cell.borrow_mut().current_trace_id = trace_id);
}

/// Returns the active W3C Trace Context `trace_id` for the current thread, if any.
pub fn current_trace_id() -> Option<String> {
    DEBUG_STATE.with(|cell| cell.borrow().current_trace_id.clone())
}

/// Sets the active layer filter mask for the current thread.
pub fn set_layer_mask(mask: LayerMask) {
    DEBUG_STATE.with(|cell| cell.borrow_mut().layer_mask = mask);
}

/// Returns the active layer filter mask for the current thread.
pub fn layer_mask() -> LayerMask {
    DEBUG_STATE.with(|cell| cell.borrow().layer_mask)
}

/// Returns `true` if `layer` is currently enabled for the calling thread.
pub fn is_layer_enabled(layer: DebugLayer) -> bool {
    DEBUG_STATE.with(|cell| cell.borrow().layer_mask.contains(layer))
}

/// Updates the bounded ring capacity for the current thread.
pub fn set_ring_capacity(capacity: usize) {
    DEBUG_STATE.with(|cell| cell.borrow_mut().ring.set_capacity(capacity));
}

/// Pushes an event into the current thread's ring buffer if `layer` is enabled, automatically
/// populating `frame_id`, `parent_span_id`, and `trace_id` from thread-local context.
pub fn push_event(
    layer: DebugLayer,
    kind: DebugEventKind,
    target: impl Into<String>,
    detail: impl Into<String>,
    duration_us: Option<u64>,
) {
    push_event_with_fields(layer, kind, target, detail, duration_us, Vec::new());
}

/// Pushes an event with structured typed `fields` into the current thread's ring buffer if
/// `layer` is enabled, automatically populating `frame_id`, `parent_span_id`, and `trace_id`.
pub fn push_event_with_fields(
    layer: DebugLayer,
    kind: DebugEventKind,
    target: impl Into<String>,
    detail: impl Into<String>,
    duration_us: Option<u64>,
    fields: Vec<(String, DebugValue)>,
) {
    DEBUG_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        if !state.layer_mask.contains(layer) {
            return;
        }
        let ts = state.now_us();
        let mut event =
            DebugEvent::new(0, ts, layer, kind, target, detail, duration_us).with_fields(fields);
        state.populate_context(&mut event);
        state.ring.push(event);
    });
}

/// Pushes a pre-built [`DebugEvent`], filling any unset `timestamp_us`, `frame_id`,
/// `parent_span_id`, or `trace_id` from thread-local context if `event.layer` is enabled.
pub fn push_debug_event(mut event: DebugEvent) {
    DEBUG_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        if !state.layer_mask.contains(event.layer) {
            return;
        }
        if event.timestamp_us == 0 {
            event.timestamp_us = state.now_us();
        }
        state.populate_context(&mut event);
        state.ring.push(event);
    });
}

/// Emits a numeric counter event (`DebugEventKind::Counter`) with a `"value"` float field.
pub fn push_counter(layer: DebugLayer, name: impl Into<String>, value: f64) {
    if !is_layer_enabled(layer) {
        return;
    }
    push_event_with_fields(
        layer,
        DebugEventKind::Counter,
        name,
        format!("{value}"),
        None,
        vec![("value".into(), DebugValue::Float(value))],
    );
}

/// RAII span guard that pushes a `span_id` on entry and emits a timed [`DebugEvent`] on `Drop`.
///
/// Bound to the originating thread (`!Send`, `!Sync` via `RefCell`) so `span_stack` stays balanced.
#[derive(Debug)]
pub struct DebugSpanGuard {
    layer: DebugLayer,
    kind: DebugEventKind,
    severity: DebugSeverity,
    target: String,
    detail: RefCell<String>,
    fields: RefCell<Vec<(String, DebugValue)>>,
    span_id: u64,
    parent_span_id: Option<u64>,
    frame_id: u64,
    trace_id: Option<String>,
    start_us: u64,
}

impl DebugSpanGuard {
    /// Returns the unique identifier allocated for this active span.
    pub const fn span_id(&self) -> u64 {
        self.span_id
    }

    /// Returns the enclosing parent span identifier active when this span was entered.
    pub const fn parent_span_id(&self) -> Option<u64> {
        self.parent_span_id
    }

    /// Inserts or updates a structured field recorded when this span finishes.
    pub fn record_field(&self, key: impl Into<String>, value: impl Into<DebugValue>) {
        let key = key.into();
        let value = value.into();
        let mut fields = self.fields.borrow_mut();
        if let Some((_, slot)) = fields.iter_mut().find(|(k, _)| k == &key) {
            *slot = value;
        } else {
            fields.push((key, value));
        }
    }

    /// Replaces the human-readable detail message recorded when this span finishes.
    pub fn set_detail(&self, detail: impl Into<String>) {
        *self.detail.borrow_mut() = detail.into();
    }
}

impl Drop for DebugSpanGuard {
    fn drop(&mut self) {
        let _ = DEBUG_STATE.try_with(|cell| {
            let mut state = cell.borrow_mut();
            if state.span_stack.last().copied() == Some(self.span_id) {
                let _ = state.span_stack.pop();
            } else if let Some(pos) = state.span_stack.iter().rposition(|&id| id == self.span_id) {
                state.span_stack.remove(pos);
            }

            let end_us = state.now_us();
            let duration_us = end_us.saturating_sub(self.start_us);
            let frame_id = if self.frame_id != 0 {
                self.frame_id
            } else {
                state.frame_id
            };
            let trace_id = self
                .trace_id
                .take()
                .or_else(|| state.current_trace_id.clone());

            let mut event = DebugEvent::new(
                0,
                self.start_us,
                self.layer,
                self.kind,
                std::mem::take(&mut self.target),
                std::mem::take(&mut *self.detail.borrow_mut()),
                Some(duration_us),
            )
            .with_severity(self.severity)
            .with_frame_id(frame_id)
            .with_span_ids(Some(self.span_id), self.parent_span_id)
            .with_fields(std::mem::take(&mut *self.fields.borrow_mut()));
            if let Some(tid) = trace_id {
                event = event.with_trace_id(tid);
            }
            state.ring.push(event);
        });
    }
}

/// Enters a timed RAII span if `layer` is enabled, returning `None` immediately with zero
/// allocations when `layer` is filtered out.
pub fn enter_span(
    layer: DebugLayer,
    kind: DebugEventKind,
    target: impl Into<String>,
    detail: impl Into<String>,
    fields: Vec<(String, DebugValue)>,
) -> Option<DebugSpanGuard> {
    DEBUG_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        if !state.layer_mask.contains(layer) {
            return None;
        }
        let span_id = state.next_span_id;
        state.next_span_id = state.next_span_id.saturating_add(1).max(1);
        let parent_span_id = state.span_stack.last().copied();
        state.span_stack.push(span_id);
        let start_us = state.now_us();
        let frame_id = state.frame_id;
        let trace_id = state.current_trace_id.clone();

        Some(DebugSpanGuard {
            layer,
            kind,
            severity: DebugSeverity::Debug,
            target: target.into(),
            detail: RefCell::new(detail.into()),
            fields: RefCell::new(fields),
            span_id,
            parent_span_id,
            frame_id,
            trace_id,
            start_us,
        })
    })
}

/// Drains and returns all buffered events on the current thread in FIFO order.
pub fn drain_events() -> Vec<DebugEvent> {
    DEBUG_STATE.with(|cell| cell.borrow_mut().ring.drain())
}

/// Returns the cumulative number of dropped events on the current thread.
pub fn dropped_count() -> u64 {
    DEBUG_STATE.with(|cell| cell.borrow().ring.dropped_count())
}

/// Resets the cumulative dropped-event counter on the current thread.
pub fn reset_dropped_count() {
    DEBUG_STATE.with(|cell| cell.borrow_mut().ring.reset_dropped_count());
}

/// Returns the number of events currently waiting in the thread-local ring buffer.
pub fn buffered_count() -> usize {
    DEBUG_STATE.with(|cell| cell.borrow().ring.len())
}

/// Registers a [`DebugSink`] on the current thread.
pub fn register_sink(sink: impl DebugSink + 'static) {
    DEBUG_STATE.with(|cell| cell.borrow_mut().sinks.push(Box::new(sink)));
}

/// Removes all registered [`DebugSink`] instances on the current thread.
pub fn clear_sinks() {
    DEBUG_STATE.with(|cell| cell.borrow_mut().sinks.clear());
}

/// Drains buffered events and delivers them to all registered sinks on the current thread.
///
/// Sinks are temporarily moved out during delivery so callbacks cannot trigger re-entrant
/// `RefCell` borrow panics if they inspect or push debug state. Returns the flushed count.
pub fn flush_to_sinks() -> usize {
    let (events, mut sinks) = DEBUG_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        let events = state.ring.drain();
        let sinks = if events.is_empty() {
            Vec::new()
        } else {
            std::mem::take(&mut state.sinks)
        };
        (events, sinks)
    });

    if events.is_empty() {
        return 0;
    }

    let count = events.len();
    for sink in &mut sinks {
        sink.on_events(&events);
    }

    DEBUG_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        if state.sinks.is_empty() {
            state.sinks = sinks;
        } else {
            // Preserve newly registered sinks in registration order after existing ones.
            sinks.append(&mut state.sinks);
            state.sinks = sinks;
        }
    });

    count
}

#[cfg(test)]
pub(crate) fn reset_context_for_tests() {
    DEBUG_STATE.with(|cell| {
        let mut state = cell.borrow_mut();
        state.frame_id = 0;
        state.next_span_id = 1;
        state.span_stack.clear();
        state.current_trace_id = None;
    });
}
