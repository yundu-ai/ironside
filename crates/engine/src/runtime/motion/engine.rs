//! Sans-I/O adaptive-refresh-rate `MotionEngine` scheduler (ADR-0036 §3).

use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Duration;

use ironside_core::geometry::Transform;
use ironside_core::style::Color;
use ironside_core::types::WidgetId;

use super::super::dirty::DeferredTimerQueue;
use super::clock::{AnimationClock, DisplayRefreshRate, duration_to_ns, ns_to_duration};
use super::policy::{
    AnimationLayer, MotionKind, ReducedMotionPolicy, TransitionSpec, animation_layer_for_property,
    apply_reduced_motion_spec, classify_scalar_property,
};
use super::spring::{SpringConfig, SpringState};
use super::tracks::{ActiveTrack, TrackPayload};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct LastObservedStyle {
    pub(super) opacity: f32,
    pub(super) background_color: Option<Color>,
    pub(super) transform: Transform,
}

/// Dirty classification produced by advancing active motion tracks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct MotionDirtyState {
    pub compositor_dirty: bool,
    pub layout_dirty: bool,
}

impl MotionDirtyState {
    pub const fn any(self) -> bool {
        self.compositor_dirty || self.layout_dirty
    }

    pub const fn is_compositor_only(self) -> bool {
        self.compositor_dirty && !self.layout_dirty
    }
}

/// Sans-I/O motion scheduler managing compositor and layout tracks over external monotonic time.
#[derive(Default)]
pub struct MotionEngine {
    pub(super) tracks: HashMap<(WidgetId, String), ActiveTrack>,
    pub(super) observed: HashMap<WidgetId, LastObservedStyle>,
    clock: AnimationClock,
    reduced_motion: bool,
    reduced_motion_policy: ReducedMotionPolicy,
    dirty: bool,
    dirty_state: MotionDirtyState,
    last_tick_ns: Option<u64>,
    deferred_timers: Rc<RefCell<DeferredTimerQueue>>,
}

pub(crate) type TransitionManager = MotionEngine;

impl MotionEngine {
    pub fn new() -> Self {
        Self::default()
    }

