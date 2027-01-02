//! Deterministic, Sans-I/O gesture recognition, Gesture Arena arbitration, and nested scroll
//! physics coordination (ADR-0032).

mod arena;
pub mod physics;
mod recognizer;
#[cfg(test)]
mod tests;

pub use arena::{
    ArenaOutcome, ArenaParticipant, ArenaRecognizerKind, GestureArena, NestedScrollContainer,
    NestedScrollResult, ScreenEdge, ScrollAxisLock, resolve_nested_scroll_delta,
};
pub use physics::{AxisScrollPhysics, ScrollPhysicsProfile};
pub use recognizer::{GestureRecognizer, is_back_swipe_direction};
