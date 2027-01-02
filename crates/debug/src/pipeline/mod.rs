//! Thread-local ring buffer and sink delivery pipeline for `ironside-debug`.

pub(crate) mod ring;
pub(crate) mod sink;

pub use ring::{
    DEFAULT_CAPACITY, DebugRingBuffer, DebugSpanGuard, begin_frame, buffered_count, clear_sinks,
    current_frame_id, current_trace_id, drain_events, dropped_count, enter_span, flush_to_sinks,
    is_layer_enabled, layer_mask, monotonic_micros, push_counter, push_debug_event, push_event,
    push_event_with_fields, register_sink, reset_dropped_count, set_layer_mask, set_ring_capacity,
    set_trace_id,
};
pub use sink::DebugSink;
