//! Sans-I/O multi-touch and pointer gesture recognizer (Pinch, Rotate, Pan, Swipe, LongPress).

use std::collections::HashMap;
use std::time::Duration;

use ironside_core::component::{GestureKind, SwipeDirection};
use ironside_core::style::LayoutDirection;

/// Returns `true` when `swipe` moves in the logical "back" direction for `direction`
/// (`SwipeDirection::Right` in LTR, `SwipeDirection::Left` in RTL).
pub const fn is_back_swipe_direction(swipe: SwipeDirection, direction: LayoutDirection) -> bool {
    match direction {
        LayoutDirection::Rtl => matches!(swipe, SwipeDirection::Left),
        LayoutDirection::Ltr | LayoutDirection::Inherit => matches!(swipe, SwipeDirection::Right),
    }
}

const LONG_PRESS_DURATION: Duration = Duration::from_millis(500);
const LONG_PRESS_SLOP_PX: f32 = 10.0;
const SWIPE_MIN_DISTANCE_PX: f32 = 48.0;
const SWIPE_MIN_VELOCITY_PX_S: f32 = 300.0;
const PAN_SLOP_PX: f32 = 6.0;

#[derive(Debug, Clone, Copy)]
struct TouchTrack {
    start_pos: (f32, f32),
    last_pos: (f32, f32),
    start_time: Duration,
    last_time: Duration,
    moved_past_slop: bool,
    long_press_emitted: bool,
}

#[derive(Debug, Clone, Copy)]
struct TwoFingerState {
    initial_distance: f32,
    last_distance: f32,
    last_angle: f32,
    last_center: (f32, f32),
}

/// Deterministic Sans-I/O recognizer producing [`GestureKind`] events from multi-touch tracks.
#[derive(Debug, Default)]
pub struct GestureRecognizer {
    touches: HashMap<u64, TouchTrack>,
    two_finger: Option<TwoFingerState>,
}

