//! Ironside Widget Tree
//!
//! Widget Tree 是 Runtime 管理的组件实例与语义节点结构。

mod changes;
mod tree;
#[allow(clippy::module_inception)]
mod widget;

pub use changes::WidgetChanges;
pub use tree::WidgetTree;
pub use widget::{Widget, WidgetKind};
