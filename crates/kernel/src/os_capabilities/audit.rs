//! Structured audit projection from `ActionLogEntry` for governed `os.*` capability calls.

use ironside_core::agent::{
    ActionError, ActionLogEntry, ActionLogOutcome, Actor, ApprovalId, ApprovalStatus,
};
use ironside_core::os_capabilities::{OsCapabilityDomain, capability_domain};
use ironside_core::semantic::SemanticKey;
use serde::{Deserialize, Serialize};

/// Returns the canonical semantic tree target key for an `os.*` capability domain.
pub fn domain_semantic_key(capability: &str) -> Option<SemanticKey> {
    let raw = match capability_domain(capability)? {
        OsCapabilityDomain::SecureStorage => "os_capabilities/secure_storage",
        OsCapabilityDomain::Permissions => "os_capabilities/permissions",
        OsCapabilityDomain::Biometrics => "os_capabilities/biometrics",
        OsCapabilityDomain::Notifications => "os_capabilities/notifications",
        OsCapabilityDomain::ShareAndPicker => "os_capabilities/share_and_picker",
        OsCapabilityDomain::DeepLink => "os_capabilities/deeplink",
        OsCapabilityDomain::Clipboard => "os_capabilities/clipboard",
        OsCapabilityDomain::DeviceState => "os_capabilities/device_state",
    };
    SemanticKey::new(raw).ok()
}

/// Normalized governance verdict extracted from an `ActionLogEntry` for an `os.*` capability call.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OsCapabilityAuditVerdict {
    Applied,
    PendingApproval,
    Approved,
    ApprovalRejected,
    ApprovalCancelled,
    ApprovalExpired,
    Denied,
    Failed,
}

/// Deterministic audit projection linking an `ActionLog` sequence entry to its actor, target
/// `os.*` capability name, semantic target key, and final governance verdict.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OsCapabilityAuditEntry {
    pub seq: u64,
    pub actor: Actor,
    pub capability: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<SemanticKey>,
    pub verdict: OsCapabilityAuditVerdict,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub approval_id: Option<ApprovalId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_by: Option<Actor>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

impl OsCapabilityAuditEntry {
    /// Extracts a structured OS capability audit entry from a raw `ActionLogEntry` if the entry
    /// targets an `os.*` capability.
    pub fn from_action_log(entry: &ActionLogEntry) -> Option<Self> {
        if !entry.action.starts_with("os.") {
            return None;
        }
        let (verdict, approval_id, decided_by, detail) = match &entry.outcome {
            ActionLogOutcome::Applied { .. } => {
                (OsCapabilityAuditVerdict::Applied, None, None, None)
            }
            ActionLogOutcome::PendingApproval { approval_id } => (
                OsCapabilityAuditVerdict::PendingApproval,
                Some(*approval_id),
                None,
                None,
            ),
            ActionLogOutcome::ApprovalDecided {
                approval_id,
                status,
                decided_by,
                reason,
                ..
            } => {
                let verdict = match status {
                    ApprovalStatus::Approved => OsCapabilityAuditVerdict::Approved,
                    ApprovalStatus::Rejected => OsCapabilityAuditVerdict::ApprovalRejected,
                    ApprovalStatus::Cancelled => OsCapabilityAuditVerdict::ApprovalCancelled,
                    ApprovalStatus::Expired => OsCapabilityAuditVerdict::ApprovalExpired,
                    ApprovalStatus::Pending => OsCapabilityAuditVerdict::PendingApproval,
                };
                (
                    verdict,
                    Some(*approval_id),
                    Some(decided_by.clone()),
                    reason.clone(),
                )
            }
            ActionLogOutcome::Rejected { error } => {
                let verdict = match error {
                    ActionError::PermissionDenied { .. } => OsCapabilityAuditVerdict::Denied,
                    _ => OsCapabilityAuditVerdict::Failed,
                };
                (verdict, None, None, Some(error.to_string()))
            }
        };
        Some(Self {
            seq: entry.seq,
            actor: entry.actor.clone(),
            capability: entry.action.clone(),
            target: entry.target.clone(),
            verdict,
            approval_id,
            decided_by,
            detail,
        })
    }
}
