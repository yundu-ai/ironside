//! Plugin extension API, manifest validation, capability-gated extension registry, and host runtime.

pub mod api;
pub mod error;
pub mod manifest;
pub mod runtime;
#[cfg(feature = "wasm-sandbox")]
pub mod wasm;
