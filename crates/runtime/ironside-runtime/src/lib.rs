//! Ironside UI Runtime
//!
//! 负责组件更新、生命周期协调、事件分发和调度。

mod adapter;
mod event;
mod runtime;

pub use event::{
    Event, FocusEvent, Key, KeyboardEvent, Modifiers, PointerButton, PointerEvent, WindowEvent,
};
pub use runtime::Runtime;
