//! Platform-calibrated scroll inertia, non-linear rubber-band overscroll, and axis-locked physics.

use super::ScrollAxisLock;

/// Platform-tuned touch recognition thresholds and scroll/overscroll physics parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollPhysicsProfile {
    /// Exponential per-millisecond deceleration factor (iOS UIScrollView default: `0.998`).
    pub deceleration_rate_per_ms: f32,
    /// Non-linear rubber-band resistance constant (iOS UIScrollView default: `0.55`).
    pub rubber_band_coefficient: f32,
    /// Maximum rubber-band displacement in logical points.
    pub max_overscroll_pt: f32,
    /// Spring return decay rate per second after pointer release.
    pub spring_return_decay_per_sec: f32,
    /// Velocity magnitude (pt/s) below which inertia settles to zero.
    pub min_velocity_pt_per_sec: f32,
    /// Overscroll magnitude (pt) below which spring return snaps to zero.
    pub settle_threshold_pt: f32,
    /// Single-finger drag slop threshold in logical points.
    pub touch_slop_pt: f32,
    /// Two-finger pinch distance change slop in logical points.
    pub pinch_slop_pt: f32,
    /// Long-press hold duration in milliseconds.
    pub long_press_ms: u64,
    /// Double-tap interval window in milliseconds.
    pub double_tap_window_ms: u64,
    /// Maximum distance between two taps for a double-tap in logical points.
    pub double_tap_slop_pt: f32,
    /// Screen left/right edge margin reserved for system back-swipe in logical points.
    pub edge_swipe_margin_pt: f32,
    /// Target frame interval in milliseconds for active animation deadlines (8ms = 120Hz).
    pub frame_interval_ms: u64,
}

impl ScrollPhysicsProfile {
    /// iOS ProMotion 120Hz profile aligned with `UIScrollView` deceleration & rubber-banding.
    pub const fn ios() -> Self {
        Self {
            deceleration_rate_per_ms: 0.998,
            rubber_band_coefficient: 0.55,
            max_overscroll_pt: 96.0,
            spring_return_decay_per_sec: 11.0,
            min_velocity_pt_per_sec: 20.0,
            settle_threshold_pt: 0.5,
            touch_slop_pt: 8.0,
            pinch_slop_pt: 10.0,
            long_press_ms: 500,
            double_tap_window_ms: 300,
            double_tap_slop_pt: 24.0,
            edge_swipe_margin_pt: 20.0,
            frame_interval_ms: 8,
        }
    }

    /// Desktop profile with brisk deceleration and minimal overscroll.
    pub const fn desktop() -> Self {
        Self {
            deceleration_rate_per_ms: 0.995,
            rubber_band_coefficient: 0.35,
            max_overscroll_pt: 48.0,
            spring_return_decay_per_sec: 14.0,
            min_velocity_pt_per_sec: 25.0,
            settle_threshold_pt: 0.5,
            touch_slop_pt: 6.0,
            pinch_slop_pt: 10.0,
            long_press_ms: 500,
            double_tap_window_ms: 300,
            double_tap_slop_pt: 16.0,
            edge_swipe_margin_pt: 0.0,
            frame_interval_ms: 8,
        }
    }

    /// Computes UIScrollView-style non-linear rubber-band offset for raw boundary overflow `x`
    /// given viewport `dimension`.
    pub fn rubber_band(&self, raw_overflow: f32, dimension: f32) -> f32 {
        if !raw_overflow.is_finite() || raw_overflow == 0.0 {
            return 0.0;
        }
        let dim = dimension.max(1.0);
        let sign = raw_overflow.signum();
        let abs_x = raw_overflow.abs();
        let c = self.rubber_band_coefficient;
        let damped = (1.0 - (1.0 / ((abs_x * c / dim) + 1.0))) * dim;
        (sign * damped).clamp(-self.max_overscroll_pt, self.max_overscroll_pt)
    }
}

/// Deterministic, axis-locked scroll inertia & rubber-band overscroll state machine.
#[derive(Debug, Clone)]
pub struct AxisScrollPhysics {
    profile: ScrollPhysicsProfile,
    axis_lock: ScrollAxisLock,
    velocity: (f32, f32),
    raw_overscroll: (f32, f32),
    overscroll: (f32, f32),
    viewport_dim: (f32, f32),
    last_step_ms: Option<u64>,
}

impl AxisScrollPhysics {
    pub fn new(profile: ScrollPhysicsProfile, axis_lock: ScrollAxisLock) -> Self {
        Self {
            profile,
            axis_lock,
            velocity: (0.0, 0.0),
            raw_overscroll: (0.0, 0.0),
            overscroll: (0.0, 0.0),
            viewport_dim: (390.0, 844.0),
            last_step_ms: None,
        }
    }

