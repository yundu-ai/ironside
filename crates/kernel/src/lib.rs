//! Sans-I/O headless deterministic `AgentKernel` for Ironside.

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
mod trace;
#[cfg(test)]
mod trace_tests;

pub use app::{KernelApp, KernelAppMetadata, SnapshotableKernelApp};
pub use config::KernelConfig;
#[cfg(feature = "async-handle")]
pub use handle::{
    KernelChangeEvent, KernelFuture, KernelHandle, KernelSnapshot, KernelSubscription,
};
pub use kernel::{AgentKernel, ApprovalResolution, ClockAdvanceReport};
pub use observe::{apply_rfc6902_patch, build_summary, compute_rfc6902_patch, query_subtree};
pub use replay::replay_action_log_ndjson;
#[cfg(feature = "sqlite-store")]
pub use store::{CURRENT_SCHEMA_VERSION, SqliteKernelStore, SqliteStoreConfig, SqliteSynchronous};
pub use store::{
    CompactionPolicy, CompactionReport, EventStore, InMemoryEventStore, InMemoryKernelStore,
    InMemorySnapshotStore, KernelMountError, KernelStore, PairedStore, PatchRange, SnapshotRecord,
    SnapshotStore, StoreError, StoreMetadata, export_action_log_ndjson,
    import_action_log_ndjson_into_store, parse_action_log_ndjson,
};
pub use trace::{
    ActionFinishContext, ActionFinishOutcome, ActionStage, ActionStageOutcome, ActionStartContext,
    ApprovalDecideFinishContext, ApprovalDecideStartContext, ApprovalDecisionKind,
    KernelTraceObserver, KernelTraceSpanToken, NoopTraceObserver, ParamsMetadata, TraceDiagnostic,
    action_error_code,
};
