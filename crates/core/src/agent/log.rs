use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::semantic::{SemanticKey, SemanticNode, SemanticRole};

use super::{ActionError, Actor, ApprovalId, ApprovalStatus, LogicalTick, Revision, TraceContext};

/// Incremental RFC 6902 JSON Patch transitioning between two revisions.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RevisionPatch {
    pub from: Revision,
    pub to: Revision,
    /// RFC 6902 JSON Patch operation objects.
    pub operations: Vec<Value>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PaginationCursor {
    pub parent_key: SemanticKey,
    pub offset: usize,
    pub limit: usize,
    pub total: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SummaryNode {
    pub key: SemanticKey,
    pub role: SemanticRole,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
    #[serde(default)]
    pub focused: bool,
    #[serde(default)]
    pub total_children: usize,
    #[serde(default)]
    pub collapsed: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pagination: Option<PaginationCursor>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub actions: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub children: Vec<SummaryNode>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SemanticSummary {
    pub revision: Revision,
    pub total_nodes: usize,
    pub pending_approvals: usize,
    pub root: SummaryNode,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SubtreeQuery {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub root_key: Option<SemanticKey>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roles: Option<Vec<SemanticRole>>,
    #[serde(default)]
    pub offset: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limit: Option<usize>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SemanticSubtree {
    pub revision: Revision,
    pub root_key: SemanticKey,
    pub total_matched: usize,
    pub offset: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub next_offset: Option<usize>,
    pub nodes: Vec<SemanticNode>,
}

/// Reconnect catch-up response relative to a client's last observed revision.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum CatchUpResponse {
    UpToDate {
        revision: Revision,
    },
    Patches {
        from: Revision,
        to: Revision,
        patches: Vec<RevisionPatch>,
    },
    ResyncRequired {
        current_revision: Revision,
        summary: SemanticSummary,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum ActionLogOutcome {
    Applied {
        output: Value,
    },
    PendingApproval {
        approval_id: ApprovalId,
    },
    ApprovalDecided {
        approval_id: ApprovalId,
        status: ApprovalStatus,
        decided_by: Actor,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        output: Option<Value>,
    },
    Rejected {
        error: ActionError,
    },
}

/// Deterministic audit and replay log entry serializable as a single NDJSON line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ActionLogEntry {
    pub seq: u64,
    pub revision_before: Revision,
    pub revision_after: Revision,
    pub tick: LogicalTick,
    pub actor: Actor,
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<SemanticKey>,
    #[serde(default)]
    pub params: Value,
    pub outcome: ActionLogOutcome,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace: Option<TraceContext>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub patch: Option<RevisionPatch>,
}

impl ActionLogEntry {
    pub fn traceparent(&self) -> Option<&str> {
        self.trace.as_ref().and_then(|t| t.traceparent.as_deref())
    }
}
