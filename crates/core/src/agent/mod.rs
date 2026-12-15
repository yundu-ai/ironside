//! Agent Kernel 核心交互协议：`Actor`、`Action`、`Revision`、`EditLease`、`Capability`、`Approval` 与 `PluginManifest`。

mod governance;
mod log;
mod plugin_manifest;

use std::fmt;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::semantic::SemanticKey;

pub use governance::{
    ActorSelector, ApprovalDecision, ApprovalId, ApprovalRecord, ApprovalStatus, CapabilityEffect,
    CapabilityPolicy, CapabilityRule, EditLease, HeadlessApprovalPolicy, LeaseConflictPolicy,
    LogicalTick,
};
pub use log::{
    ActionLogEntry, ActionLogOutcome, CatchUpResponse, PaginationCursor, RevisionPatch,
    SemanticSubtree, SemanticSummary, SubtreeQuery, SummaryNode,
};
pub use plugin_manifest::{
    PluginContribution, PluginDependency, PluginInfo, PluginManifest, PluginRuntimeType,
};

/// `AgentKernel` 每次成功提交 `Action` 后单调递增的状态版本号。
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Revision(pub u64);

impl Revision {
    pub const fn initial() -> Self {
        Self(0)
    }

    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    pub const fn value(self) -> u64 {
        self.0
    }

    pub const fn next(self) -> Self {
        Self(self.0.saturating_add(1))
    }
}

impl fmt::Display for Revision {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "rev:{}", self.0)
    }
}

/// 操作主体类别。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ActorKind {
    Human,
    Agent,
    System,
    Plugin,
}

/// 向 `AgentKernel` 发起观测或操作的主体身份。
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct Actor {
    pub kind: ActorKind,
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_id: Option<String>,
}

impl Actor {
    fn new(kind: ActorKind, id: impl Into<String>) -> Self {
        Self {
            kind,
            id: id.into(),
            session_id: None,
        }
    }

    pub fn human(id: impl Into<String>) -> Self {
        Self::new(ActorKind::Human, id)
    }

    pub fn agent(id: impl Into<String>) -> Self {
        Self::new(ActorKind::Agent, id)
    }

    pub fn system(id: impl Into<String>) -> Self {
        Self::new(ActorKind::System, id)
    }

    pub fn plugin(id: impl Into<String>) -> Self {
        Self::new(ActorKind::Plugin, id)
    }

    pub fn with_session(mut self, session_id: impl Into<String>) -> Self {
        self.session_id = Some(session_id.into());
        self
    }
}

/// `Action` 风险等级，供 `Capability` 策略与 `Approval` 裁决消费。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ActionRisk {
    Read,
    Write,
    Destructive,
    External,
}

/// `KernelApp` 对外声明的单个类型化 `Action` 描述。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ActionDescriptor {
    pub name: String,
    pub title: String,
    pub description: String,
    pub risk: ActionRisk,
    pub input_schema: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub output_schema: Option<Value>,
}

impl ActionDescriptor {
    pub fn new(
        name: impl Into<String>,
        title: impl Into<String>,
        description: impl Into<String>,
        risk: ActionRisk,
        input_schema: Value,
    ) -> Self {
        Self {
            name: name.into(),
            title: title.into(),
            description: description.into(),
            risk,
            input_schema,
            output_schema: None,
        }
    }

    pub fn with_output_schema(mut self, schema: Value) -> Self {
        self.output_schema = Some(schema);
        self
    }
}

/// W3C Trace Context 透传字段（用于跨边界审计追踪）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct TraceContext {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub traceparent: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tracestate: Option<String>,
}

/// 驱动 `AgentKernel` 状态变更的类型化 `Action` 请求。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ActionRequest {
    pub actor: Actor,
    pub action: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<SemanticKey>,
    #[serde(default)]
    pub params: Value,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expected_revision: Option<Revision>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub trace: Option<TraceContext>,
}

impl ActionRequest {
    pub fn new(actor: Actor, action: impl Into<String>, params: Value) -> Self {
        Self {
            actor,
            action: action.into(),
            target: None,
            params,
            expected_revision: None,
            trace: None,
        }
    }

    pub fn with_target(mut self, target: SemanticKey) -> Self {
        self.target = Some(target);
        self
    }

    pub fn with_expected_revision(mut self, revision: Revision) -> Self {
        self.expected_revision = Some(revision);
        self
    }

    pub fn with_trace(mut self, trace: TraceContext) -> Self {
        self.trace = Some(trace);
        self
    }
}

/// `Action` 成功提交后的执行回执。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ActionOutcome {
    pub revision: Revision,
    pub output: Value,
}

/// `Action` 调度结果：立即提交生效，或因策略拦截挂起为审批单。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "state", rename_all = "snake_case", deny_unknown_fields)]
pub enum DispatchOutcome {
    Applied(ActionOutcome),
    PendingApproval(Box<ApprovalRecord>),
}

/// `Action` 执行过程中的结构化错误类型。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "code", rename_all = "snake_case", deny_unknown_fields)]
pub enum ActionError {
    UnknownAction {
        action: String,
    },
    InvalidParams {
        reason: String,
    },
    TargetNotFound {
        target: SemanticKey,
    },
    RevisionConflict {
        expected: Revision,
        current: Revision,
    },
    LeaseConflict {
        target: SemanticKey,
        held_by: Actor,
        expires_at: LogicalTick,
    },
    PermissionDenied {
        actor: Actor,
        action: String,
        reason: String,
    },
    ApprovalNotFound {
        id: ApprovalId,
    },
    ApprovalNotPending {
        id: ApprovalId,
        status: ApprovalStatus,
    },
    ApprovalStale {
        id: ApprovalId,
        requested_at: Revision,
        current: Revision,
    },
    ExecutionFailed {
        reason: String,
    },
    InvalidSemanticTree {
        reason: String,
    },
}

impl fmt::Display for ActionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownAction { action } => write!(f, "unknown action `{action}`"),
            Self::InvalidParams { reason } => write!(f, "invalid action params: {reason}"),
            Self::TargetNotFound { target } => {
                write!(f, "target semantic key `{target}` not found")
            }
            Self::RevisionConflict { expected, current } => write!(
                f,
                "revision conflict: expected `{expected}`, current `{current}`"
            ),
            Self::LeaseConflict {
                target,
                held_by,
                expires_at,
            } => write!(
                f,
                "edit lease conflict on `{target}` held by `{}` until `{expires_at}`",
                held_by.id
            ),
            Self::PermissionDenied {
                actor,
                action,
                reason,
            } => write!(
                f,
                "permission denied for `{}` on action `{action}`: {reason}",
                actor.id
            ),
            Self::ApprovalNotFound { id } => write!(f, "approval `{id}` not found"),
            Self::ApprovalNotPending { id, status } => {
                write!(
                    f,
                    "approval `{id}` is no longer pending (status: {status:?})"
                )
            }
            Self::ApprovalStale {
                id,
                requested_at,
                current,
            } => write!(
                f,
                "approval `{id}` is stale: requested at `{requested_at}`, current `{current}`"
            ),
            Self::ExecutionFailed { reason } => write!(f, "action execution failed: {reason}"),
            Self::InvalidSemanticTree { reason } => {
                write!(f, "kernel app produced invalid semantic tree: {reason}")
            }
        }
    }
}

impl std::error::Error for ActionError {}
