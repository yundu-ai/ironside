//! Standard reusable UI controls decoupled from `AgentKernel` (ADR-0015).

pub mod progress;
pub mod selectable_text;
pub mod text_input;
pub mod virtual_list;

pub use progress::{CircularProgress, ProgressBar, ProgressSegment, SegmentedProgressBar};
pub use selectable_text::{SelectableText, TextSelectionState};
pub use text_input::{TextInput, TextInputMode};
pub use virtual_list::{VirtualList, VirtualListSource, max_scroll_offset, visible_row_range};