    pub fn set_axis_lock(&mut self, axis_lock: ScrollAxisLock) {
        self.axis_lock = axis_lock;
        self.velocity = axis_lock.filter_delta(self.velocity);
        self.raw_overscroll = axis_lock.filter_delta(self.raw_overscroll);
        self.overscroll = axis_lock.filter_delta(self.overscroll);
    }

    pub fn set_viewport_dimensions(&mut self, width: f32, height: f32) {
        self.viewport_dim = (width.max(1.0), height.max(1.0));
    }

    pub fn velocity(&self) -> (f32, f32) {
        self.velocity
    }

    pub fn overscroll_offset(&self) -> (f32, f32) {
        self.overscroll
    }

    pub fn is_active(&self) -> bool {
        self.velocity.0.hypot(self.velocity.1) >= self.profile.min_velocity_pt_per_sec
            || self.overscroll.0.hypot(self.overscroll.1) >= self.profile.settle_threshold_pt
    }

    /// Returns the next monotonic timestamp deadline when active, or `None` when settled (zero idle GPU).
    pub fn next_deadline_ms(&self, now_ms: u64) -> Option<u64> {
        if self.is_active() {
            Some(now_ms.saturating_add(self.profile.frame_interval_ms))
        } else {
            None
        }
    }

    /// Starts inertial fling velocity, filtering out locked axes.
    pub fn fling(&mut self, velocity: (f32, f32), now_ms: u64) {
        let filtered = self
            .axis_lock
            .filter_delta((sanitize_finite(velocity.0), sanitize_finite(velocity.1)));
        self.velocity = filtered;
        self.last_step_ms = Some(now_ms);
        if self.velocity.0.hypot(self.velocity.1) < self.profile.min_velocity_pt_per_sec {
            self.velocity = (0.0, 0.0);
        }
    }

    /// Accumulates boundary overscroll drag on allowed axes using non-linear rubber-band damping.
    pub fn drag_overscroll(&mut self, delta: (f32, f32)) -> (f32, f32) {
        let filtered = self
            .axis_lock
            .filter_delta((sanitize_finite(delta.0), sanitize_finite(delta.1)));
        self.raw_overscroll.0 += filtered.0;
        self.raw_overscroll.1 += filtered.1;
        self.overscroll = (
            self.profile
                .rubber_band(self.raw_overscroll.0, self.viewport_dim.0),
            self.profile
                .rubber_band(self.raw_overscroll.1, self.viewport_dim.1),
        );
        self.overscroll
    }

    /// Advances inertia and overscroll spring return to `now_ms`.
    /// Returns the inertial scroll delta `(dx, dy)` for this step.
    pub fn step(&mut self, now_ms: u64) -> (f32, f32) {
        let prev_ms = self.last_step_ms.unwrap_or(now_ms);
        self.last_step_ms = Some(now_ms);
        let dt_ms = now_ms.saturating_sub(prev_ms) as f32;
        if dt_ms <= 0.0 {
            return (0.0, 0.0);
        }
        let dt_sec = dt_ms / 1000.0;

        let mut step_delta = (0.0, 0.0);
        if self.velocity.0.hypot(self.velocity.1) >= self.profile.min_velocity_pt_per_sec {
            let decay = self.profile.deceleration_rate_per_ms.powf(dt_ms);
            step_delta = (
                self.velocity.0 * (1.0 + decay) * 0.5 * dt_sec,
                self.velocity.1 * (1.0 + decay) * 0.5 * dt_sec,
            );
            self.velocity = (self.velocity.0 * decay, self.velocity.1 * decay);
            if self.velocity.0.hypot(self.velocity.1) < self.profile.min_velocity_pt_per_sec {
                self.velocity = (0.0, 0.0);
            }
        }

        if self.overscroll.0 != 0.0 || self.overscroll.1 != 0.0 {
            let spring_decay = (-self.profile.spring_return_decay_per_sec * dt_sec).exp();
            self.overscroll = (
                self.overscroll.0 * spring_decay,
                self.overscroll.1 * spring_decay,
            );
            self.raw_overscroll = (
                self.raw_overscroll.0 * spring_decay,
                self.raw_overscroll.1 * spring_decay,
            );
            if self.overscroll.0.hypot(self.overscroll.1) < self.profile.settle_threshold_pt {
                self.overscroll = (0.0, 0.0);
                self.raw_overscroll = (0.0, 0.0);
            }
        }

        self.axis_lock.filter_delta(step_delta)
    }

    pub fn reset(&mut self) {
        self.velocity = (0.0, 0.0);
        self.raw_overscroll = (0.0, 0.0);
        self.overscroll = (0.0, 0.0);
        self.last_step_ms = None;
    }
}

fn sanitize_finite(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}
