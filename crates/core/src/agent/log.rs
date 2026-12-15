use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::semantic::{SemanticKey, SemanticNode, SemanticRole};

use super::{ActionError, Actor, ApprovalId, ApprovalStatus, LogicalTick, Revision, TraceContext};

/// 跨边界 `Revision` 演进产出的标准 RFC 6902（JSON Patch）增量补丁。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct RevisionPatch {
    pub from: Revision,
    pub to: Revision,
    /// 标准 RFC 6902 操作数组（`[{"op": "...", "path": "...", ...}]`）。
    pub operations: Vec<Value>,
}

/// 摘要视图中对折叠长集合生成的分页句柄。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct PaginationCursor {
    pub parent_key: SemanticKey,
    pub offset: usize,
    pub limit: usize,
    pub total: usize,
}

/// 摘要视图中的精简语义节点条目。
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

/// 低开销 `SemanticTree` 摘要视图。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct SemanticSummary {
    pub revision: Revision,
    pub total_nodes: usize,
    pub pending_approvals: usize,
    pub root: SummaryNode,
}

/// 按 `SemanticKey` 或角色过滤的局部子树与分页查询条件。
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

/// 局部子树分页查询结果。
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

/// 客户端断线重连后按 `last_revision` 追赶变更的响应。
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

/// 单条 `ActionLog` 审计记录的结果分类。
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

/// `AgentKernel` 确定性审计与回放日志条目（可序列化为标准 NDJSON 单行记录）。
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
