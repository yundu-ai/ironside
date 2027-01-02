//! Dockable split/tab workspace system (`DockLayoutState`, `DockWorkspace`, `DockWorkspaceApp`).

pub mod kernel_app;
mod ops;
mod split;
pub mod tree;
pub mod view;

pub use kernel_app::DockWorkspaceApp;
pub use tree::{DockDropZone, DockLayoutState, DockNode, DockPanelSpec, DockSplitAxis};
pub use view::DockWorkspace;
