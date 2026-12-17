//! Sans-I/O style transitions driven by [`Runtime`]'s host-supplied clock (Ticket 32).

use std::collections::HashMap;
use std::time::Duration;

use ironside_core::style::Color;
use ironside_core::types::WidgetId;

use super::Runtime;

const FRAME_STEP: Duration = Duration::from_millis(16);

/// Easing curve applied to normalized transition progress `t ∈ [0.0, 1.0]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Easing {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
}

impl Easing {
    pub fn sample(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseIn => t * t,
            Self::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
            Self::EaseInOut => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) * 0.5
                }
            }
        }
    }
}

/// Interpolates two finite scalars linearly at `t ∈ [0.0, 1.0]`.
pub fn lerp_f32(from: f32, to: f32, t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    from + (to - from) * t
}

/// Interpolates two RGBA colors channel-by-channel at `t ∈ [0.0, 1.0]`.
pub fn lerp_color(from: Color, to: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let ch = |a: u8, b: u8| -> u8 {
        (f32::from(a) + (f32::from(b) - f32::from(a)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color::rgba(
        ch(from.r, to.r),
        ch(from.g, to.g),
        ch(from.b, to.b),
        ch(from.a, to.a),
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TransitionSpec {
    pub duration: Duration,
    pub easing: Easing,
}

impl TransitionSpec {
    pub const fn new(duration: Duration, easing: Easing) -> Self {
        Self { duration, easing }
    }
}

#[derive(Debug, Clone, Copy)]
enum TransitionValue {
    Scalar { from: f32, to: f32 },
    Color { from: Color, to: Color },
}

#[derive(Debug, Clone, Copy)]
struct ActiveTransition {
    started_at: Duration,
    spec: TransitionSpec,
    value: TransitionValue,
}

impl ActiveTransition {
    fn ends_at(&self) -> Duration {
        self.started_at.saturating_add(self.spec.duration)
    }

    fn progress(&self, now: Duration) -> f32 {
        let total = self.spec.duration.as_secs_f32();
        if total <= 0.0 {
            return 1.0;
        }
        let elapsed = now.saturating_sub(self.started_at).as_secs_f32();
        self.spec.easing.sample((elapsed / total).clamp(0.0, 1.0))
    }

    fn is_finished(&self, now: Duration) -> bool {
        now >= self.ends_at()
    }
}

#[derive(Default)]
pub(crate) struct TransitionManager {
    tracks: HashMap<(WidgetId, String), ActiveTransition>,
}

impl TransitionManager {
    pub(crate) fn clear(&mut self) {
        self.tracks.clear();
    }

    pub(crate) fn remove_widget(&mut self, id: WidgetId) {
        self.tracks.retain(|(w, _), _| *w != id);
    }

    pub(crate) fn start_scalar(
        &mut self,
        now: Duration,
        id: WidgetId,
        property: String,
        from: f32,
        to: f32,
        spec: TransitionSpec,
    ) {
        self.tracks.insert(
            (id, property),
            ActiveTransition {
                started_at: now,
                spec,
                value: TransitionValue::Scalar { from, to },
            },
        );
    }

    pub(crate) fn start_color(
        &mut self,
        now: Duration,
        id: WidgetId,
        property: String,
        from: Color,
        to: Color,
        spec: TransitionSpec,
    ) {
        self.tracks.insert(
            (id, property),
            ActiveTransition {
                started_at: now,
                spec,
                value: TransitionValue::Color { from, to },
            },
        );
    }

    pub(crate) fn sample_scalar(&self, now: Duration, id: WidgetId, property: &str) -> Option<f32> {
        let track = self.tracks.get(&(id, property.to_string()))?;
        match track.value {
            TransitionValue::Scalar { from, to } => Some(lerp_f32(from, to, track.progress(now))),
            TransitionValue::Color { .. } => None,
        }
    }

    pub(crate) fn sample_color(
        &self,
        now: Duration,
        id: WidgetId,
        property: &str,
    ) -> Option<Color> {
        let track = self.tracks.get(&(id, property.to_string()))?;
        match track.value {
            TransitionValue::Color { from, to } => Some(lerp_color(from, to, track.progress(now))),
            TransitionValue::Scalar { .. } => None,
        }
    }

    pub(crate) fn has_active(&self, now: Duration) -> bool {
        self.tracks.values().any(|t| !t.is_finished(now))
    }

    pub(crate) fn next_deadline(&self, now: Duration) -> Option<Duration> {
        let mut earliest_end: Option<Duration> = None;
        for track in self.tracks.values() {
            if !track.is_finished(now) {
                let end = track.ends_at();
                earliest_end = Some(earliest_end.map_or(end, |prev| prev.min(end)));
            }
        }
        earliest_end.map(|end| now.saturating_add(FRAME_STEP).min(end))
    }

    pub(crate) fn advance_to(&mut self, now: Duration) -> usize {
        let active_count = self.tracks.len();
        self.tracks.retain(|_, track| !track.is_finished(now));
        active_count
    }
}

impl Runtime {
    pub fn start_scalar_transition(
        &mut self,
        id: WidgetId,
        property: impl Into<String>,
        from: f32,
        to: f32,
        spec: TransitionSpec,
    ) {
        let now = self.clock.now();
        self.transitions
            .start_scalar(now, id, property.into(), from, to, spec);
    }

    pub fn start_color_transition(
        &mut self,
        id: WidgetId,
        property: impl Into<String>,
        from: Color,
        to: Color,
        spec: TransitionSpec,
    ) {
        let now = self.clock.now();
        self.transitions
            .start_color(now, id, property.into(), from, to, spec);
    }

    pub fn sample_scalar_transition(&self, id: WidgetId, property: &str) -> Option<f32> {
        self.transitions
            .sample_scalar(self.clock.now(), id, property)
    }

    pub fn sample_color_transition(&self, id: WidgetId, property: &str) -> Option<Color> {
        self.transitions
            .sample_color(self.clock.now(), id, property)
    }

    pub fn has_active_transitions(&self) -> bool {
        self.transitions.has_active(self.clock.now())
    }
}
