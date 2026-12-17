//! Standard UI component library and `SemanticTree` surface projection for Ironside (ADR-0015).

pub mod controls;
pub mod semantic_surface;
pub mod surface_app;
pub mod test_seam;
pub mod theme;

pub use controls::{
    Button, CheckState, Checkbox, CircularProgress, ContextMenuItem, DataTable, FlatTreeRow,
    NumberInput, ProgressBar, ProgressSegment, RadioGroup, RadioOption, SegmentedProgressBar,
    Select, SelectOption, SelectableText, Slider, SortDirection, Switch, TabItem, TableColumn,
    TableRowData, TableState, Tabs, TextInput, TextInputMode, TextSelectionState, TreeNode,
    TreeState, TreeView, VirtualList, VirtualListSource, max_scroll_offset, visible_row_range,
};
pub use ironside_core::component::{WidgetNode, WidgetSemantics};
pub use ironside_core::rich_text::{TextSpan, TextSpanStyle, rich_text_plain};
pub use ironside_widget_macros;
pub use ironside_widget_macros::ui;

/// Compile-fail verification for `ui!` macro diagnostics (no external trybuild dependency needed):
///
/// ```compile_fail
/// use ironside_widget::ui;
/// let _ = ui! { unknown_tag {} };
/// ```
///
/// ```compile_fail
/// use ironside_widget::ui;
/// let _ = ui! { text("hello") { bogus_attr: 1 } };
/// ```
#[doc(hidden)]
pub mod __macro_compile_fail_doctests {}
pub use semantic_surface::{
    KernelSurface, KernelSurfaceSync, SemanticRenderMetrics, SemanticViewContext,
    ViewOverrideRegistry,
};
pub use surface_app::{
    ACTION_PRESS, ACTION_SELECT, ACTION_SET_VALUE, ACTION_SYNC_PROJECTION, WidgetActionCommand,
    WidgetSurfaceApp, WidgetSurfaceBridge, WidgetSurfaceQueue,
};
pub use test_seam::UiTestHarness;
pub use theme::{
    SystemColorScheme, ThemeMode, ThemeState, ThemeTokens, current_theme_tokens, set_custom_theme,
    set_system_color_scheme, set_theme_mode, theme_signal,
};
