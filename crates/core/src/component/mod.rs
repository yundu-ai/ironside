//! Ironside 组件定义
//!
//! 组件是 UI 的基本构建块，负责描述 UI 语义、属性、状态订阅和子组件组合。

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
