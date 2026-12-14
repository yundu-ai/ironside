//! Ironside UI Runtime
//!
//! 负责组件更新、生命周期协调、事件分发和调度。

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