impl GestureRecognizer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn clear(&mut self) {
        self.touches.clear();
        self.two_finger = None;
    }

    pub fn active_touch_count(&self) -> usize {
        self.touches.len()
    }

    pub fn on_touch_down(&mut self, pointer_id: u64, pos: (f32, f32), now: Duration) {
        self.touches.insert(
            pointer_id,
            TouchTrack {
                start_pos: pos,
                last_pos: pos,
                start_time: now,
                last_time: now,
                moved_past_slop: false,
                long_press_emitted: false,
            },
        );
        self.refresh_two_finger_baseline();
    }

    pub fn on_touch_move(
        &mut self,
        pointer_id: u64,
        pos: (f32, f32),
        now: Duration,
    ) -> Vec<GestureKind> {
        let mut gestures = Vec::new();
        let Some(track) = self.touches.get_mut(&pointer_id) else {
            return gestures;
        };
        let dx = pos.0 - track.last_pos.0;
        let dy = pos.1 - track.last_pos.1;
        let dt = now.saturating_sub(track.last_time).as_secs_f32().max(1e-4);
        let dist_from_start =
            ((pos.0 - track.start_pos.0).powi(2) + (pos.1 - track.start_pos.1).powi(2)).sqrt();
        if dist_from_start > LONG_PRESS_SLOP_PX {
            track.moved_past_slop = true;
        }
        track.last_pos = pos;
        track.last_time = now;

        if self.touches.len() == 1 {
            if dist_from_start >= PAN_SLOP_PX && (dx.abs() > 0.0 || dy.abs() > 0.0) {
                gestures.push(GestureKind::Pan {
                    delta: (dx, dy),
                    velocity: (dx / dt, dy / dt),
                    center: pos,
                });
            }
        } else if self.touches.len() == 2
            && let Some((dist, angle, center)) = self.two_finger_metrics()
        {
            if let Some(prev) = &mut self.two_finger {
                let scale = if prev.initial_distance > 1.0 {
                    dist / prev.initial_distance
                } else {
                    1.0
                };
                let delta = if prev.last_distance > 1.0 {
                    dist / prev.last_distance
                } else {
                    1.0
                };
                if (delta - 1.0).abs() > 1e-3 {
                    gestures.push(GestureKind::Pinch {
                        scale,
                        delta,
                        center,
                    });
                }
                let mut angle_delta = angle - prev.last_angle;
                while angle_delta > std::f32::consts::PI {
                    angle_delta -= std::f32::consts::TAU;
                }
                while angle_delta < -std::f32::consts::PI {
                    angle_delta += std::f32::consts::TAU;
                }
                if angle_delta.abs() > 0.005 {
                    gestures.push(GestureKind::Rotate {
                        angle_rad: angle_delta,
                        center,
                    });
                }
                let pdx = center.0 - prev.last_center.0;
                let pdy = center.1 - prev.last_center.1;
                if pdx.abs() > 0.5 || pdy.abs() > 0.5 {
                    gestures.push(GestureKind::Pan {
                        delta: (pdx, pdy),
                        velocity: (pdx / dt, pdy / dt),
                        center,
                    });
                }
                prev.last_distance = dist;
                prev.last_angle = angle;
                prev.last_center = center;
            } else {
                self.refresh_two_finger_baseline();
            }
        }
        gestures
    }

    pub fn on_touch_up(
        &mut self,
        pointer_id: u64,
        pos: (f32, f32),
        now: Duration,
    ) -> Vec<GestureKind> {
        let mut gestures = Vec::new();
        let was_single = self.touches.len() == 1;
        if let Some(track) = self.touches.remove(&pointer_id)
            && was_single
        {
            let dx = pos.0 - track.start_pos.0;
            let dy = pos.1 - track.start_pos.1;
            let dist = (dx * dx + dy * dy).sqrt();
            let elapsed = now.saturating_sub(track.start_time).as_secs_f32().max(1e-3);
            let velocity = dist / elapsed;
            if dist >= SWIPE_MIN_DISTANCE_PX && velocity >= SWIPE_MIN_VELOCITY_PX_S {
                let direction = if dx.abs() >= dy.abs() {
                    if dx >= 0.0 {
                        SwipeDirection::Right
                    } else {
                        SwipeDirection::Left
                    }
                } else if dy >= 0.0 {
                    SwipeDirection::Down
                } else {
                    SwipeDirection::Up
                };
                gestures.push(GestureKind::Swipe {
                    direction,
                    velocity,
                });
            }
        }
        self.refresh_two_finger_baseline();
        gestures
    }

    pub fn on_touch_cancel(&mut self, pointer_id: u64) {
        self.touches.remove(&pointer_id);
        self.refresh_two_finger_baseline();
    }

    /// Evaluates time-based gestures (LongPress) at timestamp `now`.
    pub fn poll_time(&mut self, now: Duration) -> Vec<GestureKind> {
        if self.touches.len() != 1 {
            return Vec::new();
        }
        let mut out = Vec::new();
        for track in self.touches.values_mut() {
            if !track.moved_past_slop
                && !track.long_press_emitted
                && now.saturating_sub(track.start_time) >= LONG_PRESS_DURATION
            {
                track.long_press_emitted = true;
                out.push(GestureKind::LongPress {
                    position: track.last_pos,
                });
            }
        }
        out
    }

    /// Returns the next deadline for pending long-press recognition, if any.
    pub fn next_deadline(&self) -> Option<Duration> {
        if self.touches.len() != 1 {
            return None;
        }
        self.touches
            .values()
            .find(|t| !t.moved_past_slop && !t.long_press_emitted)
            .map(|t| t.start_time.saturating_add(LONG_PRESS_DURATION))
    }

    fn refresh_two_finger_baseline(&mut self) {
        self.two_finger = self
            .two_finger_metrics()
            .map(|(dist, angle, center)| TwoFingerState {
                initial_distance: dist.max(1.0),
                last_distance: dist.max(1.0),
                last_angle: angle,
                last_center: center,
            });
    }

    fn two_finger_metrics(&self) -> Option<(f32, f32, (f32, f32))> {
        if self.touches.len() != 2 {
            return None;
        }
        let mut ids: Vec<u64> = self.touches.keys().copied().collect();
        ids.sort_unstable();
        let a = self.touches[&ids[0]].last_pos;
        let b = self.touches[&ids[1]].last_pos;
        let dx = b.0 - a.0;
        let dy = b.1 - a.1;
        let dist = (dx * dx + dy * dy).sqrt();
        let angle = dy.atan2(dx);
        let center = ((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5);
        Some((dist, angle, center))
    }
}
