//! Adaptive-refresh-rate Sans-I/O physical motion engine: analytical damped springs,
//! cubic-bezier curves, keyframes, staggered choreography, compositor-layer transitions,
//! and global reduced-motion downgrade (ADR-0032 / ADR-0033 / ADR-0036 §3).

mod choreography;
mod clock;
mod declarative;
mod easing;
mod engine;
pub mod layout;
mod policy;
pub mod spring;
mod style;
mod tracks;

pub use choreography::{Keyframe, KeyframeTrack, StaggerDirection, StaggerSequence};
pub use clock::{
    AdaptiveFramePacer, AnimationClock, DisplayRefreshRate, NS_PER_MS, duration_to_ns,
    ns_to_duration, ns_to_ms_ceil,
};
pub use easing::{Easing, Interpolate, lerp_color, lerp_f32, lerp_transform};
pub(crate) use engine::TransitionManager;
pub use engine::{MotionDirtyState, MotionEngine};
pub use layout::{
    AnimatedReorderState, CoverflowCardPose, CoverflowCarouselState, SheetTransitionState,
};
pub use policy::{
    AnimationLayer, DEFAULT_REDUCED_MOTION_CROSSFADE, ReducedMotionPolicy, TransitionSpec,
    animation_layer_for_property, is_compositor_property,
};
pub use spring::{SpringConfig, SpringState};

/// Alias for [`MotionEngine`].
pub type AnimationEngine = MotionEngine;
/// Alias for [`AnimationLayer`].
pub type MotionLayer = AnimationLayer;
/// Alias for [`StaggerDirection`].
pub type StaggerOrder = StaggerDirection;
/// Alias for [`StaggerSequence`].
pub type StaggerSchedule = StaggerSequence;

#[cfg(test)]
mod tests;
