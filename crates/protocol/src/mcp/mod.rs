//! Model Context Protocol (MCP) 服务端协议适配器（锁定规范版本 `2025-03-26`）。

mod resources;
mod server;
mod transport;

pub use server::{MCP_PROTOCOL_VERSION, McpServerAdapter};
#[cfg(unix)]
pub use transport::serve_unix_socket;
pub use transport::{serve_stdio, serve_stream};
