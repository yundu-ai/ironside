use std::fmt;

use serde::{Deserialize, Serialize};

use crate::semantic::SemanticKey;

use super::{ActionRequest, ActionRisk, Actor, ActorKind, Revision};

/// Sans-I/O 逻辑时钟刻度（零系统时钟依赖，确保离线确定性测试与回放）。
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, Serialize, Deserialize,
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct LogicalTick(pub u64);

impl LogicalTick {
    pub const fn new(tick: u64) -> Self {
        Self(tick)
    }

    pub const fn value(self) -> u64 {
        self.0
    }

    pub const fn saturating_add(self, delta: u64) -> Self {
        Self(self.0.saturating_add(delta))
    }
}

impl fmt::Display for LogicalTick {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "tick:{}", self.0)
    }
}

/// 附着渲染面为聚焦编辑节点持有的软性编辑租约。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct EditLease {
    pub target: SemanticKey,
    pub holder: Actor,
    pub acquired_at: LogicalTick,
    pub expires_at: LogicalTick,
}

impl EditLease {
    /// 判断租约在给定逻辑时刻是否仍处于有效期内。
    pub const fn is_active_at(&self, now: LogicalTick) -> bool {
        now.0 < self.expires_at.0
    }

    /// 判断给定操作目标是否与该租约存在同节点、祖先或后代路径重叠。
    pub fn conflicts_with(&self, actor: &Actor, target: &SemanticKey) -> bool {
        if &self.holder == actor {
            return false;
        }
        self.target.matches_prefix(target) || target.matches_prefix(&self.target)
    }
}

/// `EditLease` 冲突处理策略。
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum LeaseConflictPolicy {
    #[default]
    Reject,
    EscalateToApproval,
}

/// `Capability` 策略评估结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum CapabilityEffect {
    Allow,
    RequireApproval,
    Deny,
}

/// `CapabilityRule` 匹配操作主体的选择器。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "match", rename_all = "snake_case", deny_unknown_fields)]
pub enum ActorSelector {
    Any,
    Kind { kind: ActorKind },
    Exact { kind: ActorKind, id: String },
}

impl ActorSelector {
    pub fn matches(&self, actor: &Actor) -> bool {
        match self {
            Self::Any => true,
            Self::Kind { kind } => actor.kind == *kind,
            Self::Exact { kind, id } => actor.kind == *kind && actor.id == *id,
        }
    }
}

/// 单条 `Capability` 授权规则（支持精确动作名或 `<prefix>.*` 通配、最大风险等级与目标路径前缀）。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CapabilityRule {
    pub actor: ActorSelector,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub action_pattern: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_risk: Option<ActionRisk>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_risk: Option<ActionRisk>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target_prefix: Option<SemanticKey>,
    pub effect: CapabilityEffect,
}

impl CapabilityRule {
    fn with_effect(actor: ActorSelector, effect: CapabilityEffect) -> Self {
        Self {
            actor,
            action_pattern: None,
            max_risk: None,
            min_risk: None,
            target_prefix: None,
            effect,
        }
    }

    pub fn allow(actor: ActorSelector) -> Self {
        Self::with_effect(actor, CapabilityEffect::Allow)
    }

    pub fn require_approval(actor: ActorSelector) -> Self {
        Self::with_effect(actor, CapabilityEffect::RequireApproval)
    }

    pub fn deny(actor: ActorSelector) -> Self {
        Self::with_effect(actor, CapabilityEffect::Deny)
    }

    pub fn with_action_pattern(mut self, pattern: impl Into<String>) -> Self {
        self.action_pattern = Some(pattern.into());
        self
    }

    pub fn with_max_risk(mut self, risk: ActionRisk) -> Self {
        self.max_risk = Some(risk);
        self
    }

    pub fn with_min_risk(mut self, risk: ActionRisk) -> Self {
        self.min_risk = Some(risk);
        self
    }

    pub fn with_target_prefix(mut self, prefix: SemanticKey) -> Self {
        self.target_prefix = Some(prefix);
        self
    }

    pub fn matches(
        &self,
        actor: &Actor,
        action: &str,
        risk: ActionRisk,
        target: Option<&SemanticKey>,
    ) -> bool {
        if !self.actor.matches(actor) {
            return false;
        }
        if let Some(pattern) = &self.action_pattern
            && !match_action_pattern(pattern, action)
        {
            return false;
        }
        if let Some(max_risk) = self.max_risk
            && risk > max_risk
        {
            return false;
        }
        if let Some(min_risk) = self.min_risk
            && risk < min_risk
        {
            return false;
        }
        if let Some(prefix) = &self.target_prefix {
            match target {
                Some(t) if t.matches_prefix(prefix) => {}
                _ => return false,
            }
        }
        true
    }
}

fn match_action_pattern(pattern: &str, action: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    if let Some(prefix) = pattern.strip_suffix(".*") {
        return action.starts_with(prefix) && action.as_bytes().get(prefix.len()) == Some(&b'.');
    }
    pattern == action
}

