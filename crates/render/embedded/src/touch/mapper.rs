//! Zero-allocation `#![no_std]` touch debouncer and state machine mapper.

use crate::wire::WireInput;

use super::{TouchEvent, TouchPhase, TouchPoint};

#[derive(Debug, Clone, Copy, Default)]
struct ContactSlot {
    active: bool,
    contact_id: u8,
    x: u16,
    y: u16,
    missed_polls: u8,
}

/// Zero-allocation `#![no_std]` touch debouncer and state machine turning raw decoded
/// [`TouchPoint`] frames into `Down` / `Move` / `Up` [`TouchEvent`]s and [`WireInput::Touch`].
#[derive(Debug, Clone, Copy)]
pub struct TouchInputMapper<const MAX_CONTACTS: usize = 5> {
    move_threshold_px: u16,
    release_debounce_polls: u8,
    slots: [ContactSlot; MAX_CONTACTS],
}

impl<const MAX_CONTACTS: usize> TouchInputMapper<MAX_CONTACTS> {
    pub const fn new(move_threshold_px: u16, release_debounce_polls: u8) -> Self {
        Self {
            move_threshold_px,
            release_debounce_polls,
            slots: [ContactSlot {
                active: false,
                contact_id: 0,
                x: 0,
                y: 0,
                missed_polls: 0,
            }; MAX_CONTACTS],
        }
    }

    /// Processes a new snapshot of currently active touch points at `timestamp_ms`, writing
    /// emitted [`TouchEvent`]s into `out` and returning the number of events written.
    pub fn process_frame(
        &mut self,
        points: &[TouchPoint],
        timestamp_ms: u32,
        out: &mut [TouchEvent],
    ) -> usize {
        let mut written = 0usize;
        let mut seen = [false; MAX_CONTACTS];

        for pt in points {
            if !pt.pressed {
                if let Some(idx) = self.find_active(pt.contact_id) {
                    self.slots[idx].active = false;
                    self.slots[idx].missed_polls = 0;
                    seen[idx] = true;
                    push_event(
                        out,
                        &mut written,
                        TouchEvent {
                            contact_id: pt.contact_id,
                            x: pt.x,
                            y: pt.y,
                            phase: TouchPhase::Up,
                            timestamp_ms,
                        },
                    );
                }
                continue;
            }

            if let Some(idx) = self.find_active(pt.contact_id) {
                seen[idx] = true;
                self.slots[idx].missed_polls = 0;
                let dx = pt.x.abs_diff(self.slots[idx].x);
                let dy = pt.y.abs_diff(self.slots[idx].y);
                if dx >= self.move_threshold_px || dy >= self.move_threshold_px {
                    self.slots[idx].x = pt.x;
                    self.slots[idx].y = pt.y;
                    push_event(
                        out,
                        &mut written,
                        TouchEvent {
                            contact_id: pt.contact_id,
                            x: pt.x,
                            y: pt.y,
                            phase: TouchPhase::Move,
                            timestamp_ms,
                        },
                    );
                }
            } else if let Some(idx) = self.find_free() {
                seen[idx] = true;
                self.slots[idx] = ContactSlot {
                    active: true,
                    contact_id: pt.contact_id,
                    x: pt.x,
                    y: pt.y,
                    missed_polls: 0,
                };
                push_event(
                    out,
                    &mut written,
                    TouchEvent {
                        contact_id: pt.contact_id,
                        x: pt.x,
                        y: pt.y,
                        phase: TouchPhase::Down,
                        timestamp_ms,
                    },
                );
            }
        }

        for (idx, slot) in self.slots.iter_mut().enumerate() {
            if slot.active && !seen[idx] {
                if slot.missed_polls >= self.release_debounce_polls {
                    let ev = TouchEvent {
                        contact_id: slot.contact_id,
                        x: slot.x,
                        y: slot.y,
                        phase: TouchPhase::Up,
                        timestamp_ms,
                    };
                    slot.active = false;
                    slot.missed_polls = 0;
                    push_event(out, &mut written, ev);
                } else {
                    slot.missed_polls = slot.missed_polls.saturating_add(1);
                }
            }
        }

        written
    }

    /// Convenience wrapper writing `WireInput::Touch` frames directly into `out`.
    pub fn process_frame_wire(
        &mut self,
        points: &[TouchPoint],
        timestamp_ms: u32,
        out: &mut [WireInput],
    ) -> usize {
        let mut events = [TouchEvent {
            contact_id: 0,
            x: 0,
            y: 0,
            phase: TouchPhase::Cancel,
            timestamp_ms: 0,
        }; MAX_CONTACTS];
        let count = self.process_frame(points, timestamp_ms, &mut events);
        let capped = count.min(out.len());
        for i in 0..capped {
            out[i] = events[i].to_wire_input();
        }
        capped
    }

    fn find_active(&self, contact_id: u8) -> Option<usize> {
        self.slots
            .iter()
            .position(|s| s.active && s.contact_id == contact_id)
    }

    fn find_free(&self) -> Option<usize> {
        self.slots.iter().position(|s| !s.active)
    }
}

fn push_event(out: &mut [TouchEvent], written: &mut usize, event: TouchEvent) {
    if *written < out.len() {
        out[*written] = event;
        *written += 1;
    }
}
