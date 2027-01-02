//! Internal active animation track payloads, nanosecond sampling, and dynamic reduced-motion
//! downgrade (ADR-0036 §3).

use std::time::Duration;

use ironside_core::geometry::Transform;
use ironside_core::style::Color;

use super::choreography::{Keyframe, KeyframeTrack};
use super::clock::duration_to_ns;
use super::easing::{Easing, lerp_color, lerp_f32, lerp_transform};
use super::policy::{MotionKind, ReducedMotionPolicy, classify_scalar_property};
use super::spring::SpringState;

#[derive(Debug, Clone)]
pub(super) enum TrackPayload {
    TimedScalar {
        from: f32,
        to: f32,
        started_at_ns: u64,
        delay_ns: u64,
        duration_ns: u64,
        easing: Easing,
    },
    TimedColor {
        from: Color,
        to: Color,
        started_at_ns: u64,
        delay_ns: u64,
        duration_ns: u64,
        easing: Easing,
    },
    TimedTransform {
        from: Transform,
        to: Transform,
        started_at_ns: u64,
        delay_ns: u64,
        duration_ns: u64,
        easing: Easing,
    },
    SpringScalar {
        spring: SpringState,
    },
    KeyframeScalar {
        started_at_ns: u64,
        track: KeyframeTrack<f32>,
    },
    KeyframeColor {
        started_at_ns: u64,
        track: KeyframeTrack<Color>,
    },
    KeyframeTransform {
        started_at_ns: u64,
        track: KeyframeTrack<Transform>,
    },
}

#[derive(Debug, Clone)]
pub(super) struct ActiveTrack {
    pub(super) payload: TrackPayload,
    /// `true` when the track required time progression after start (separates active animations
    /// from 0ms instant/reduced-motion tracks so idle ticks never emit spurious redraw dirties).
    pub(super) was_active: bool,
}

fn timed_progress(
    now_ns: u64,
    started_at_ns: u64,
    delay_ns: u64,
    duration_ns: u64,
    easing: Easing,
) -> f32 {
    let move_start = started_at_ns.saturating_add(delay_ns);
    if duration_ns == 0 {
        return if now_ns >= move_start { 1.0 } else { 0.0 };
    }
    if now_ns <= move_start {
        return 0.0;
    }
    let elapsed = now_ns - move_start;
    if elapsed >= duration_ns {
        return 1.0;
    }
    let t = (elapsed as f64 / duration_ns as f64).clamp(0.0, 1.0) as f32;
    easing.sample(t)
}

impl ActiveTrack {
    pub(super) fn new(payload: TrackPayload, now_ns: u64) -> Self {
        let mut track = Self {
            payload,
            was_active: false,
        };
        track.was_active = !track.is_finished(now_ns);
        track
    }

    pub(super) fn starts_moving_at_ns(&self) -> u64 {
        match &self.payload {
            TrackPayload::TimedScalar {
                started_at_ns,
                delay_ns,
                ..
            }
            | TrackPayload::TimedColor {
                started_at_ns,
                delay_ns,
                ..
            }
            | TrackPayload::TimedTransform {
                started_at_ns,
                delay_ns,
                ..
            } => started_at_ns.saturating_add(*delay_ns),
            TrackPayload::SpringScalar { .. } => 0,
            TrackPayload::KeyframeScalar {
                started_at_ns,
                track,
            } => started_at_ns.saturating_add(track.delay_ns()),
            TrackPayload::KeyframeColor {
                started_at_ns,
                track,
            } => started_at_ns.saturating_add(track.delay_ns()),
            TrackPayload::KeyframeTransform {
                started_at_ns,
                track,
            } => started_at_ns.saturating_add(track.delay_ns()),
        }
    }

