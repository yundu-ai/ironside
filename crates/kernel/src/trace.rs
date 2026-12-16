use ironside_core::agent::{
    ActionError, ActionRisk, Actor, ApprovalDecision, ApprovalId, ApprovalStatus, CapabilityEffect,
    ParsedTraceParent, Revision, TraceContext, TraceContextError, TraceField,
};
use ironside_core::semantic::SemanticKey;
use serde_json::Value;

use crate::app::KernelAppMetadata;

/// Redacted shape summary of `ActionRequest.params`; never carries raw parameter values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ParamsMetadata {
    pub kind: &'static str,
    pub key_count: Option<usize>,
    pub byte_len: usize,
}

impl ParamsMetadata {
    pub fn from_value(value: &Value) -> Self {
        let (kind, key_count) = match value {
            Value::Null => ("null", None),
            Value::Bool(_) => ("boolean", None),
            Value::Number(_) => ("number", None),
            Value::String(_) => ("string", None),
            Value::Array(_) => ("array", None),
            Value::Object(map) => ("object", Some(map.len())),
        };
        let byte_len = serde_json::to_vec(value).map_or(0, |buf| buf.len());
        Self {
            kind,
            key_count,
            byte_len,
        }
    }
}

/// Maps an `ActionError` to a fixed low-cardinality error code without exposing raw error text.
pub const fn action_error_code(err: &ActionError) -> &'static str {
    match err {
        ActionError::UnknownAction { .. } => "unknown_action",
        ActionError::InvalidParams { .. } => "invalid_params",
        ActionError::TargetNotFound { .. } => "target_not_found",
        ActionError::RevisionConflict { .. } => "revision_conflict",
        ActionError::LeaseConflict { .. } => "lease_conflict",
        ActionError::PermissionDenied { .. } => "permission_denied",
        ActionError::ApprovalNotFound { .. } => "approval_not_found",
        ActionError::ApprovalNotPending { .. } => "approval_not_pending",
        ActionError::ApprovalStale { .. } => "approval_stale",
        ActionError::ExecutionFailed { .. } => "execution_failed",
        ActionError::InvalidSemanticTree { .. } => "invalid_semantic_tree",
        ActionError::StorageFailed { .. } => "storage_failed",
    }
}

/// Low-cardinality diagnostic emitted when an incoming W3C Trace Context is invalid or degraded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TraceDiagnostic {
    pub field: TraceField,
    pub error: TraceContextError,
}

impl TraceDiagnostic {
    pub const fn from_error(error: TraceContextError) -> Self {
        Self {
            field: error.field(),
            error,
        }
    }
}

/// Opaque span handle returned by `KernelTraceObserver`, with an optional child `TraceContext`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KernelTraceSpanToken {
    /// Normalized W3C `TraceContext` for an observer-created child span; written to
    /// `ActionLogEntry.trace` and pending `ApprovalRecord.request.trace`.
    pub effective_trace: Option<TraceContext>,
    pub span_id: u64,
}

/// Fixed 6-stage pipeline identifiers for `AgentKernel::dispatch`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionStage {
    Validate,
    Capability,
    Concurrency,
    EditLease,
    ApprovalGate,
    Commit,
}

impl ActionStage {
    pub const fn event_name(self) -> &'static str {
        match self {
            Self::Validate => "ironside.stage.validate",
            Self::Capability => "ironside.stage.capability",
            Self::Concurrency => "ironside.stage.concurrency",
            Self::EditLease => "ironside.stage.edit_lease",
            Self::ApprovalGate => "ironside.stage.approval_gate",
            Self::Commit => "ironside.stage.commit",
        }
    }
}

/// Low-cardinality outcome summary for a single dispatch pipeline stage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ActionStageOutcome {
    pub status: &'static str,
    pub capability_effect: Option<CapabilityEffect>,
    pub expected_revision: Option<Revision>,
    pub revision_before: Option<Revision>,
    pub revision_after: Option<Revision>,
    pub lease_conflict: Option<bool>,
    pub approval_id: Option<ApprovalId>,
    pub patch_op_count: Option<usize>,
    pub error_code: Option<&'static str>,
}

