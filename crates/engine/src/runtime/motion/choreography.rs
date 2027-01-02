//! Multi-stop keyframe tracks and staggered choreography driven by monotonic nanosecond time
//! (ADR-0036 §3).

use std::time::Duration;

use super::clock::{duration_to_ns, ns_to_duration};
use super::easing::{Easing, Interpolate};

/// Single stop inside a [`KeyframeTrack`].
///
/// `easing` shapes the segment from this stop to the subsequent stop (WAAPI / CSS semantics).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Keyframe<T> {
    /// Normalized position along the track in `[0.0, 1.0]`.
    pub offset: f32,
    pub value: T,
    pub easing: Easing,
}

impl<T> Keyframe<T> {
    pub fn new(offset: f32, value: T) -> Self {
        let clamped = if offset.is_finite() {
            offset.clamp(0.0, 1.0)
        } else {
            0.0
        };
        Self {
            offset: clamped,
            value,
            easing: Easing::Linear,
        }
    }

    pub const fn with_easing(mut self, easing: Easing) -> Self {
        self.easing = easing;
        self
    }
}

/// Frame-rate-independent multi-stop keyframe animation track.
#[derive(Debug, Clone, PartialEq)]
pub struct KeyframeTrack<T> {
    duration_ns: u64,
    delay_ns: u64,
    keyframes: Vec<Keyframe<T>>,
}

impl<T> KeyframeTrack<T> {
    /// Creates a keyframe track sorted stably by normalized `offset ∈ [0.0, 1.0]`.
    pub fn new(duration: Duration, mut keyframes: Vec<Keyframe<T>>) -> Self {
        for kf in &mut keyframes {
            kf.offset = if kf.offset.is_finite() {
                kf.offset.clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
        keyframes.sort_by(|a, b| a.offset.total_cmp(&b.offset));
        Self {
            duration_ns: duration_to_ns(duration),
            delay_ns: 0,
            keyframes,
        }
    }

    pub const fn with_delay(mut self, delay: Duration) -> Self {
        self.delay_ns = duration_to_ns(delay);
        self
    }

    pub const fn duration_ns(&self) -> u64 {
        self.duration_ns
    }

    pub const fn duration(&self) -> Duration {
        ns_to_duration(self.duration_ns)
    }

    pub const fn delay_ns(&self) -> u64 {
        self.delay_ns
    }

    pub const fn delay(&self) -> Duration {
        ns_to_duration(self.delay_ns)
    }

    pub const fn total_duration_ns(&self) -> u64 {
        self.delay_ns.saturating_add(self.duration_ns)
    }

    pub const fn total_duration(&self) -> Duration {
        ns_to_duration(self.total_duration_ns())
    }

    pub fn keyframes(&self) -> &[Keyframe<T>] {
        &self.keyframes
    }

    pub fn is_finished_ns(&self, elapsed_ns: u64) -> bool {
        self.keyframes.is_empty() || elapsed_ns >= self.total_duration_ns()
    }
}

impl<T: Copy> KeyframeTrack<T> {
    pub fn initial_value(&self) -> Option<T> {
        self.keyframes.first().map(|kf| kf.value)
    }

    pub fn final_value(&self) -> Option<T> {
        self.keyframes.last().map(|kf| kf.value)
    }
}

impl<T: Interpolate> KeyframeTrack<T> {
    /// Samples the track at monotonic `elapsed_ns` since start without side effects.
    pub fn sample_at_ns(&self, elapsed_ns: u64) -> Option<T> {
        let first = self.keyframes.first()?;
        if self.keyframes.len() == 1 || elapsed_ns <= self.delay_ns {
            return Some(first.value);
        }
        let last = self.keyframes.last()?;
        let active_ns = elapsed_ns - self.delay_ns;
        if self.duration_ns == 0 || active_ns >= self.duration_ns {
            return Some(last.value);
        }

        let progress = (active_ns as f64 / self.duration_ns as f64).clamp(0.0, 1.0) as f32;
        if progress <= first.offset {
            return Some(first.value);
        }
        if progress >= last.offset {
            return Some(last.value);
        }

        let mut seg_idx = 0;
        while seg_idx + 1 < self.keyframes.len() && self.keyframes[seg_idx + 1].offset <= progress {
            seg_idx += 1;
        }
        let a = &self.keyframes[seg_idx];
        let Some(b) = self.keyframes.get(seg_idx + 1) else {
            return Some(a.value);
        };
        let span = b.offset - a.offset;
        if span <= 1e-6 {
            return Some(b.value);
        }
        let local_t = ((progress - a.offset) / span).clamp(0.0, 1.0);
        let eased = a.easing.sample(local_t);
        Some(a.value.interpolate(b.value, eased))
    }

    pub fn sample_at(&self, elapsed: Duration) -> Option<T> {
        self.sample_at_ns(duration_to_ns(elapsed))
    }
}

/// Ordering strategy for [`StaggerSequence`] item start offsets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum StaggerDirection {
    #[default]
    Forward,
    Reverse,
    FromCenter,
}

/// Deterministic staggered choreography schedule for coordinating `N` items over monotonic time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StaggerSequence {
    pub item_count: usize,
    pub item_duration: Duration,
    pub stagger_delay: Duration,
    pub initial_delay: Duration,
    pub easing: Easing,
    pub direction: StaggerDirection,
}

