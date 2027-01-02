//! Sans-I/O headless deterministic `AgentKernel` for Ironside.
//!
//! **Stability Tier:** Tier 1 (1.0 stabilization priority — strict SemVer & >=1-minor deprecation window; see `docs/STABILITY.md`).

mod app;
mod approval;
mod config;
#[cfg(feature = "async-handle")]
mod handle;
mod lease;
mod observe;
pub mod os_capabilities;
mod pipeline;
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
pub use observe::{apply_rfc6902_patch, build_summary, compute_rfc6902_patch, query_subtree};
pub use os_capabilities::{
    OsCapabilitiesApp, OsCapabilityAuditEntry, OsCapabilityAuditVerdict, OsCapabilityGateway,
    default_os_capability_descriptors, os_capability_agent_governed_policy,
    os_capability_default_deny_policy, require_approval_for_high_sensitivity_os,
};
pub use pipeline::{AgentKernel, ApprovalResolution, ClockAdvanceReport};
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
