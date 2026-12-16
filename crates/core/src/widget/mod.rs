//! Instantiated widget tree snapshots and incremental change sets managed by `Runtime`.

mod changes;
mod tree;
#[allow(clippy::module_inception)]
mod widget;

pub use changes::WidgetChanges;
pub use tree::WidgetTree;
pub use widget::{Widget, WidgetKind};
