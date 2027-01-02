//! Declarative UI component protocol, build context, widget nodes, and input events.

mod clipboard;
mod context;
mod event;
#[cfg(test)]
mod event_tests;
mod node;
mod overlay;
mod semantics;
mod traits;

pub use clipboard::{Clipboard, ClipboardImage, ClipboardText};
pub use context::{BuildContext, BuildContextParts, LocalStateStore};
pub use event::{
    DismissEvent, DragEvent, DragEventKind, DragPayload, DropEffect, DropPayload, DroppedFile,
    Event, EventHandler, EventPropagation, ExternalDropEvent, ExternalDropKind, FocusEvent,
    GestureEvent, GestureKind, ImeEvent, ImeEventKind, Key, KeyboardEvent, Modifiers,
    PointerButton, PointerEvent, PointerEventKind, PointerType, ScrollDelta, SwipeDirection,
    WheelEvent, WindowEvent,
};
pub use node::WidgetNode;
pub use overlay::{
    DismissPolicy, DismissReason, OverlayAnchor, OverlaySpec, Placement, PlacementAlign,
    PlacementSide,
};
pub use semantics::WidgetSemantics;
pub use traits::{Component, VoidComponent};
