//! Publishable debugging sinks, Perfetto/Chrome trace exporters, automated UI/frame doctor,
//! MCP `2026-07-28` + JSON-RPC 2.0 read-only inspector protocol, time-travel replay,
//! local discovery registry, and TUI inspector for Ironside (ADR-0019).
//!
//! **Stability Tier:** Tier 3 (evolving backend/platform layer — experimental items marked in rustdoc; see `docs/STABILITY.md`).

pub mod attach;
pub mod doctor;
pub mod harness;
pub mod inspector;
pub mod preview;
pub mod trace;
pub mod web_server;

// Backward-compatible module re-exports preserving prior flat paths.
pub use attach::{discovery, session};
pub use inspector::{cli as cli_commands, mcp as mcp_inspector, tui as inspector_tui};
pub use trace::{sink, time_travel};

pub use attach::{
    DebugModeConfig, DebugModeGuard, DiscoveryEntry, DiscoveryRegistry, LocalAttachSession,
    active_inspector_count, clear_ui_snapshot, flush_frame, has_active_inspector,
    highlighted_widget, is_process_alive, latest_ui_snapshot, publish_ui_snapshot,
    query_live_endpoint, query_live_endpoint_with_params, send_raw_jsonrpc_to_endpoint,
    set_highlighted_widget,
};
pub use doctor::{
    CausalStep, DoctorFinding, DoctorSeverity, FrameAnalyzer, FrameCausalChain, FrameReport,
    MIN_TOUCH_TARGET_LP, TreeDoctor, UiDebugSnapshot, UiNodeSnapshot,
    WCAG_AA_LARGE_AND_UI_CONTRAST, WCAG_AA_TEXT_CONTRAST, WcagAuditor, WcagReport, WcagRule,
    WcagViolation, capture_ui_snapshot, composite_over, contrast_ratio, explain_frame,
    relative_luminance,
};
pub use harness::{
    DEFAULT_VIEWPORT_HEIGHT, DEFAULT_VIEWPORT_WIDTH, HarnessConfig, HarnessDigest, HarnessError,
    IdleReport, Locator, MemoryFrame, NodeHandle, ReplayReport, TerminalFrame, TestHarness,
    TraceAction, TraceKey, TraceModifiers, TracePointerButton, TraceScrollDelta,
    UI_TRACE_FORMAT_VERSION, UiInteractionTrace, project_semantic_tree_to_a11y,
};
pub use inspector::{
    CapturedFrameSnapshot, InspectorApp, InspectorRpcState, InspectorViewData, URI_DEBUG_DOCTOR,
    URI_DEBUG_EVENTS, URI_DEBUG_FRAMES, URI_DEBUG_SUMMARY, URI_DEBUG_TREE, clear_captured_frame,
    encode_base64, handle_inspector_jsonrpc, latest_captured_frame, publish_captured_frame,
    render_inspector_headless,
};
pub use ironside_debug;
pub use preview::{
    AssetPayload, NativeControlSyncGuard, PREVIEW_PROTOCOL_VERSION, PreviewAssetKey,
    PreviewAssetLru, PreviewAssetRegistry, PreviewClient, PreviewClientConfig,
    PreviewClientDebugEvent, PreviewClientEvent, PreviewClientMsg, PreviewEncoding,
    PreviewErrorCode, PreviewHostMsg, PreviewInputEvent, PreviewNativeControlItem,
    PreviewPointerKind, PreviewServer, PreviewServerConfig, PreviewUri, ViewportMetrics,
};
pub use trace::{
    LayerSummary, TerminalPrettySink, TimeTravelReplayer, TimeTravelSnapshot, TraceRecord,
    TraceRecorder, debug_value_to_json, export_chrome_trace_json, format_debug_event, layer_tid,
    read_trace_ndjson, read_trace_ndjson_file, summarize_trace, write_trace_ndjson,
};
pub use web_server::{
    ActionLogItemDto, CachePanelMetricDto, ConsoleLogDto, ConsolePanelDto, DEVTOOLS_PANELS,
    DevToolsSnapshot, DevToolsWebConfig, DevToolsWebServer, ElementsPanelDto, NetworkPanelEntryDto,
    PerformancePanelDto, ReactivityEdgeDto, ReactivityNodeDto, ReactivityPanelDto,
    StoragePanelEntryDto, collect_live_devtools_snapshot,
};
