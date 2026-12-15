//! Ironside Sans-I/O 无头确定性 `AgentKernel`。

mod app;
mod approval;
mod config;
#[cfg(feature = "async-handle")]
mod handle;
mod kernel;
mod lease;
mod observe;
mod replay;
mod store;

pub use app::{KernelApp, KernelAppMetadata};
pub use config::KernelConfig;
#[cfg(feature = "async-handle")]
pub use handle::{
    KernelChangeEvent, KernelFuture, KernelHandle, KernelSnapshot, KernelSubscription,
};
pub use kernel::{AgentKernel, ApprovalResolution, ClockAdvanceReport};
pub use observe::{apply_rfc6902_patch, build_summary, compute_rfc6902_patch, query_subtree};
pub use replay::replay_action_log_ndjson;
pub use store::{
    EventStore, InMemoryEventStore, InMemorySnapshotStore, SnapshotStore, export_action_log_ndjson,
    parse_action_log_ndjson,
};
