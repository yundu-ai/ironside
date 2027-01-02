//! `Agent Kernel`-governed desktop auto-updater enforcing `Capability`, `Approval`,
//! `EditLease` non-interruption, and deterministic `ActionLog` auditing (ADR-0031).

mod kernel_app;

use std::fmt;

use ironside_core::agent::{
    ActionError, ActionLogEntry, ActionRequest, ActionRisk, Actor, ApprovalDecision, ApprovalId,
    ApprovalRecord, ApprovalStatus, CapabilityEffect, CapabilityPolicy, DispatchOutcome, EditLease,
};
use ironside_kernel::{
    AgentKernel, InMemoryKernelStore, KernelApp, KernelConfig, KernelStore, StoreError,
};
use ironside_updater::{
    AppUpdater, BootRecoveryOutcome, PlatformUpdaterAdapter, StagedUpdateReceipt,
    UpdateApplyOutcome, UpdateCheckOutcome, UpdateTransport, UpdaterError, UpdaterState,
};
use serde_json::{Value, json};

pub use kernel_app::{
    ACTION_UPDATE_APPLY, ACTION_UPDATE_BOOT_HEALTH, ACTION_UPDATE_CHECK, ACTION_UPDATE_DEFER,
    ACTION_UPDATE_DOWNLOAD, ACTION_UPDATE_ROLLBACK, UpdaterKernelApp,
    default_updater_capability_policy,
};

/// Errors produced by [`GovernedAppUpdater`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GovernedUpdaterError {
    Updater(UpdaterError),
    Kernel(ActionError),
    Store(String),
    Mount(String),
}

impl fmt::Display for GovernedUpdaterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Updater(err) => write!(f, "{err}"),
            Self::Kernel(err) => write!(f, "{err}"),
            Self::Store(reason) => write!(f, "updater audit store error: {reason}"),
            Self::Mount(reason) => write!(f, "updater kernel mount error: {reason}"),
        }
    }
}

impl std::error::Error for GovernedUpdaterError {}

impl From<UpdaterError> for GovernedUpdaterError {
    fn from(err: UpdaterError) -> Self {
        Self::Updater(err)
    }
}

impl From<ActionError> for GovernedUpdaterError {
    fn from(err: ActionError) -> Self {
        Self::Kernel(err)
    }
}

impl From<StoreError> for GovernedUpdaterError {
    fn from(err: StoreError) -> Self {
        Self::Store(err.to_string())
    }
}

/// Result of requesting or deciding a governed update application.
#[derive(Debug, Clone, PartialEq)]
pub enum ApplyDecision {
    /// Deferred without disrupting active user editing because one or more `EditLease`s are active.
    DeferredByActiveEditLease { leases: Vec<EditLease> },
    /// Parked in [`AgentKernel`] waiting for explicit `Human` or `System` approval.
    PendingApproval(Box<ApprovalRecord>),
    /// Authorized and atomically applied via the configured platform adapter.
    Applied(UpdateApplyOutcome),
    /// Approval was rejected or cancelled; no installed files were modified.
    Rejected { approval: Box<ApprovalRecord> },
}

/// Wraps [`AppUpdater`] with [`AgentKernel`] `Capability`, `Approval`, `EditLease`, and `ActionLog`
/// governance so background updates never interrupt active writing or bypass audit trails.
pub struct GovernedAppUpdater<T: UpdateTransport, A: PlatformUpdaterAdapter> {
    updater: AppUpdater<T, A>,
    kernel: AgentKernel<UpdaterKernelApp, InMemoryKernelStore>,
}

impl<T: UpdateTransport, A: PlatformUpdaterAdapter> GovernedAppUpdater<T, A> {
    /// Constructs a governed updater using [`default_updater_capability_policy`] with a human
    /// surface attached so `update.apply` parks for explicit `Approval`.
    pub fn new(updater: AppUpdater<T, A>) -> Result<Self, GovernedUpdaterError> {
        Self::with_policy(updater, default_updater_capability_policy())
    }

