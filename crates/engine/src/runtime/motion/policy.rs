//! Transition specification, compositor-layer property classification, and reduced-motion policies
//! (ADR-0036 §3).

use std::time::Duration;

use super::clock::duration_to_ns;
use super::easing::Easing;

/// Default maximum cross-fade duration when OS `prefers-reduced-motion` is active.
pub const DEFAULT_REDUCED_MOTION_CROSSFADE: Duration = Duration::from_millis(80);

/// Specification of a timed transition curve.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TransitionSpec {
    pub duration: Duration,
    pub easing: Easing,
}

impl TransitionSpec {
    pub const fn new(duration: Duration, easing: Easing) -> Self {
        Self { duration, easing }
    }
}

/// Rendering layer affected by an animated property.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnimationLayer {
    /// Paint/compositor property (`opacity`, `transform`, `background_color`, etc.) that skips
    /// Taffy relayout and only marks compositor redraw dirty.
    Compositor,
    /// Geometric layout property (`width`, `height`, padding, gap, etc.).
    Layout,
}

/// Returns `true` when `property` is a compositor-layer property that does not require relayout.
pub fn is_compositor_property(property: &str) -> bool {
    matches!(
        property,
        "opacity"
            | "alpha"
            | "transform"
            | "background_color"
            | "background"
            | "color"
            | "border_color"
            | "translate_x"
            | "translate_y"
            | "scale"
            | "scale_x"
            | "scale_y"
            | "rotation"
    ) || property.ends_with("_opacity")
        || property.ends_with("_color")
        || property.ends_with("_transform")
}

/// Classifies an animated property into [`AnimationLayer::Compositor`] or [`AnimationLayer::Layout`].
pub fn animation_layer_for_property(property: &str) -> AnimationLayer {
    if is_compositor_property(property) {
        AnimationLayer::Compositor
    } else {
        AnimationLayer::Layout
    }
}

/// Global automatic downgrade policy applied whenever `reduced_motion == true` (ADR-0036 §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReducedMotionPolicy {
    /// Instantly snap all animations (0ms) regardless of property.
    Instant,
    /// Snap displacement, transform, and spring animations to 0ms while downgrading opacity and
    /// color transitions to an ultra-short linear cross-fade capped at `max_duration`.
    ShortCrossFade { max_duration: Duration },
}

impl Default for ReducedMotionPolicy {
    fn default() -> Self {
        Self::ShortCrossFade {
            max_duration: DEFAULT_REDUCED_MOTION_CROSSFADE,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MotionKind {
    CrossFade,
    Displacement,
}

pub(super) fn classify_scalar_property(property: &str) -> MotionKind {
    if matches!(property, "opacity" | "alpha") || property.ends_with("_opacity") {
        MotionKind::CrossFade
    } else {
        MotionKind::Displacement
    }
}

pub(super) fn apply_reduced_motion_spec(
    kind: MotionKind,
    duration_ns: u64,
    delay_ns: u64,
    easing: Easing,
    reduced_motion: bool,
    policy: ReducedMotionPolicy,
) -> (u64, u64, Easing) {
    if !reduced_motion {
        return (duration_ns, delay_ns, easing);
    }
    match (kind, policy) {
        (MotionKind::CrossFade, ReducedMotionPolicy::ShortCrossFade { max_duration })
            if duration_ns > 0 =>
        {
            let cap = duration_to_ns(max_duration);
            (duration_ns.min(cap), 0, Easing::Linear)
        }
        _ => (0, 0, Easing::Linear),
    }
}
