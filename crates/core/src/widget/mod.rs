//! Instantiated widget tree snapshots and incremental change sets managed by `Runtime`.

mod changes;
mod model;
mod tree;

pub use changes::WidgetChanges;
pub use model::{Widget, WidgetKind};
pub use tree::WidgetTree;