    /// Constructs a governed updater with a custom [`CapabilityPolicy`].
    pub fn with_policy(
        updater: AppUpdater<T, A>,
        policy: CapabilityPolicy,
    ) -> Result<Self, GovernedUpdaterError> {
        let config = KernelConfig::default()
            .with_policy(policy)
            .with_human_attached(true);
        Self::with_kernel_config(updater, config)
    }

    /// Constructs a governed updater with an explicit [`KernelConfig`].
    pub fn with_kernel_config(
        updater: AppUpdater<T, A>,
        config: KernelConfig,
    ) -> Result<Self, GovernedUpdaterError> {
        let app = UpdaterKernelApp::new(updater.config().current_version.clone());
        let kernel = AgentKernel::mount_with_config(app, config)
            .map_err(|err| GovernedUpdaterError::Mount(err.to_string()))?;
        Ok(Self { updater, kernel })
    }

    pub fn updater(&self) -> &AppUpdater<T, A> {
        &self.updater
    }

    pub fn kernel(&self) -> &AgentKernel<UpdaterKernelApp, InMemoryKernelStore> {
        &self.kernel
    }

    pub fn action_log(&self) -> Result<Vec<ActionLogEntry>, GovernedUpdaterError> {
        Ok(self.kernel.action_log()?)
    }

    pub fn export_action_log_ndjson(&self) -> Result<String, GovernedUpdaterError> {
        Ok(self.kernel.export_action_log_ndjson()?)
    }

    pub fn pending_approvals(&self) -> Vec<&ApprovalRecord> {
        self.kernel.pending_approvals()
    }

    /// Checks for signed HTTPS updates after enforcing `update.check` capability policy, recording
    /// both successes and security rejections in `ActionLog`.
    pub fn check_for_updates(
        &mut self,
        actor: Actor,
    ) -> Result<UpdateCheckOutcome, GovernedUpdaterError> {
        self.enforce_non_denied(&actor, ACTION_UPDATE_CHECK, ActionRisk::Read)?;

        match self.updater.check_for_updates() {
            Ok(outcome) => {
                let params = match &outcome {
                    UpdateCheckOutcome::UpToDate { current_version } => json!({
                        "status": "up_to_date",
                        "current_version": current_version,
                    }),
                    UpdateCheckOutcome::UpdateAvailable {
                        manifest,
                        target_key,
                    } => json!({
                        "status": "update_available",
                        "available_version": manifest.version,
                        "target_key": target_key,
                    }),
                    UpdateCheckOutcome::DisabledByPolicy { reason } => json!({
                        "status": "disabled_by_policy",
                        "reason": reason,
                    }),
                };
                let _ =
                    self.kernel
                        .dispatch(ActionRequest::new(actor, ACTION_UPDATE_CHECK, params))?;
                Ok(outcome)
            }
            Err(err) => {
                let _ = self.kernel.dispatch(ActionRequest::new(
                    actor,
                    ACTION_UPDATE_CHECK,
                    json!({
                        "manifest_url": self.updater.config().manifest_url,
                        "error": err.to_string(),
                    }),
                ));
                Err(GovernedUpdaterError::Updater(err))
            }
        }
    }

    /// Downloads and verifies the update into isolated staging under `update.download` capability
    /// governance, auditing both staged receipts and integrity failures in `ActionLog`.
    pub fn download_update(
        &mut self,
        actor: Actor,
    ) -> Result<StagedUpdateReceipt, GovernedUpdaterError> {
        self.enforce_non_denied(&actor, ACTION_UPDATE_DOWNLOAD, ActionRisk::Write)?;

        match self.updater.download_and_stage() {
            Ok(receipt) => {
                let params = json!({
                    "version": receipt.version,
                    "target_key": receipt.target_key,
                    "sha256": receipt.sha256,
                    "used_delta": receipt.used_delta,
                    "size_bytes": receipt.size_bytes,
                });
                let _ = self.kernel.dispatch(ActionRequest::new(
                    actor,
                    ACTION_UPDATE_DOWNLOAD,
                    params,
                ))?;
                Ok(receipt)
            }
            Err(err) => {
                let _ = self.kernel.dispatch(ActionRequest::new(
                    actor,
                    ACTION_UPDATE_DOWNLOAD,
                    json!({ "error": err.to_string() }),
                ));
                Err(GovernedUpdaterError::Updater(err))
            }
        }
    }