    pub(super) fn ends_at_ns(&self) -> Option<u64> {
        match &self.payload {
            TrackPayload::TimedScalar {
                started_at_ns,
                delay_ns,
                duration_ns,
                ..
            }
            | TrackPayload::TimedColor {
                started_at_ns,
                delay_ns,
                duration_ns,
                ..
            }
            | TrackPayload::TimedTransform {
                started_at_ns,
                delay_ns,
                duration_ns,
                ..
            } => Some(
                started_at_ns
                    .saturating_add(*delay_ns)
                    .saturating_add(*duration_ns),
            ),
            TrackPayload::SpringScalar { .. } => None,
            TrackPayload::KeyframeScalar {
                started_at_ns,
                track,
            } => Some(started_at_ns.saturating_add(track.total_duration_ns())),
            TrackPayload::KeyframeColor {
                started_at_ns,
                track,
            } => Some(started_at_ns.saturating_add(track.total_duration_ns())),
            TrackPayload::KeyframeTransform {
                started_at_ns,
                track,
            } => Some(started_at_ns.saturating_add(track.total_duration_ns())),
        }
    }

    pub(super) fn is_finished(&self, now_ns: u64) -> bool {
        match &self.payload {
            TrackPayload::SpringScalar { spring } => spring.is_settled_at_ns(now_ns),
            _ => self.ends_at_ns().is_none_or(|end| now_ns >= end),
        }
    }

    pub(super) fn step_ns(&mut self, now_ns: u64) {
        if let TrackPayload::SpringScalar { spring } = &mut self.payload {
            let _ = spring.step_ns(now_ns);
        }
    }

    pub(super) fn sample_scalar(&self, now_ns: u64) -> Option<f32> {
        match &self.payload {
            TrackPayload::TimedScalar {
                from,
                to,
                started_at_ns,
                delay_ns,
                duration_ns,
                easing,
            } => Some(lerp_f32(
                *from,
                *to,
                timed_progress(now_ns, *started_at_ns, *delay_ns, *duration_ns, *easing),
            )),
            TrackPayload::SpringScalar { spring } => Some(spring.sample_ns(now_ns).0),
            TrackPayload::KeyframeScalar {
                started_at_ns,
                track,
            } => track.sample_at_ns(now_ns.saturating_sub(*started_at_ns)),
            _ => None,
        }
    }

    pub(super) fn sample_velocity(&self, now_ns: u64) -> Option<f32> {
        match &self.payload {
            TrackPayload::SpringScalar { spring } => Some(spring.sample_ns(now_ns).1),
            TrackPayload::TimedScalar { .. } | TrackPayload::KeyframeScalar { .. } => {
                if self.is_finished(now_ns) || now_ns < self.starts_moving_at_ns() {
                    return Some(0.0);
                }
                const EPS_NS: u64 = 100_000; // 0.1ms symmetric finite difference
                let t0 = now_ns.saturating_sub(EPS_NS);
                let t1 = now_ns.saturating_add(EPS_NS);
                let dt_sec = (t1 - t0) as f64 * 1e-9;
                if dt_sec <= 0.0 {
                    return Some(0.0);
                }
                let v0 = self.sample_scalar(t0)?;
                let v1 = self.sample_scalar(t1)?;
                Some(((f64::from(v1) - f64::from(v0)) / dt_sec) as f32)
            }
            _ => None,
        }
    }

    pub(super) fn sample_color(&self, now_ns: u64) -> Option<Color> {
        match &self.payload {
            TrackPayload::TimedColor {
                from,
                to,
                started_at_ns,
                delay_ns,
                duration_ns,
                easing,
            } => Some(lerp_color(
                *from,
                *to,
                timed_progress(now_ns, *started_at_ns, *delay_ns, *duration_ns, *easing),
            )),
            TrackPayload::KeyframeColor {
                started_at_ns,
                track,
            } => track.sample_at_ns(now_ns.saturating_sub(*started_at_ns)),
            _ => None,
        }
    }

    pub(super) fn sample_transform(&self, now_ns: u64) -> Option<Transform> {
        match &self.payload {
            TrackPayload::TimedTransform {
                from,
                to,
                started_at_ns,
                delay_ns,
                duration_ns,
                easing,
            } => Some(lerp_transform(
                *from,
                *to,
                timed_progress(now_ns, *started_at_ns, *delay_ns, *duration_ns, *easing),
            )),
            TrackPayload::KeyframeTransform {
                started_at_ns,
                track,
            } => track.sample_at_ns(now_ns.saturating_sub(*started_at_ns)),
            _ => None,
        }
    }

