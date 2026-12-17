//! Reactive UI runtime: component reconciliation, lifecycle hooks, focus management, and event dispatch.

mod adapter;
mod change;
mod clock;
mod dispatch;
mod keymap;
mod pointer;
mod reconcile;
#[allow(clippy::module_inception)]
mod runtime;

pub use change::{ChangeSubscription, WidgetChanges};
pub use clock::{DoubleClickConfig, TimerId};
pub use ironside_core::component::{
    Clipboard, ClipboardText, DropPayload, DroppedFile, Event, EventPropagation, ExternalDropEvent,
    ExternalDropKind, FocusEvent, ImeEvent, ImeEventKind, Key, KeyboardEvent, Modifiers,
    PointerButton, PointerEvent, PointerEventKind, PointerType, ScrollDelta, WheelEvent,
    WindowEvent,
};
pub use ironside_core::style::WidgetInteractionState;
pub use keymap::{EditCommand, Keymap, MemoryClipboard};
pub use runtime::Runtime;