/// Default-Deny 统一 `Capability` 策略集合（同时覆盖 AI Agent 与 Plugin）。
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CapabilityPolicy {
    pub rules: Vec<CapabilityRule>,
}

impl CapabilityPolicy {
    /// 创建完全默认拒绝的空策略。
    pub fn default_deny() -> Self {
        Self { rules: Vec::new() }
    }

    /// 创建默认允许人类用户与系统主体、对 Agent 与 Plugin 默认拒绝的基线策略。
    pub fn human_and_system_default() -> Self {
        Self {
            rules: vec![
                CapabilityRule::allow(ActorSelector::Kind {
                    kind: ActorKind::Human,
                }),
                CapabilityRule::allow(ActorSelector::Kind {
                    kind: ActorKind::System,
                }),
            ],
        }
    }

    pub fn with_rule(mut self, rule: CapabilityRule) -> Self {
        self.rules.push(rule);
        self
    }

    pub fn add_rule(&mut self, rule: CapabilityRule) {
        self.rules.push(rule);
    }

    /// 评估指定主体执行某动作的最终授权结果：
    /// 未命中任何规则时默认拒绝；命中多条规则时按安全从严优先（`Deny > RequireApproval > Allow`）。
    pub fn evaluate(
        &self,
        actor: &Actor,
        action: &str,
        risk: ActionRisk,
        target: Option<&SemanticKey>,
    ) -> CapabilityEffect {
        let mut matched: Option<CapabilityEffect> = None;
        for rule in &self.rules {
            if !rule.matches(actor, action, risk, target) {
                continue;
            }
            matched = Some(match (matched, rule.effect) {
                (Some(CapabilityEffect::Deny), _) | (_, CapabilityEffect::Deny) => {
                    CapabilityEffect::Deny
                }
                (Some(CapabilityEffect::RequireApproval), _)
                | (_, CapabilityEffect::RequireApproval) => CapabilityEffect::RequireApproval,
                _ => CapabilityEffect::Allow,
            });
        }
        matched.unwrap_or(CapabilityEffect::Deny)
    }

    /// 判断指定主体是否有可能针对该动作（含显式 `target_prefix` 限定规则）获得非 `Deny` 授权，
    /// 供 MCP `tools/list` 与 CLI `actions` 目录发现使用，防止前缀限定规则被误隐藏。
    pub fn may_invoke_action(&self, actor: &Actor, action: &str, risk: ActionRisk) -> bool {
        if self.evaluate(actor, action, risk, None) != CapabilityEffect::Deny {
            return true;
        }
        self.rules.iter().any(|rule| {
            let Some(prefix) = &rule.target_prefix else {
                return false;
            };
            rule.effect != CapabilityEffect::Deny
                && rule.matches(actor, action, risk, Some(prefix))
                && self.evaluate(actor, action, risk, Some(prefix)) != CapabilityEffect::Deny
        })
    }
}

/// 挂起审批单唯一编号。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ApprovalId(pub u64);

impl ApprovalId {
    pub const fn new(id: u64) -> Self {
        Self(id)
    }

    pub const fn value(self) -> u64 {
        self.0
    }
}

impl fmt::Display for ApprovalId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "approval:{}", self.0)
    }
}

/// 审批单流转状态。
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum ApprovalStatus {
    Pending,
    Approved,
    Rejected,
    Expired,
    Cancelled,
}

/// 挂起审批单及其完整上下文与裁决信息。
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct ApprovalRecord {
    pub id: ApprovalId,
    pub request: ActionRequest,
    pub risk: ActionRisk,
    pub impact_summary: String,
    pub requested_at_revision: Revision,
    pub created_at: LogicalTick,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<LogicalTick>,
    pub status: ApprovalStatus,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_by: Option<Actor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decision_reason: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_at: Option<LogicalTick>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub execution_revision: Option<Revision>,
}

/// 人类或策略对挂起审批单的裁决指令。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "decision", rename_all = "snake_case", deny_unknown_fields)]
pub enum ApprovalDecision {
    Approve {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reason: Option<String>,
    },
    Reject {
        reason: String,
    },
    Cancel {
        reason: String,
    },
}

/// 纯无头无人类附着场景下的审批兜底策略。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum HeadlessApprovalPolicy {
    /// 保持挂起直到超时（逻辑时钟到达 `created_at + ttl_ticks` 自动标记 `Expired`）。
    PendingWithTimeout { ttl_ticks: u64 },
    /// 无人类附着时立即拒绝需审批的高风险动作。
    ImmediateReject,
    /// 对显式白名单内的动作自动放行，其余按超时挂起处理。
    WhitelistOrTimeout {
        whitelisted_actions: Vec<String>,
        ttl_ticks: u64,
    },
}

impl Default for HeadlessApprovalPolicy {
    fn default() -> Self {
        Self::PendingWithTimeout { ttl_ticks: 300 }
    }
}
