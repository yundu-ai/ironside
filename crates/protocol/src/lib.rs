//! External protocol adapters and contract validation (`ironside-protocol`).
//!
//! Isolates `schema`, `mcp`, and `cli` dependencies behind Cargo features per ADR-0014.
//!
//! **Stability Tier:** Tier 1 (1.0 stabilization priority — strict SemVer & >=1-minor deprecation window; see `docs/STABILITY.md`).

#[cfg(feature = "cli")]
pub mod cli;
#[cfg(feature = "http")]
pub mod http;
#[cfg(feature = "mcp")]
pub mod jsonrpc;
#[cfg(feature = "mcp")]
pub mod mcp;
#[cfg(feature = "otel")]
pub mod otel;
#[cfg(feature = "schema")]
pub mod schema;
pub mod telemetry;

pub use ironside_core::agent;
pub use ironside_core::semantic;
pub use ironside_kernel::AgentKernel;
#[cfg(any(feature = "mcp", feature = "cli", feature = "http"))]
pub use ironside_kernel::KernelHandle;
