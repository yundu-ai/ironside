//! Mobile screen orientation, haptic feedback hooks, and non-linear [`AxisScrollPhysics`]
//! scroll/overscroll bounce state (ADR-0032).

use std::sync::Arc;
use std::time::Duration;

use ironside_engine::runtime::{AxisScrollPhysics, ScrollAxisLock, ScrollPhysicsProfile};

use super::super::AppController;

/// Maximum rubber-band overscroll displacement in logical pixels.
pub const OVERSCROLL_MAX_LOGICAL_PX: f32 = ScrollPhysicsProfile::ios().max_overscroll_pt;
/// Legacy baseline resistance constant kept for public API compatibility; live overscroll uses
/// non-linear [`ScrollPhysicsProfile::rubber_band`] via [`AxisScrollPhysics`].
pub const OVERSCROLL_RESISTANCE: f32 = 0.35;
/// Exponential spring-return decay rate (per second) once touch releases.
pub const OVERSCROLL_SPRING_DECAY_PER_SEC: f32 =
    ScrollPhysicsProfile::ios().spring_return_decay_per_sec;
/// Overscroll magnitude threshold (logical pixels) below which spring return snaps to zero.
pub const OVERSCROLL_SETTLE_THRESHOLD_PX: f32 = ScrollPhysicsProfile::ios().settle_threshold_pt;

pub use ironside_core::system_ui::{HapticFeedbackKind, ScreenOrientation};

/// Host callback invoked whenever [`AppController::resize`] crosses `Portrait <-> Landscape`.
pub type OrientationCallback = Arc<dyn Fn(ScreenOrientation) + Send + Sync>;

/// Host callback invoked when the UI requests platform haptic feedback.
pub type HapticCallback = Arc<dyn Fn(HapticFeedbackKind) + Send + Sync>;

pub(super) struct ScrollPhysicsState {
    profile: ScrollPhysicsProfile,
    axis_lock: ScrollAxisLock,
    axis: AxisScrollPhysics,
    raw_overscroll_shadow: (f32, f32),
    pub(super) inertia_anchor_pos: (f64, f64),
    last_step_ms: u64,
}

impl Default for ScrollPhysicsState {
    fn default() -> Self {
        let profile = ScrollPhysicsProfile::ios();
        let axis_lock = ScrollAxisLock::Both;
        Self {
            profile,
            axis_lock,
            axis: AxisScrollPhysics::new(profile, axis_lock),
            raw_overscroll_shadow: (0.0, 0.0),
            inertia_anchor_pos: (0.0, 0.0),
            last_step_ms: 0,
        }
    }
}

impl ScrollPhysicsState {
    pub(super) fn set_viewport_dimensions(&mut self, width: f32, height: f32) {
        self.axis.set_viewport_dimensions(width, height);
    }

    pub(super) fn set_axis_lock(&mut self, axis_lock: ScrollAxisLock) {
        self.axis_lock = axis_lock;
        self.raw_overscroll_shadow = axis_lock.filter_delta(self.raw_overscroll_shadow);
        self.axis.set_axis_lock(axis_lock);
    }

    pub(super) fn overscroll_offset(&self) -> (f32, f32) {
        self.axis.overscroll_offset()
    }

    pub(super) fn has_active_inertia(&self) -> bool {
        let v = self.axis.velocity();
        v.0.hypot(v.1) >= self.profile.min_velocity_pt_per_sec
    }

    pub(super) fn has_active_overscroll(&self) -> bool {
        let o = self.axis.overscroll_offset();
        o.0.hypot(o.1) >= self.profile.settle_threshold_pt
    }

    pub(super) fn next_deadline(&self, now: Duration, touch_held: bool) -> Option<Duration> {
        let now_ms = now.as_millis() as u64;
        if touch_held {
            self.has_active_inertia().then(|| {
                Duration::from_millis(now_ms.saturating_add(self.profile.frame_interval_ms))
            })
        } else {
            self.axis
                .next_deadline_ms(now_ms)
                .map(Duration::from_millis)
        }
    }

    pub(super) fn start_fling(&mut self, velocity: (f32, f32), now_ms: u64) {
        self.axis.fling(velocity, now_ms);
        self.last_step_ms = now_ms;
    }

    pub(super) fn stop_velocity(&mut self, now_ms: u64) {
        self.axis.fling((0.0, 0.0), now_ms);
        self.last_step_ms = now_ms;
    }

    pub(super) fn accumulate_overscroll(&mut self, dx: f32, dy: f32) -> bool {
        let prev = self.axis.overscroll_offset();
        let filtered = self
            .axis_lock
            .filter_delta((sanitize_finite(dx), sanitize_finite(dy)));
        self.raw_overscroll_shadow.0 += filtered.0;
        self.raw_overscroll_shadow.1 += filtered.1;
        let next = self.axis.drag_overscroll((dx, dy));
        next != prev
    }

