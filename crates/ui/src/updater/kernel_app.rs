//! Deterministic [`KernelApp`] backing [`super::GovernedAppUpdater`] for `Capability`,
//! `Approval`, and `ActionLog` governance.

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, ActorKind, ActorSelector,
    CapabilityPolicy, CapabilityRule,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{KernelApp, KernelAppMetadata};
use serde_json::{Value, json};

pub const ACTION_UPDATE_CHECK: &str = "update.check";
pub const ACTION_UPDATE_DOWNLOAD: &str = "update.download";
pub const ACTION_UPDATE_APPLY: &str = "update.apply";
pub const ACTION_UPDATE_DEFER: &str = "update.defer";
pub const ACTION_UPDATE_BOOT_HEALTH: &str = "update.boot_health";
pub const ACTION_UPDATE_ROLLBACK: &str = "update.rollback";

/// Builds the default ADR-0031 capability policy for desktop auto-updating:
/// - `Human`, `System`, and `Agent` may check for updates and download verified payloads to staging.
/// - `update.apply` (atomic swap + restart) requires explicit `Approval` for every actor.
/// - `Plugin` actors remain blocked under Default-Deny.
pub fn default_updater_capability_policy() -> CapabilityPolicy {
    let mut policy = CapabilityPolicy::default_deny();
    for kind in [ActorKind::Human, ActorKind::System, ActorKind::Agent] {
        policy.add_rule(
            CapabilityRule::allow(ActorSelector::Kind { kind })
                .with_action_pattern(ACTION_UPDATE_CHECK),
        );
        policy.add_rule(
            CapabilityRule::allow(ActorSelector::Kind { kind })
                .with_action_pattern(ACTION_UPDATE_DOWNLOAD),
        );
        policy.add_rule(
            CapabilityRule::allow(ActorSelector::Kind { kind })
                .with_action_pattern(ACTION_UPDATE_DEFER),
        );
    }
    for kind in [ActorKind::Human, ActorKind::System] {
        policy.add_rule(
            CapabilityRule::allow(ActorSelector::Kind { kind })
                .with_action_pattern(ACTION_UPDATE_BOOT_HEALTH),
        );
        policy.add_rule(
            CapabilityRule::allow(ActorSelector::Kind { kind })
                .with_action_pattern(ACTION_UPDATE_ROLLBACK),
        );
    }
    policy.add_rule(
        CapabilityRule::require_approval(ActorSelector::Any)
            .with_action_pattern(ACTION_UPDATE_APPLY),
    );
    policy
}

/// Deterministic semantic-first state tracked by the updater's embedded [`ironside_kernel::AgentKernel`].
#[derive(Debug, Clone)]
pub struct UpdaterKernelApp {
    current_version: String,
    available_version: Option<String>,
    staged_version: Option<String>,
    status_label: String,
    last_rollback_reason: Option<String>,
}

impl UpdaterKernelApp {
    pub fn new(current_version: impl Into<String>) -> Self {
        Self {
            current_version: current_version.into(),
            available_version: None,
            staged_version: None,
            status_label: "idle".to_string(),
            last_rollback_reason: None,
        }
    }
}