    pub(crate) fn with_deferred_timers(deferred_timers: Rc<RefCell<DeferredTimerQueue>>) -> Self {
        Self {
            deferred_timers,
            ..Self::default()
        }
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    pub fn take_dirty(&mut self) -> bool {
        self.dirty_state = MotionDirtyState::default();
        std::mem::replace(&mut self.dirty, false)
    }

    pub const fn dirty_state(&self) -> MotionDirtyState {
        self.dirty_state
    }

    pub fn take_dirty_state(&mut self) -> MotionDirtyState {
        self.dirty = false;
        std::mem::take(&mut self.dirty_state)
    }

    pub fn clock(&self) -> AnimationClock {
        self.clock
    }

    pub fn set_clock_ns(&mut self, now_ns: u64) {
        self.clock.advance_ns(now_ns);
    }

    pub fn set_refresh_rate_hz(&mut self, hz: Option<f32>) {
        self.clock.set_refresh_rate_hz(hz);
    }

    pub fn set_display_refresh_rate(&mut self, rate: DisplayRefreshRate) {
        self.clock.set_refresh_rate_hz(Some(rate.hz()));
    }

    pub fn set_adaptive_refresh_rate(&mut self) {
        self.clock.set_refresh_rate_hz(None);
    }

    pub fn refresh_rate_hz(&self) -> Option<f32> {
        self.clock.refresh_rate_hz()
    }

    pub fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    /// Enables or disables global reduced-motion downgrade, immediately settling active
    /// displacement/spring tracks when enabled.
    pub fn set_reduced_motion(&mut self, enabled: bool) {
        let now_ns = self.clock.now_ns();
        self.set_reduced_motion_at(enabled, now_ns);
    }

    pub fn set_reduced_motion_at(&mut self, enabled: bool, now_ns: u64) {
        if self.reduced_motion == enabled {
            return;
        }
        self.reduced_motion = enabled;
        if enabled && !self.tracks.is_empty() {
            let policy = self.reduced_motion_policy;
            let mut compositor_dirty = false;
            let mut layout_dirty = false;
            for ((_, prop), track) in &mut self.tracks {
                track.downgrade_for_reduced_motion(now_ns, prop, policy);
                match animation_layer_for_property(prop) {
                    AnimationLayer::Compositor => compositor_dirty = true,
                    AnimationLayer::Layout => layout_dirty = true,
                }
            }
            self.dirty = true;
            self.dirty_state.compositor_dirty |= compositor_dirty;
            self.dirty_state.layout_dirty |= layout_dirty;
        }
    }

    pub fn reduced_motion_policy(&self) -> ReducedMotionPolicy {
        self.reduced_motion_policy
    }

    pub fn set_reduced_motion_policy(&mut self, policy: ReducedMotionPolicy) {
        if self.reduced_motion_policy == policy {
            return;
        }
        self.reduced_motion_policy = policy;
        if self.reduced_motion && !self.tracks.is_empty() {
            let now_ns = self.clock.now_ns();
            let mut compositor_dirty = false;
            let mut layout_dirty = false;
            for ((_, prop), track) in &mut self.tracks {
                track.downgrade_for_reduced_motion(now_ns, prop, policy);
                match animation_layer_for_property(prop) {
                    AnimationLayer::Compositor => compositor_dirty = true,
                    AnimationLayer::Layout => layout_dirty = true,
                }
            }
            self.dirty = true;
            self.dirty_state.compositor_dirty |= compositor_dirty;
            self.dirty_state.layout_dirty |= layout_dirty;
        }
    }

    pub fn clear(&mut self) {
        if !self.tracks.is_empty() {
            self.dirty = true;
            self.dirty_state.compositor_dirty = true;
            self.dirty_state.layout_dirty = true;
        }
        self.tracks.clear();
        self.observed.clear();
        self.last_tick_ns = None;
    }

    pub fn remove_widget(&mut self, id: WidgetId) {
        let before = self.tracks.len();
        self.tracks.retain(|(w, _), _| *w != id);
        if self.tracks.len() != before {
            self.dirty = true;
            self.dirty_state.compositor_dirty = true;
        }
        self.observed.remove(&id);
    }

    fn mark_property_dirty(&mut self, property: &str) {
        self.dirty = true;
        match animation_layer_for_property(property) {
            AnimationLayer::Compositor => self.dirty_state.compositor_dirty = true,
            AnimationLayer::Layout => self.dirty_state.layout_dirty = true,
        }
    }

    pub(super) fn insert_track(
        &mut self,
        now_ns: u64,
        id: WidgetId,
        property: String,
        payload: TrackPayload,
    ) {
        self.clock.advance_ns(now_ns);
        let track = ActiveTrack::new(payload, now_ns);
        self.mark_property_dirty(&property);
        self.tracks.insert((id, property), track);
        self.last_tick_ns = Some(now_ns);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start_scalar_ns(
        &mut self,
        now_ns: u64,
        id: WidgetId,
        property: String,
        from: f32,
        to: f32,
        spec: TransitionSpec,
        delay_ns: u64,
    ) {
        let kind = classify_scalar_property(&property);
        let (duration_ns, eff_delay, easing) = apply_reduced_motion_spec(
            kind,
            duration_to_ns(spec.duration),
            delay_ns,
            spec.easing,
            self.reduced_motion,
            self.reduced_motion_policy,
        );
        let start = if duration_ns == 0 && eff_delay == 0 {
            to
        } else {
            from
        };
        self.insert_track(
            now_ns,
            id,
            property,
            TrackPayload::TimedScalar {
                from: start,
                to,
                started_at_ns: now_ns,
                delay_ns: eff_delay,
                duration_ns,
                easing,
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start_color_ns(
        &mut self,
        now_ns: u64,
        id: WidgetId,
        property: String,
        from: Color,
        to: Color,
        spec: TransitionSpec,
        delay_ns: u64,
    ) {
        let (duration_ns, eff_delay, easing) = apply_reduced_motion_spec(
            MotionKind::CrossFade,
            duration_to_ns(spec.duration),
            delay_ns,
            spec.easing,
            self.reduced_motion,
            self.reduced_motion_policy,
        );
        let start = if duration_ns == 0 && eff_delay == 0 {
            to
        } else {
            from
        };
        self.insert_track(
            now_ns,
            id,
            property,
            TrackPayload::TimedColor {
                from: start,
                to,
                started_at_ns: now_ns,
                delay_ns: eff_delay,
                duration_ns,
                easing,
            },
        );
    }

    #[allow(clippy::too_many_arguments)]
    pub fn start_transform_ns(
        &mut self,
        now_ns: u64,
        id: WidgetId,
        property: String,
        from: Transform,
        to: Transform,
        spec: TransitionSpec,
        delay_ns: u64,
    ) {
        let (duration_ns, eff_delay, easing) = apply_reduced_motion_spec(
            MotionKind::Displacement,
            duration_to_ns(spec.duration),
            delay_ns,
            spec.easing,
            self.reduced_motion,
            self.reduced_motion_policy,
        );
        let start = if duration_ns == 0 && eff_delay == 0 {
            to
        } else {
            from
        };
        self.insert_track(
            now_ns,
            id,
            property,
            TrackPayload::TimedTransform {
                from: start,
                to,
                started_at_ns: now_ns,
                delay_ns: eff_delay,
                duration_ns,
                easing,
            },
        );
    }

    /// Starts or seamlessly retargets a velocity-inheriting analytical spring on `(id, property)`.
    #[allow(clippy::too_many_arguments)]
    pub fn start_spring_ns(
        &mut self,
        now_ns: u64,
        id: WidgetId,
        property: String,
        from: f32,
        to: f32,
        config: SpringConfig,
        explicit_velocity: Option<f32>,
    ) {
        self.clock.advance_ns(now_ns);
        if self.reduced_motion {
            let mut spring = SpringState::settled(to, config);
            spring.snap_ns(to, now_ns);
            self.insert_track(now_ns, id, property, TrackPayload::SpringScalar { spring });
            return;
        }
        let key = (id, property);
        if let Some(existing) = self.tracks.get_mut(&key)
            && let TrackPayload::SpringScalar { spring } = &mut existing.payload
            && !spring.is_settled_at_ns(now_ns)
        {
            match explicit_velocity {
                Some(vel) => spring.set_target_with_velocity_ns(to, vel, now_ns),
                None => spring.set_target_ns(to, now_ns),
            }
            spring.set_config(config);
            existing.was_active = !spring.is_settled();
            let prop_layer = animation_layer_for_property(&key.1);
            self.dirty = true;
            match prop_layer {
                AnimationLayer::Compositor => self.dirty_state.compositor_dirty = true,
                AnimationLayer::Layout => self.dirty_state.layout_dirty = true,
            }
            self.last_tick_ns = Some(now_ns);
            return;
        }
        let existing_track = self.tracks.get(&key);
        let start = existing_track
            .and_then(|t| t.sample_scalar(now_ns))
            .unwrap_or(from);
        let initial_vel = explicit_velocity
            .or_else(|| existing_track.and_then(|t| t.sample_velocity(now_ns)))
            .unwrap_or(0.0);
        let spring = SpringState::with_initial_state(start, initial_vel, to, config, now_ns);
        self.insert_track(now_ns, key.0, key.1, TrackPayload::SpringScalar { spring });
    }

    pub fn has_active_ns(&self, now_ns: u64) -> bool {
        self.tracks.values().any(|t| !t.is_finished(now_ns))
    }

    /// Returns the next monotonic wakeup timestamp in nanoseconds, or `None` when completely idle.
    pub fn next_deadline_ns(&self, now_ns: u64, fallback_interval_ns: Option<u64>) -> Option<u64> {
        let mut any_moving = false;
        let mut earliest_end: Option<u64> = None;
        let mut earliest_delayed_start: Option<u64> = None;
        for track in self.tracks.values() {
            if track.is_finished(now_ns) {
                continue;
            }
            let start = track.starts_moving_at_ns();
            if now_ns < start {
                earliest_delayed_start =
                    Some(earliest_delayed_start.map_or(start, |prev| prev.min(start)));
            } else {
                any_moving = true;
                if let Some(end) = track.ends_at_ns() {
                    earliest_end = Some(earliest_end.map_or(end, |prev| prev.min(end)));
                }
            }
        }
        let motion_deadline = if any_moving {
            let frame =
                self.clock
                    .next_frame_deadline_ns(now_ns, earliest_end, fallback_interval_ns);
            Some(earliest_delayed_start.map_or(frame, |s| frame.min(s)))
        } else {
            earliest_delayed_start
        };
        let deferred = self
            .deferred_timers
            .borrow()
            .earliest_pending_deadline()
            .map(duration_to_ns);
        [motion_deadline, deferred].into_iter().flatten().min()
    }

    pub fn next_deadline(&self, now: Duration) -> Option<Duration> {
        self.next_deadline_ns(duration_to_ns(now), None)
            .map(ns_to_duration)
    }

    pub fn advance_to_ns(&mut self, now_ns: u64) -> usize {
        self.clock.advance_ns(now_ns);
        let expired = self
            .deferred_timers
            .borrow_mut()
            .take_expired_pending(ns_to_duration(now_ns));
        let deferred_fired = expired.len();
        for entry in expired {
            (entry.callback)();
        }
        let mut active_count = 0usize;
        let mut completed_active = false;
        let mut compositor_touched = false;
        let mut layout_touched = false;
        for ((_, prop), track) in &mut self.tracks {
            if track.was_active && now_ns >= track.starts_moving_at_ns() {
                active_count += 1;
                track.step_ns(now_ns);
                match animation_layer_for_property(prop) {
                    AnimationLayer::Compositor => compositor_touched = true,
                    AnimationLayer::Layout => layout_touched = true,
                }
                if track.is_finished(now_ns) {
                    completed_active = true;
                }
            }
        }
        self.tracks.retain(|_, track| !track.is_finished(now_ns));
        if active_count > 0 && (self.last_tick_ns != Some(now_ns) || completed_active) {
            self.dirty = true;
            self.dirty_state.compositor_dirty |= compositor_touched;
            self.dirty_state.layout_dirty |= layout_touched;
            self.last_tick_ns = Some(now_ns);
        }
        active_count + deferred_fired
    }

    pub fn advance_to(&mut self, now: Duration) -> usize {
        self.advance_to_ns(duration_to_ns(now))
    }
}
