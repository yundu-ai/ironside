//! Hierarchical and virtualized data display controls: [`SelectionModel`], [`TreeView`],
//! [`VirtualList`], and variable-height/grid virtualization primitives.

pub mod selection;
pub mod tree;
pub mod variable_virtual;
#[cfg(test)]
mod variable_virtual_tests;
pub mod virtual_list;

pub use selection::{SelectionMode, SelectionModel};
pub use tree::{CheckState, FlatTreeRow, TreeNode, TreeState, TreeView};
pub use variable_virtual::{
    ScrollAnchor, VariableHeightIndex, VirtualGridMetrics, VirtualKeyedStatePool,
    VirtualScrollAction, WindowedSemanticsSnapshot,
};
pub use virtual_list::{VirtualList, VirtualListSource, max_scroll_offset, visible_row_range};