impl KernelApp for UpdaterKernelApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new(
            "ironside.updater",
            "Desktop Auto-Updater",
            &self.current_version,
        )
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                ACTION_UPDATE_CHECK,
                "Check for Updates",
                "Verify signed HTTPS latest.json manifest for a newer release.",
                ActionRisk::Read,
                json!({ "type": "object" }),
            ),
            ActionDescriptor::new(
                ACTION_UPDATE_DOWNLOAD,
                "Download Update",
                "Download update payload into isolated staging and verify SHA-256 + Ed25519.",
                ActionRisk::Write,
                json!({ "type": "object" }),
            ),
            ActionDescriptor::new(
                ACTION_UPDATE_APPLY,
                "Apply Staged Update",
                "Atomically swap the staged binary/bundle and schedule restart.",
                ActionRisk::Destructive,
                json!({ "type": "object" }),
            ),
            ActionDescriptor::new(
                ACTION_UPDATE_DEFER,
                "Defer Update Apply",
                "Record update deferral caused by an active EditLease.",
                ActionRisk::Read,
                json!({ "type": "object" }),
            ),
            ActionDescriptor::new(
                ACTION_UPDATE_BOOT_HEALTH,
                "Confirm Boot Health",
                "Record first-boot health probe verification outcome.",
                ActionRisk::Write,
                json!({ "type": "object" }),
            ),
            ActionDescriptor::new(
                ACTION_UPDATE_ROLLBACK,
                "Record Update Rollback",
                "Record automatic atomic rollback to previous healthy version.",
                ActionRisk::Destructive,
                json!({ "type": "object" }),
            ),
        ]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        if let Some(error_reason) = request.params.get("error").and_then(Value::as_str) {
            self.status_label = format!("{}_failed", request.action);
            return Err(ActionError::ExecutionFailed {
                reason: error_reason.to_string(),
            });
        }

        match request.action.as_str() {
            ACTION_UPDATE_CHECK => {
                let status = request
                    .params
                    .get("status")
                    .and_then(Value::as_str)
                    .unwrap_or("checked");
                self.available_version = request
                    .params
                    .get("available_version")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                self.status_label = status.to_string();
                Ok(request.params.clone())
            }
            ACTION_UPDATE_DOWNLOAD => {
                self.staged_version = request
                    .params
                    .get("version")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                self.status_label = "staged".to_string();
                Ok(request.params.clone())
            }
            ACTION_UPDATE_DEFER => {
                self.status_label = "deferred_by_edit_lease".to_string();
                Ok(request.params.clone())
            }
            ACTION_UPDATE_APPLY => {
                let target_version = request
                    .params
                    .get("version")
                    .and_then(Value::as_str)
                    .unwrap_or(&self.current_version)
                    .to_string();
                self.status_label = format!("applying:{target_version}");
                self.staged_version = None;
                Ok(json!({
                    "applied_version": target_version,
                    "previous_version": self.current_version,
                }))
            }
            ACTION_UPDATE_BOOT_HEALTH => {
                if let Some(version) = request.params.get("version").and_then(Value::as_str) {
                    self.current_version = version.to_string();
                }
                self.available_version = None;
                self.staged_version = None;
                self.status_label = "healthy".to_string();
                Ok(request.params.clone())
            }
            ACTION_UPDATE_ROLLBACK => {
                if let Some(restored) = request
                    .params
                    .get("restored_version")
                    .and_then(Value::as_str)
                {
                    self.current_version = restored.to_string();
                }
                self.last_rollback_reason = request
                    .params
                    .get("reason")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                self.status_label = "rolled_back".to_string();
                Ok(request.params.clone())
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let root_key = SemanticKey::new("updater")?;
        let status_key = SemanticKey::new("updater/status")?;
        let mut builder = SemanticTreeBuilder::new();
        let root = builder.set_root(
            SemanticNodeDraft::new(root_key, SemanticRole::Region)
                .with_label(format!("Desktop Auto-Updater ({})", self.current_version)),
        )?;
        let detail = match (
            &self.available_version,
            &self.staged_version,
            &self.last_rollback_reason,
        ) {
            (_, Some(staged), _) => format!("{}: staged={staged}", self.status_label),
            (Some(avail), None, _) => format!("{}: available={avail}", self.status_label),
            (None, None, Some(reason)) => format!("{}: rollback={reason}", self.status_label),
            (None, None, None) => self.status_label.clone(),
        };
        builder.add_child(
            root,
            SemanticNodeDraft::new(status_key, SemanticRole::Status)
                .with_label("Updater Status")
                .with_value(detail),
        )?;
        builder.build()
    }
}
