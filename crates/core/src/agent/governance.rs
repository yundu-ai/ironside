use std::fmt;

use serde::{Deserialize, Serialize};

use crate::semantic::SemanticKey;

use super::{ActionRequest, ActionRisk, Actor, ActorKind, Revision};

/// Deterministic logical clock tick independent of wall-clock time.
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

/// Soft edit lease held by an attached surface over a focused semantic subtree.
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
    /// Returns `true` while `now < self.expires_at`.
    pub const fn is_active_at(&self, now: LogicalTick) -> bool {
        now.0 < self.expires_at.0
    }

    /// Returns `true` if `actor` differs from the holder and `target` overlaps `self.target`
    /// (same node, ancestor, or descendant).
    pub fn conflicts_with(&self, actor: &Actor, target: &SemanticKey) -> bool {
        if &self.holder == actor {
            return false;
        }
        self.target.matches_prefix(target) || target.matches_prefix(&self.target)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum LeaseConflictPolicy {
    #[default]
    Reject,
    EscalateToApproval,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum CapabilityEffect {
    Allow,
    RequireApproval,
    Deny,
}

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

/// Capability authorization rule matching actors, action patterns (`*`, `<prefix>.*`, or exact),
/// risk bounds, and target prefixes.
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

/// Default-deny capability policy governing both agents and plugins.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct CapabilityPolicy {
    pub rules: Vec<CapabilityRule>,
}

impl CapabilityPolicy {
    pub fn default_deny() -> Self {
        Self { rules: Vec::new() }
    }

    /// Baseline policy allowing `Human` and `System` actors while denying `Agent` and `Plugin` by
    /// default.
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

    /// Returns `true` if any policy rule can require approval for `action` at `risk`.
    pub fn requires_approval_for_action(&self, action: &str, risk: ActionRisk) -> bool {
        self.rules.iter().any(|rule| {
            if rule.effect != CapabilityEffect::RequireApproval {
                return false;
            }
            if let Some(pattern) = &rule.action_pattern
                && !match_action_pattern(pattern, action)
            {
                return false;
            }
            if let Some(max_risk) = rule.max_risk
                && risk > max_risk
            {
                return false;
            }
            if let Some(min_risk) = rule.min_risk
                && risk < min_risk
            {
                return false;
            }
            true
        })
    }

    /// Evaluates authorization with default-deny and strictest-wins precedence
    /// (`Deny > RequireApproval > Allow`).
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

    /// Returns `true` if `actor` can obtain a non-`Deny` effect for `action` on any target,
    /// including rules scoped by `target_prefix` (used for tool/action catalog discovery).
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

/// Fallback approval policy when no human surface is attached.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "mode", rename_all = "snake_case", deny_unknown_fields)]
pub enum HeadlessApprovalPolicy {
    /// Keeps the approval pending until logical tick `created_at + ttl_ticks`, then marks it
    /// `Expired`.
    PendingWithTimeout {
        ttl_ticks: u64,
    },
    ImmediateReject,
    /// Auto-approves listed actions; other actions remain pending until `ttl_ticks` elapse.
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
