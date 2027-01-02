//! Output sink abstraction for flushed [`DebugEvent`] batches.

use crate::event::DebugEvent;

/// Consumer receiving batches of [`DebugEvent`] flushed from the thread-local ring buffer.
pub trait DebugSink {
    /// Processes a batch of debug events in FIFO sequence order.
    fn on_events(&mut self, events: &[DebugEvent]);
}

impl<T: DebugSink + ?Sized> DebugSink for Box<T> {
    fn on_events(&mut self, events: &[DebugEvent]) {
        (**self).on_events(events);
    }
}