    /// Convenience wrapper reading active [`EditLease`]s directly from an application [`AgentKernel`].
    pub fn request_apply_for_kernel<K: KernelApp, St: KernelStore>(
        &mut self,
        actor: Actor,
        app_kernel: &AgentKernel<K, St>,
    ) -> Result<ApplyDecision, GovernedUpdaterError> {
        let leases = app_kernel.active_leases();
        self.request_apply(actor, &leases)
    }

    /// Requests atomic update installation under `update.apply` governance:
    /// 1. Enforces `CapabilityPolicy` (Default-Deny blocks unauthorized actors).
    /// 2. Defers cleanly with [`ApplyDecision::DeferredByActiveEditLease`] if any `EditLease`
    ///    is active, recording a `update.defer` audit entry in `ActionLog`.
    /// 3. Parks for explicit `Approval` when policy requires approval, or applies immediately when
    ///    explicitly allowed.
    pub fn request_apply(
        &mut self,
        actor: Actor,
        active_leases: &[&EditLease],
    ) -> Result<ApplyDecision, GovernedUpdaterError> {
        let staged_version = match self.updater.state() {
            UpdaterState::Staged { manifest, .. } => manifest.version.clone(),
            other => {
                return Err(GovernedUpdaterError::Updater(UpdaterError::InvalidState {
                    expected: "staged",
                    actual: other.kind_name().to_string(),
                }));
            }
        };

        self.enforce_non_denied(&actor, ACTION_UPDATE_APPLY, ActionRisk::Destructive)?;

        if !active_leases.is_empty() {
            let owned: Vec<EditLease> =
                active_leases.iter().map(|lease| (*lease).clone()).collect();
            self.record_deferral_audit(&actor, &staged_version, &owned)?;
            return Ok(ApplyDecision::DeferredByActiveEditLease { leases: owned });
        }

        let params = json!({
            "version": staged_version,
            "current_version": self.updater.config().current_version,
            "target_key": self.updater.config().target_key,
        });
        match self
            .kernel
            .dispatch(ActionRequest::new(actor, ACTION_UPDATE_APPLY, params))?
        {
            DispatchOutcome::PendingApproval(record) => Ok(ApplyDecision::PendingApproval(record)),
            DispatchOutcome::Applied(_) => {
                let outcome = self.updater.apply_staged_update()?;
                Ok(ApplyDecision::Applied(outcome))
            }
        }
    }

    /// Convenience wrapper deciding a pending update approval against an application [`AgentKernel`].
    pub fn decide_apply_approval_for_kernel<K: KernelApp, St: KernelStore>(
        &mut self,
        approval_id: ApprovalId,
        decided_by: Actor,
        decision: ApprovalDecision,
        app_kernel: &AgentKernel<K, St>,
    ) -> Result<ApplyDecision, GovernedUpdaterError> {
        let leases = app_kernel.active_leases();
        self.decide_apply_approval(approval_id, decided_by, decision, &leases)
    }

    /// Decides a pending `update.apply` approval.
    ///
    /// Re-checks `active_leases` before executing `Approve` so newly started editing is never
    /// interrupted; keeps the pending approval valid until editing finishes.
    pub fn decide_apply_approval(
        &mut self,
        approval_id: ApprovalId,
        decided_by: Actor,
        decision: ApprovalDecision,
        active_leases: &[&EditLease],
    ) -> Result<ApplyDecision, GovernedUpdaterError> {
        if matches!(decision, ApprovalDecision::Approve { .. }) {
            if !active_leases.is_empty() {
                let owned: Vec<EditLease> =
                    active_leases.iter().map(|lease| (*lease).clone()).collect();
                return Ok(ApplyDecision::DeferredByActiveEditLease { leases: owned });
            }
            if !matches!(self.updater.state(), UpdaterState::Staged { .. }) {
                return Err(GovernedUpdaterError::Updater(UpdaterError::InvalidState {
                    expected: "staged",
                    actual: self.updater.state().kind_name().to_string(),
                }));
            }
        }

        let resolution = self
            .kernel
            .decide_approval(approval_id, decided_by, decision)?;
        match resolution.approval.status {
            ApprovalStatus::Approved => {
                let outcome = self.updater.apply_staged_update()?;
                Ok(ApplyDecision::Applied(outcome))
            }
            _ => Ok(ApplyDecision::Rejected {
                approval: Box::new(resolution.approval),
            }),
        }
    }

