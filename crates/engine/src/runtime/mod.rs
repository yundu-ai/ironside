//! Reactive UI runtime: component reconciliation, lifecycle hooks, focus management, and event dispatch.

mod adapter;
mod change;
mod clock;
mod dispatch;
mod pointer;
mod reconcile;
#[allow(clippy::module_inception)]
mod runtime;

pub use change::{ChangeSubscription, WidgetChanges};
pub use clock::{DoubleClickConfig, TimerId};
pub use ironside_core::component::{
    DropPayload, DroppedFile, Event, EventPropagation, ExternalDropEvent, ExternalDropKind,
    FocusEvent, ImeEvent, ImeEventKind, Key, KeyboardEvent, Modifiers, PointerButton, PointerEvent,
    PointerEventKind, PointerType, ScrollDelta, WheelEvent, WindowEvent,
};
pub use ironside_core::style::WidgetInteractionState;
pub use runtime::Runtime;
