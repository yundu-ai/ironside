//! Read-only MCP `2026-07-28` Inspector protocol, TUI Inspector, and CLI command handlers.

pub mod cli;
pub mod frame_capture;
pub mod mcp;
pub mod tui;

pub use frame_capture::{
    CapturedFrameSnapshot, clear_captured_frame, encode_base64, latest_captured_frame,
    publish_captured_frame,
};
pub use mcp::{
    InspectorRpcState, URI_DEBUG_DOCTOR, URI_DEBUG_EVENTS, URI_DEBUG_FRAMES, URI_DEBUG_SUMMARY,
    URI_DEBUG_TREE, handle_inspector_jsonrpc,
};
pub use tui::{InspectorApp, InspectorViewData, render_inspector_headless};
