//! Reactive UI runtime: component reconciliation, lifecycle hooks, focus management, and event dispatch.

mod adapter;
mod caret;
mod change;
mod clock;
mod dirty;
mod dispatch;
mod dnd;
mod env;
mod focus;
pub mod gesture;
mod ime;
mod keymap;
pub mod motion;
mod overlay;
mod pointer;
mod reconcile;
pub(crate) mod scroll;
pub(crate) mod scroll_bounds;
mod semantic_projection;
mod state;
#[cfg(test)]
mod state_tests;
mod ui_proxy;

pub use caret::CARET_BLINK_INTERVAL;
pub use change::{ChangeSubscription, WidgetChanges};
pub use clock::{DoubleClickConfig, TimerId};
pub use dirty::{
    RuntimeDirtyFlags, cancel_deferred_timer, release_pointer_capture, request_pointer_capture,
    schedule_deferred_timer, schedule_unowned_timer,
};
pub use gesture::{
    ArenaOutcome, ArenaParticipant, ArenaRecognizerKind, AxisScrollPhysics, GestureArena,
    GestureRecognizer, NestedScrollContainer, NestedScrollResult, ScreenEdge, ScrollAxisLock,
    ScrollPhysicsProfile, resolve_nested_scroll_delta,
};
pub use ime::ImeSnapshot;
pub use ironside_core::component::{
    Clipboard, ClipboardText, DismissEvent, DismissPolicy, DismissReason, DragEvent, DragEventKind,
    DragPayload, DropEffect, DropPayload, DroppedFile, Event, EventPropagation, ExternalDropEvent,
    ExternalDropKind, FocusEvent, GestureEvent, GestureKind, ImeEvent, ImeEventKind, Key,
    KeyboardEvent, Modifiers, OverlayAnchor, OverlaySpec, Placement, PlacementAlign, PlacementSide,
    PointerButton, PointerEvent, PointerEventKind, PointerType, ScrollDelta, SwipeDirection,
    WheelEvent, WidgetSemantics, WindowEvent,
};
pub use ironside_core::style::WidgetInteractionState;
pub use keymap::{EditCommand, Keymap, MemoryClipboard};
pub use motion::{
    AdaptiveFramePacer, AnimatedReorderState, AnimationClock, AnimationEngine, AnimationLayer,
    CoverflowCardPose, CoverflowCarouselState, DEFAULT_REDUCED_MOTION_CROSSFADE,
    DisplayRefreshRate, Easing, Interpolate, Keyframe, KeyframeTrack, MotionDirtyState,
    MotionEngine, MotionLayer, ReducedMotionPolicy, SheetTransitionState, SpringConfig,
    SpringState, StaggerDirection, StaggerOrder, StaggerSchedule, StaggerSequence, TransitionSpec,
    animation_layer_for_property, is_compositor_property, lerp_color, lerp_f32, lerp_transform,
};
pub use overlay::{OverlayEntry, TooltipDelay};
pub use scroll::ScrollOffset;
pub use scroll_bounds::max_scroll_bounds;
pub use semantic_projection::project_widget_tree_to_semantic_tree;
pub use state::Runtime;
pub use ui_proxy::{UiProxy, UiTask, UiTaskQueue, WakeCallback, ui_channel};
