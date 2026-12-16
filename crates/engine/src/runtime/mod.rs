//! Reactive UI runtime: component reconciliation, lifecycle hooks, focus management, and event dispatch.

mod adapter;
mod change;
mod dispatch;
mod reconcile;
#[allow(clippy::module_inception)]
mod runtime;

pub use change::{ChangeSubscription, WidgetChanges};
pub use ironside_core::component::{
    Event, EventPropagation, FocusEvent, Key, KeyboardEvent, Modifiers, PointerButton,
    PointerEvent, WindowEvent,
};
pub use runtime::Runtime;
