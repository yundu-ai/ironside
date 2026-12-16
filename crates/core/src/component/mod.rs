//! Declarative UI component protocol, build context, widget nodes, and input events.

#[allow(clippy::module_inception)]
mod component;
mod context;
mod event;
mod node;

pub use component::{Component, VoidComponent};
pub use context::BuildContext;
pub use event::{
    Event, EventHandler, EventPropagation, FocusEvent, Key, KeyboardEvent, Modifiers,
    PointerButton, PointerEvent, WindowEvent,
};
pub use node::WidgetNode;
