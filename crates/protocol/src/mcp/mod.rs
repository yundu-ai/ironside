//! Model Context Protocol (MCP) server adapter pinned to specification version `2025-03-26`.

mod resources;
mod server;
mod tools;
mod transport;

pub use server::{MCP_PROTOCOL_VERSION, McpServerAdapter};
#[cfg(unix)]
pub use transport::serve_unix_socket;
pub use transport::{serve_stdio, serve_stream};
