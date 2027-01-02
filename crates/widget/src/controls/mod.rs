//! Standard reusable UI controls decoupled from `AgentKernel` (ADR-0015).

pub mod app_chrome;
#[cfg(feature = "extra-charts")]
pub mod charts;
pub(crate) mod chevron;
#[cfg(feature = "extra-editor")]
pub mod code_editor;
pub mod data;
pub mod feedback;
pub mod forms;
pub mod layout;
pub mod native_slots;
pub mod navigation;
pub mod overlay;
pub mod pickers;
#[cfg(feature = "extra-markdown")]
pub mod rich_content;
pub mod table;
pub mod text_input;

pub use app_chrome::{
    Breadcrumb, BreadcrumbItem, CommandItem, CommandPalette, Drawer, DrawerSide, Pagination,
    StatusBar, Toolbar,
};
#[cfg(feature = "extra-charts")]
pub use charts::{BarChart, ChartSeries, DataPoint, LineChart, Sparkline};
#[cfg(feature = "extra-editor")]
pub use code_editor::{
    BuiltinSyntaxHighlighter, CodeEditor, HighlightSpan, HighlightTokenKind, SyntaxHighlighter,
    render_highlighted_line,
};
pub use data::{
    CheckState, FlatTreeRow, ScrollAnchor, SelectionMode, SelectionModel, TreeNode, TreeState,
    TreeView, VariableHeightIndex, VirtualGridMetrics, VirtualKeyedStatePool, VirtualList,
    VirtualListSource, VirtualScrollAction, WindowedSemanticsSnapshot, max_scroll_offset,
    visible_row_range,
};
pub use feedback::{
    Badge, Card, CircularProgress, Divider, ProgressBar, ProgressSegment, SegmentedProgressBar,
    Spinner, ToastHost, ToastItem, ToastQueue, Tone,
};
pub use forms::{
    Button, ButtonVariant, Checkbox, ComboBox, FormField, FormFieldState, FormState, NumberInput,
    RadioGroup, RadioOption, Select, SelectOption, Slider, Switch, ValidationRule,
};
pub use layout::{
    Accordion, AccordionSection, Form, FormRow, FormSection, LazyGrid, PagingAxis, PagingFeed,
    SelectableText, Sheet, SheetDetent, SplitDirection, SplitPane, StickyHeaderList, StickySection,
    StretchyHeader, SwipeDirection, TextSelectionState, next_page_after_drag, pinned_header,
};
#[cfg(feature = "extra-templates")]
pub use layout::{BentoGrid, BentoItem, CardStack, Carousel, card_stack_transform};
#[cfg(feature = "extra-dock")]
pub use layout::{
    DockDropZone, DockLayoutState, DockNode, DockPanelSpec, DockSplitAxis, DockWorkspace,
    DockWorkspaceApp,
};
#[cfg(feature = "extra-templates")]
pub use native_slots::NativeAdSlot;
pub use native_slots::{MediaKind, MediaPicker, SearchBar};
pub use navigation::{
    AdaptiveDestination, AdaptiveNavForm, AdaptiveScaffold, AdaptiveSheet, AdaptiveSheetMode,
    LazyRoute, NavigationStack, RouteEntry, RouterView, TabItem, Tabs, UnmountPolicy,
    current_viewport_environment, set_viewport_environment, set_viewport_size_and_modality,
    viewport_environment_signal,
};
pub use overlay::{Dialog, DropdownMenu, MenuItem, Popover, Tooltip};
pub use pickers::{ColorPicker, DEFAULT_COLOR_PALETTE, DatePicker, SimpleDate, format_hex};
#[cfg(feature = "extra-markdown")]
pub use rich_content::{
    CodeLanguage, CodeView, MarkdownBlock, MarkdownView, StreamingBlock, StreamingMarkdownState,
    StreamingMarkdownView, highlight_code_line, parse_inline_spans, parse_markdown_blocks,
};
pub use table::{
    ColumnPin, ContextMenuItem, DataTable, DualAxisTableWindow, PinnedColumnDef,
    PinnedVirtualTable, SortDirection, TableColumn, TableRowData, TableState,
    compute_dual_axis_window,
};
pub use text_input::{TextInput, TextInputMode};