    pub(super) fn retract_overscroll(&mut self, dx: f32, dy: f32) -> (f32, f32, bool) {
        let dx = sanitize_finite(dx);
        let dy = sanitize_finite(dy);
        let (applied_x, rem_x) = retract_axis(self.raw_overscroll_shadow.0, dx);
        let (applied_y, rem_y) = retract_axis(self.raw_overscroll_shadow.1, dy);
        let changed = if applied_x != 0.0 || applied_y != 0.0 {
            self.accumulate_overscroll(applied_x, applied_y)
        } else {
            false
        };
        if self.axis.overscroll_offset() == (0.0, 0.0) {
            self.raw_overscroll_shadow = (0.0, 0.0);
        }
        (rem_x, rem_y, changed)
    }

    /// Advances [`AxisScrollPhysics`] inertia and spring return to `now_ms`.
    /// Returns `(inertial_scroll_delta, overscroll_changed)`.
    pub(super) fn step(&mut self, now_ms: u64) -> ((f32, f32), bool) {
        let prev_ov = self.axis.overscroll_offset();
        let dt_ms = now_ms.saturating_sub(self.last_step_ms) as f32;
        self.last_step_ms = now_ms;
        let delta = self.axis.step(now_ms);
        let next_ov = self.axis.overscroll_offset();
        if next_ov == (0.0, 0.0) {
            self.raw_overscroll_shadow = (0.0, 0.0);
        } else if dt_ms > 0.0 {
            let spring_decay = (-self.profile.spring_return_decay_per_sec * (dt_ms / 1000.0)).exp();
            self.raw_overscroll_shadow.0 *= spring_decay;
            self.raw_overscroll_shadow.1 *= spring_decay;
        }
        (delta, next_ov != prev_ov)
    }

    pub(super) fn settle_small_overscroll(&mut self) -> bool {
        let (ox, oy) = self.axis.overscroll_offset();
        if (ox != 0.0 || oy != 0.0) && !self.has_active_overscroll() {
            self.axis.reset();
            self.raw_overscroll_shadow = (0.0, 0.0);
            true
        } else {
            false
        }
    }

    pub(super) fn reset(&mut self) {
        self.axis.reset();
        self.raw_overscroll_shadow = (0.0, 0.0);
        self.axis_lock = ScrollAxisLock::Both;
        self.axis.set_axis_lock(ScrollAxisLock::Both);
    }
}

impl AppController {
    /// Returns the current logical screen orientation (`width > height => Landscape`, else
    /// `Portrait`).
    pub fn orientation(&self) -> ScreenOrientation {
        self.app
            .as_ref()
            .map(|app| {
                let size = app.logical_size();
                ScreenOrientation::from_dimensions(size.width, size.height)
            })
            .unwrap_or(ScreenOrientation::Portrait)
    }

    /// Registers a callback invoked whenever [`Self::resize`] crosses `Portrait <-> Landscape`.
    pub fn set_orientation_callback<F>(&mut self, callback: F)
    where
        F: Fn(ScreenOrientation) + Send + Sync + 'static,
    {
        self.mobile.orientation_callback = Some(Arc::new(callback));
    }

    /// Unregisters the orientation change callback.
    pub fn clear_orientation_callback(&mut self) {
        self.mobile.orientation_callback = None;
    }

    pub(in crate::app_controller) fn notify_orientation_change(
        &self,
        orientation: ScreenOrientation,
    ) {
        if let Some(cb) = self.mobile.orientation_callback.as_ref() {
            cb(orientation);
        }
    }

    /// Registers or replaces the platform haptic feedback callback.
    pub fn set_haptic_callback<F>(&mut self, callback: F)
    where
        F: Fn(HapticFeedbackKind) + Send + Sync + 'static,
    {
        self.mobile.haptic_callback = Some(Arc::new(callback));
    }

    /// Unregisters the platform haptic feedback callback.
    pub fn clear_haptic_callback(&mut self) {
        self.mobile.haptic_callback = None;
    }

    /// Triggers platform haptic feedback via the registered host callback.
    /// Returns `true` when a callback was registered and invoked, `false` otherwise.
    pub fn trigger_haptic(&self, kind: HapticFeedbackKind) -> bool {
        if let Some(cb) = self.mobile.haptic_callback.as_ref() {
            cb(kind);
            true
        } else {
            false
        }
    }

    /// Returns the current non-linear elastic overscroll bounce offset in logical pixels `(x, y)`.
    pub fn overscroll_offset(&self) -> (f32, f32) {
        self.mobile.physics.overscroll_offset()
    }
}

fn retract_axis(raw_shadow: f32, delta: f32) -> (f32, f32) {
    if (raw_shadow > 0.0 && delta < 0.0) || (raw_shadow < 0.0 && delta > 0.0) {
        if delta.abs() <= raw_shadow.abs() {
            (delta, 0.0)
        } else {
            (-raw_shadow, delta + raw_shadow)
        }
    } else {
        (0.0, delta)
    }
}

fn sanitize_finite(v: f32) -> f32 {
    if v.is_finite() { v } else { 0.0 }
}
