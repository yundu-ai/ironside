//! Standard reusable UI controls decoupled from `AgentKernel` (ADR-0015).

pub mod basic;
pub mod numeric;
pub mod progress;
pub mod select;
pub mod selectable_text;
pub mod switch;
pub mod table;
pub mod tabs;
pub mod text_input;
pub mod tree;
pub mod virtual_list;

pub use basic::{Button, Checkbox, RadioGroup, RadioOption};
pub use numeric::{NumberInput, Slider};
pub use progress::{CircularProgress, ProgressBar, ProgressSegment, SegmentedProgressBar};
pub use select::{Select, SelectOption};
pub use selectable_text::{SelectableText, TextSelectionState};
pub use switch::Switch;
pub use table::{ContextMenuItem, DataTable, SortDirection, TableColumn, TableRowData, TableState};
pub use tabs::{TabItem, Tabs};
pub use text_input::{TextInput, TextInputMode};
pub use tree::{CheckState, FlatTreeRow, TreeNode, TreeState, TreeView};
pub use virtual_list::{VirtualList, VirtualListSource, max_scroll_offset, visible_row_range};