    /// Immediately downgrades an in-flight track when `reduced_motion` is toggled on dynamically.
    pub(super) fn downgrade_for_reduced_motion(
        &mut self,
        now_ns: u64,
        property: &str,
        policy: ReducedMotionPolicy,
    ) {
        let cap_ns = match policy {
            ReducedMotionPolicy::Instant => 0,
            ReducedMotionPolicy::ShortCrossFade { max_duration } => duration_to_ns(max_duration),
        };
        let crossfade = classify_scalar_property(property) == MotionKind::CrossFade;
        match &mut self.payload {
            TrackPayload::SpringScalar { spring } => {
                spring.snap_ns(spring.target, now_ns);
                self.was_active = false;
            }
            TrackPayload::TimedTransform {
                from,
                to,
                started_at_ns,
                delay_ns,
                duration_ns,
                easing,
            } => {
                *from = *to;
                *started_at_ns = now_ns;
                *delay_ns = 0;
                *duration_ns = 0;
                *easing = Easing::Linear;
                self.was_active = false;
            }
            TrackPayload::KeyframeTransform {
                started_at_ns,
                track,
            } => {
                let end = track.final_value().unwrap_or_else(Transform::identity);
                *started_at_ns = now_ns;
                *track = KeyframeTrack::new(Duration::ZERO, vec![Keyframe::new(1.0, end)]);
                self.was_active = false;
            }
            TrackPayload::TimedScalar {
                from,
                to,
                started_at_ns,
                delay_ns,
                duration_ns,
                easing,
            } => {
                let cur = lerp_f32(
                    *from,
                    *to,
                    timed_progress(now_ns, *started_at_ns, *delay_ns, *duration_ns, *easing),
                );
                let rem = started_at_ns
                    .saturating_add(*delay_ns)
                    .saturating_add(*duration_ns)
                    .saturating_sub(now_ns);
                let next_dur = if crossfade { rem.min(cap_ns) } else { 0 };
                *from = if next_dur == 0 { *to } else { cur };
                *started_at_ns = now_ns;
                *delay_ns = 0;
                *duration_ns = next_dur;
                *easing = Easing::Linear;
                self.was_active = next_dur > 0;
            }
            TrackPayload::TimedColor {
                from,
                to,
                started_at_ns,
                delay_ns,
                duration_ns,
                easing,
            } => {
                let cur = lerp_color(
                    *from,
                    *to,
                    timed_progress(now_ns, *started_at_ns, *delay_ns, *duration_ns, *easing),
                );
                let rem = started_at_ns
                    .saturating_add(*delay_ns)
                    .saturating_add(*duration_ns)
                    .saturating_sub(now_ns);
                let next_dur = rem.min(cap_ns);
                *from = if next_dur == 0 { *to } else { cur };
                *started_at_ns = now_ns;
                *delay_ns = 0;
                *duration_ns = next_dur;
                *easing = Easing::Linear;
                self.was_active = next_dur > 0;
            }
            TrackPayload::KeyframeScalar {
                started_at_ns,
                track,
            } => {
                let elapsed = now_ns.saturating_sub(*started_at_ns);
                let cur = track.sample_at_ns(elapsed).unwrap_or(0.0);
                let end = track.final_value().unwrap_or(cur);
                let next_dur = if crossfade {
                    track
                        .total_duration_ns()
                        .saturating_sub(elapsed)
                        .min(cap_ns)
                } else {
                    0
                };
                self.payload = TrackPayload::TimedScalar {
                    from: if next_dur == 0 { end } else { cur },
                    to: end,
                    started_at_ns: now_ns,
                    delay_ns: 0,
                    duration_ns: next_dur,
                    easing: Easing::Linear,
                };
                self.was_active = next_dur > 0;
            }
            TrackPayload::KeyframeColor {
                started_at_ns,
                track,
            } => {
                let elapsed = now_ns.saturating_sub(*started_at_ns);
                let cur = track.sample_at_ns(elapsed).unwrap_or_else(Color::black);
                let end = track.final_value().unwrap_or(cur);
                let next_dur = track
                    .total_duration_ns()
                    .saturating_sub(elapsed)
                    .min(cap_ns);
                self.payload = TrackPayload::TimedColor {
                    from: if next_dur == 0 { end } else { cur },
                    to: end,
                    started_at_ns: now_ns,
                    delay_ns: 0,
                    duration_ns: next_dur,
                    easing: Easing::Linear,
                };
                self.was_active = next_dur > 0;
            }
        }
    }
}