    /// Confirms healthy first boot after restart and records `update.boot_health` in `ActionLog`.
    pub fn confirm_boot_healthy(
        &mut self,
        actor: Actor,
    ) -> Result<BootRecoveryOutcome, GovernedUpdaterError> {
        let outcome = self.updater.confirm_boot_healthy()?;
        if let BootRecoveryOutcome::ConfirmedHealthy { version } = &outcome {
            let _ = self.kernel.dispatch(ActionRequest::new(
                actor,
                ACTION_UPDATE_BOOT_HEALTH,
                json!({ "status": "healthy", "version": version }),
            ))?;
        }
        Ok(outcome)
    }

    /// Runs the first-boot health probe and writes either `update.boot_health` or `update.rollback`
    /// into `ActionLog` so every automatic recovery is deterministically auditable.
    pub fn recover_or_rollback_on_boot<F>(
        &mut self,
        actor: Actor,
        health_probe: F,
    ) -> Result<BootRecoveryOutcome, GovernedUpdaterError>
    where
        F: FnOnce(&std::path::Path) -> Result<(), String>,
    {
        let outcome = self.updater.recover_or_rollback_on_boot(health_probe)?;
        match &outcome {
            BootRecoveryOutcome::ConfirmedHealthy { version } => {
                let _ = self.kernel.dispatch(ActionRequest::new(
                    actor,
                    ACTION_UPDATE_BOOT_HEALTH,
                    json!({ "status": "healthy", "version": version }),
                ))?;
            }
            BootRecoveryOutcome::RolledBack {
                failed_version,
                restored_version,
                reason,
            } => {
                let _ = self.kernel.dispatch(ActionRequest::new(
                    actor,
                    ACTION_UPDATE_ROLLBACK,
                    json!({
                        "failed_version": failed_version,
                        "restored_version": restored_version,
                        "reason": reason,
                    }),
                ))?;
            }
            BootRecoveryOutcome::NoPendingUpdate => {}
        }
        Ok(outcome)
    }

    fn enforce_non_denied(
        &mut self,
        actor: &Actor,
        action: &str,
        risk: ActionRisk,
    ) -> Result<(), GovernedUpdaterError> {
        if self.kernel.policy().evaluate(actor, action, risk, None) == CapabilityEffect::Deny {
            // Dispatch through AgentKernel so Default-Deny rejection is recorded in ActionLog.
            let err = self
                .kernel
                .dispatch(ActionRequest::new(actor.clone(), action, json!({})))
                .expect_err("denied action must fail in kernel");
            return Err(GovernedUpdaterError::Kernel(err));
        }
        Ok(())
    }

    fn record_deferral_audit(
        &mut self,
        requested_by: &Actor,
        staged_version: &str,
        leases: &[EditLease],
    ) -> Result<(), GovernedUpdaterError> {
        let lease_json: Vec<Value> = leases
            .iter()
            .map(|lease| {
                json!({
                    "target": lease.target.as_str(),
                    "holder": lease.holder.id,
                    "expires_at": lease.expires_at.value(),
                })
            })
            .collect();
        let params = json!({
            "reason": "active_edit_lease",
            "deferred_version": staged_version,
            "requested_by": requested_by.id,
            "active_leases": lease_json,
        });
        let audit_actor = if self.kernel.policy().evaluate(
            requested_by,
            ACTION_UPDATE_DEFER,
            ActionRisk::Read,
            None,
        ) == CapabilityEffect::Allow
        {
            requested_by.clone()
        } else {
            Actor::system("updater-governance")
        };
        let _ =
            self.kernel
                .dispatch(ActionRequest::new(audit_actor, ACTION_UPDATE_DEFER, params))?;
        Ok(())
    }
}