impl ActionStageOutcome {
    pub const fn status(status: &'static str) -> Self {
        Self {
            status,
            capability_effect: None,
            expected_revision: None,
            revision_before: None,
            revision_after: None,
            lease_conflict: None,
            approval_id: None,
            patch_op_count: None,
            error_code: None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ActionFinishOutcome {
    Applied,
    PendingApproval,
    Rejected,
}

impl ActionFinishOutcome {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Applied => "applied",
            Self::PendingApproval => "pending_approval",
            Self::Rejected => "rejected",
        }
    }
}

/// Context for `KernelTraceObserver::start_action_span`; omits raw `ActionRequest.params` by design.
#[derive(Debug, Clone)]
pub struct ActionStartContext<'a> {
    pub app: &'a KernelAppMetadata,
    pub action: &'a str,
    pub risk: Option<ActionRisk>,
    pub actor: &'a Actor,
    pub target: Option<&'a SemanticKey>,
    pub expected_revision: Option<Revision>,
    pub revision_before: Revision,
    pub params: ParamsMetadata,
    pub parent_trace: Option<&'a TraceContext>,
    pub parsed_parent: Option<ParsedTraceParent>,
}

/// Context for `KernelTraceObserver::finish_action_span`; omits raw `ActionOutcome.output` and free-form error text by design.
#[derive(Debug, Clone)]
pub struct ActionFinishContext<'a> {
    pub app: &'a KernelAppMetadata,
    pub action: &'a str,
    pub risk: Option<ActionRisk>,
    pub actor: &'a Actor,
    pub target: Option<&'a SemanticKey>,
    pub expected_revision: Option<Revision>,
    pub revision_before: Revision,
    pub revision_after: Revision,
    pub outcome: ActionFinishOutcome,
    pub capability_effect: Option<CapabilityEffect>,
    pub lease_conflict: bool,
    pub lease_escalated: bool,
    pub approval_id: Option<ApprovalId>,
    pub patch_op_count: Option<usize>,
    pub error_code: Option<&'static str>,
}

/// Low-cardinality `ApprovalDecision` kind without free-form `reason` text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ApprovalDecisionKind {
    Approve,
    Reject,
    Cancel,
}

impl ApprovalDecisionKind {
    pub const fn from_decision(decision: &ApprovalDecision) -> Self {
        match decision {
            ApprovalDecision::Approve { .. } => Self::Approve,
            ApprovalDecision::Reject { .. } => Self::Reject,
            ApprovalDecision::Cancel { .. } => Self::Cancel,
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Reject => "reject",
            Self::Cancel => "cancel",
        }
    }
}

#[derive(Debug, Clone)]
pub struct ApprovalDecideStartContext<'a> {
    pub app: &'a KernelAppMetadata,
    pub approval_id: ApprovalId,
    pub action: Option<&'a str>,
    pub decided_by: &'a Actor,
    pub decision: ApprovalDecisionKind,
    pub revision_before: Revision,
    pub origin_trace: Option<&'a TraceContext>,
    pub parsed_origin_trace: Option<ParsedTraceParent>,
}

#[derive(Debug, Clone)]
pub struct ApprovalDecideFinishContext<'a> {
    pub app: &'a KernelAppMetadata,
    pub approval_id: ApprovalId,
    pub action: Option<&'a str>,
    pub decided_by: &'a Actor,
    pub decision: ApprovalDecisionKind,
    pub status: Option<ApprovalStatus>,
    pub revision_before: Revision,
    pub revision_after: Revision,
    pub patch_op_count: Option<usize>,
    pub error_code: Option<&'static str>,
}

/// Sans-I/O observability callbacks for `AgentKernel` dispatch stages, approvals, and W3C Trace Context diagnostics.
pub trait KernelTraceObserver: Send + Sync {
    fn on_invalid_trace(&self, _diagnostic: &TraceDiagnostic) {}

    fn start_action_span(&self, _ctx: &ActionStartContext<'_>) -> Option<KernelTraceSpanToken> {
        None
    }

    fn on_action_stage(
        &self,
        _token: &KernelTraceSpanToken,
        _stage: ActionStage,
        _outcome: &ActionStageOutcome,
    ) {
    }

    fn finish_action_span(&self, _token: KernelTraceSpanToken, _ctx: &ActionFinishContext<'_>) {}

    fn start_approval_decide_span(
        &self,
        _ctx: &ApprovalDecideStartContext<'_>,
    ) -> Option<KernelTraceSpanToken> {
        None
    }

    fn finish_approval_decide_span(
        &self,
        _token: KernelTraceSpanToken,
        _ctx: &ApprovalDecideFinishContext<'_>,
    ) {
    }
}

#[derive(Debug, Default, Clone, Copy)]
pub struct NoopTraceObserver;

impl KernelTraceObserver for NoopTraceObserver {}