impl StaggerSequence {
    pub const fn new(item_count: usize, item_duration: Duration, stagger_delay: Duration) -> Self {
        Self {
            item_count,
            item_duration,
            stagger_delay,
            initial_delay: Duration::ZERO,
            easing: Easing::Linear,
            direction: StaggerDirection::Forward,
        }
    }

    pub const fn with_initial_delay(mut self, initial_delay: Duration) -> Self {
        self.initial_delay = initial_delay;
        self
    }

    pub const fn with_easing(mut self, easing: Easing) -> Self {
        self.easing = easing;
        self
    }

    pub const fn with_direction(mut self, direction: StaggerDirection) -> Self {
        self.direction = direction;
        self
    }

    /// Returns the stagger rank (step multiplier) for item `index`.
    pub fn step_rank(&self, index: usize) -> usize {
        if self.item_count <= 1 {
            return 0;
        }
        let clamped = index.min(self.item_count - 1);
        match self.direction {
            StaggerDirection::Forward => clamped,
            StaggerDirection::Reverse => (self.item_count - 1) - clamped,
            StaggerDirection::FromCenter => {
                let twice_center = self.item_count - 1;
                (2 * clamped).abs_diff(twice_center) / 2
            }
        }
    }

    /// Start timestamp offset in nanoseconds for item `index`.
    pub fn item_start_ns(&self, index: usize) -> u64 {
        let rank = self.step_rank(index) as u64;
        duration_to_ns(self.initial_delay)
            .saturating_add(duration_to_ns(self.stagger_delay).saturating_mul(rank))
    }

    /// Completion timestamp offset in nanoseconds for item `index`.
    pub fn item_end_ns(&self, index: usize) -> u64 {
        self.item_start_ns(index)
            .saturating_add(duration_to_ns(self.item_duration))
    }

    /// Total choreography duration in nanoseconds across all items (`0` when empty).
    pub fn total_duration_ns(&self) -> u64 {
        if self.item_count == 0 {
            return 0;
        }
        let max_rank = match self.direction {
            StaggerDirection::Forward | StaggerDirection::Reverse => self.item_count - 1,
            StaggerDirection::FromCenter => self.step_rank(0),
        } as u64;
        duration_to_ns(self.initial_delay)
            .saturating_add(duration_to_ns(self.stagger_delay).saturating_mul(max_rank))
            .saturating_add(duration_to_ns(self.item_duration))
    }

    pub fn total_duration(&self) -> Duration {
        ns_to_duration(self.total_duration_ns())
    }

    /// Samples normalized eased progress in `[0.0, 1.0]` for item `index` at `elapsed_ns`.
    pub fn sample_item_ns(&self, index: usize, elapsed_ns: u64) -> f32 {
        if self.item_count == 0 || index >= self.item_count {
            return 1.0;
        }
        let start = self.item_start_ns(index);
        if elapsed_ns < start {
            return 0.0;
        }
        let dur = duration_to_ns(self.item_duration);
        if dur == 0 {
            return 1.0;
        }
        let local = elapsed_ns - start;
        if local >= dur {
            return 1.0;
        }
        let t = (local as f64 / dur as f64).clamp(0.0, 1.0) as f32;
        self.easing.sample(t)
    }

    pub fn sample_item(&self, index: usize, elapsed: Duration) -> f32 {
        self.sample_item_ns(index, duration_to_ns(elapsed))
    }

    /// Samples item progress honoring global `reduced_motion` (instant settlement when enabled).
    pub fn sample_item_with_reduced_motion_ns(
        &self,
        index: usize,
        elapsed_ns: u64,
        reduced_motion: bool,
    ) -> f32 {
        if reduced_motion {
            1.0
        } else {
            self.sample_item_ns(index, elapsed_ns)
        }
    }

    pub fn is_finished_ns(&self, elapsed_ns: u64) -> bool {
        self.item_count == 0 || elapsed_ns >= self.total_duration_ns()
    }
}
