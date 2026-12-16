use ironside_core::agent::{ActionDescriptor, ActionError, ActionRequest};
use ironside_core::semantic::{SemanticKey, SemanticTree, SemanticTreeError};
use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KernelAppMetadata {
    pub id: String,
    pub name: String,
    pub version: String,
}

impl KernelAppMetadata {
    pub fn new(id: impl Into<String>, name: impl Into<String>, version: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            name: name.into(),
            version: version.into(),
        }
    }
}

/// UI-free, semantic-first application contract driven by `AgentKernel`.
/// Implementations must keep `execute` and `project_semantic_tree` deterministic for NDJSON replay and RFC 6902 patching.
pub trait KernelApp {
    fn metadata(&self) -> KernelAppMetadata;

    fn actions(&self) -> Vec<ActionDescriptor>;

    /// Lightweight parameter check executed before capability and concurrency checks; defaults to a no-op, deferring to `execute` or protocol-layer schema validation.
    fn validate_params(&self, _request: &ActionRequest) -> Result<(), ActionError> {
        Ok(())
    }

    /// Derives the semantic nodes affected by `request` so omitting `target` cannot bypass active `EditLease` checks.
    fn affected_targets(&self, request: &ActionRequest) -> Vec<SemanticKey> {
        request.target.iter().cloned().collect()
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError>;

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError>;
}

/// Optional state-snapshot extension for `KernelApp` enabling atomic app-state checkpoints,
/// $O(\Delta)$ incremental restart recovery, and safe physical log compaction.
pub trait SnapshotableKernelApp: KernelApp {
    /// Captures a deterministic JSON snapshot of the application's internal state.
    fn capture_state_snapshot(&self) -> Result<Value, String>;

    /// Restores the application's internal state from a previously captured JSON snapshot.
    fn restore_state_snapshot(&mut self, state: &Value) -> Result<(), String>;
}
