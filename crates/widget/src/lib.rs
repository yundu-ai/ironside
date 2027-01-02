//! Standard UI component library and `SemanticTree` surface projection for Ironside (ADR-0015).
//!
//! For declarative UI construction, **prefer the [`rsx!`] proc-macro** from `ironside-widget-macros`
//! (re-exported here as `ironside_widget::rsx!` and via `ironside::prelude::*`), compiling directly
//! to native `WidgetNode`/`StyledNode`/`Component` trees with zero runtime overhead.
//!
//! **Stability Tier:** Tier 2 (0.x convergence toward 1.0 freeze — see `docs/STABILITY.md`).

pub mod controls;
pub mod ergonomics;
pub mod semantic_surface;
pub mod surface_app;
pub mod test_seam;
pub mod theme;

pub use controls::{
    Accordion, AccordionSection, AdaptiveDestination, AdaptiveNavForm, AdaptiveScaffold,
    AdaptiveSheet, AdaptiveSheetMode, Badge, Breadcrumb, BreadcrumbItem, Button, ButtonVariant,
    Card, CheckState, Checkbox, CircularProgress, ColorPicker, ColumnPin, ComboBox, CommandItem,
    CommandPalette, ContextMenuItem, DEFAULT_COLOR_PALETTE, DataTable, DatePicker, Dialog, Divider,
    Drawer, DrawerSide, DropdownMenu, DualAxisTableWindow, FlatTreeRow, Form, FormField,
    FormFieldState, FormRow, FormSection, FormState, LazyGrid, LazyRoute, MediaKind, MediaPicker,
    MenuItem, NavigationStack, NumberInput, Pagination, PagingAxis, PagingFeed, PinnedColumnDef,
    PinnedVirtualTable, Popover, ProgressBar, ProgressSegment, RadioGroup, RadioOption, RouteEntry,
    RouterView, SearchBar, SegmentedProgressBar, Select, SelectOption, SelectableText,
    SelectionMode, SelectionModel, Sheet, SheetDetent, SimpleDate, Slider, SortDirection, Spinner,
    SplitDirection, SplitPane, StatusBar, StickyHeaderList, StickySection, StretchyHeader,
    SwipeDirection, Switch, TabItem, TableColumn, TableRowData, TableState, Tabs, TextInput,
    TextInputMode, TextSelectionState, ToastHost, ToastItem, ToastQueue, Tone, Toolbar, Tooltip,
    TreeNode, TreeState, TreeView, UnmountPolicy, ValidationRule, VirtualList, VirtualListSource,
    compute_dual_axis_window, current_viewport_environment, format_hex, max_scroll_offset,
    next_page_after_drag, pinned_header, set_viewport_environment, set_viewport_size_and_modality,
    viewport_environment_signal, visible_row_range,
};
#[cfg(feature = "extra-charts")]
pub use controls::{BarChart, ChartSeries, DataPoint, LineChart, Sparkline};
#[cfg(feature = "extra-templates")]
pub use controls::{BentoGrid, BentoItem, CardStack, Carousel, NativeAdSlot, card_stack_transform};
#[cfg(feature = "extra-editor")]
pub use controls::{
    BuiltinSyntaxHighlighter, CodeEditor, HighlightSpan, HighlightTokenKind, SyntaxHighlighter,
    render_highlighted_line,
};
#[cfg(feature = "extra-markdown")]
pub use controls::{
    CodeLanguage, CodeView, MarkdownBlock, MarkdownView, StreamingBlock, StreamingMarkdownState,
    StreamingMarkdownView, highlight_code_line, parse_inline_spans, parse_markdown_blocks,
};
#[cfg(feature = "extra-dock")]
pub use controls::{
    DockDropZone, DockLayoutState, DockNode, DockPanelSpec, DockSplitAxis, DockWorkspace,
    DockWorkspaceApp,
};
pub use ergonomics::{
    Interactive, IntoRsxChildren, StyledNode, col, interactive, on_click, on_event, primary_button,
    row, spacer, spacer_px, stack, text,
};
pub use ironside_core::component::{WidgetNode, WidgetSemantics};
pub use ironside_core::rich_text::{TextSpan, TextSpanStyle, rich_text_plain};
pub use ironside_core::style::Style;
pub use ironside_widget_macros;
pub use ironside_widget_macros::{rsx, ui};

#[doc(hidden)]
pub const fn ironside_core_flex_center() -> ironside_core::style::FlexAlign {
    ironside_core::style::FlexAlign::Center
}

#[doc(hidden)]
pub const fn ironside_core_cursor_pointer() -> ironside_core::style::CursorShape {
    ironside_core::style::CursorShape::Pointer
}

/// Compile-fail verification for `ui!` and `rsx!` macro diagnostics (no external trybuild
/// dependency needed):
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
///
/// ```compile_fail
/// use ironside_widget::rsx;
/// let _ = rsx! { <unknown_tag /> };
/// ```
///
/// ```compile_fail
/// use ironside_widget::rsx;
/// let _ = rsx! { <Text bogus_attr={1}>"hello"</Text> };
/// ```
///
/// ```compile_fail
/// use ironside_widget::rsx;
/// let _ = rsx! { <Col><Text>"unclosed"</Col> };
/// ```
///
/// ```compile_fail
/// use ironside_widget::rsx;
/// let _ = rsx! { <Image /> };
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
    AccessibilityPreferences, ForcedColorPalette, SystemColorScheme, ThemeMode, ThemePalette,
    ThemeState, ThemeTokens, clear_custom_theme_palette, current_accessibility_preferences,
    current_theme_tokens, set_accessibility_preferences, set_custom_theme,
    set_custom_theme_palette, set_system_color_scheme, set_theme_mode, theme_signal,
};
