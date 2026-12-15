//! Ironside 外部规范协议适配层（`ironside-protocol`）。
//!
//! 严格遵循 ADR-0014，作为全部外部 Protocol Adapter 与契约校验的唯一归属层，
//! 通过 Cargo feature 隔离 `schema`、`mcp` 与 `cli` 重依赖。

#[cfg(feature = "cli")]
pub mod cli;
#[cfg(feature = "mcp")]
pub mod jsonrpc;
#[cfg(feature = "mcp")]
pub mod mcp;
#[cfg(feature = "schema")]
pub mod schema;

pub use ironside_core::agent;
pub use ironside_core::semantic;
pub use ironside_kernel::AgentKernel;
#[cfg(any(feature = "mcp", feature = "cli"))]
pub use ironside_kernel::KernelHandle;
