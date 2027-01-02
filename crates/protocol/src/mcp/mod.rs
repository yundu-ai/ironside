//! Model Context Protocol (MCP) server adapter pinned to specification version `2026-07-28`
//! (stateless `_meta` negotiation, `server/discover`, `resultType`, with legacy `2025-*` fallback).

mod resources;
mod server;
mod tools;
mod transport;

#[cfg(feature = "http")]
pub(crate) use resources::{URI_SEMANTIC_SUMMARY, notifications_for_change};
pub use server::{
    ERR_UNSUPPORTED_PROTOCOL_VERSION, MCP_LEGACY_PROTOCOL_VERSION, MCP_PROTOCOL_VERSION,
    MCP_SUPPORTED_VERSIONS, META_PROTOCOL_VERSION, META_SERVER_INFO, McpServerAdapter,
    validate_mcp_protocol_version,
};
pub use tools::McpActionCache;
#[cfg(windows)]
pub use transport::serve_named_pipe;
#[cfg(not(target_arch = "wasm32"))]
pub use transport::serve_stream_with_push;
#[cfg(unix)]
pub use transport::serve_unix_socket;
pub use transport::{serve_stdio, serve_stream};
