//! Declarative UI component protocol, build context, widget nodes, and input events.

mod clipboard;
#[allow(clippy::module_inception)]
mod component;
mod context;
mod event;
#[cfg(test)]
mod event_tests;
mod node;
mod overlay;
mod semantics;

pub use clipboard::{Clipboard, ClipboardText};
pub use component::{Component, VoidComponent};
pub use context::BuildContext;
pub use event::{
    DismissEvent, DropPayload, DroppedFile, Event, EventHandler, EventPropagation,
    ExternalDropEvent, ExternalDropKind, FocusEvent, ImeEvent, ImeEventKind, Key, KeyboardEvent,
    Modifiers, PointerButton, PointerEvent, PointerEventKind, PointerType, ScrollDelta, WheelEvent,
    WindowEvent,
};
pub use node::WidgetNode;
pub use overlay::{
    DismissPolicy, DismissReason, OverlayAnchor, OverlaySpec, Placement, PlacementAlign,
    PlacementSide,
};
pub use semantics::WidgetSemantics;
