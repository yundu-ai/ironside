//! Structured `Action Log` audit summaries and deterministic NDJSON / Revision replay helpers
//! for the flagship **Daypulse** app.

use ironside_core::agent::{ActionLogEntry, ActionLogOutcome, ActorKind, ApprovalStatus, Revision};
use ironside_core::semantic::SemanticTree;
use ironside_kernel::{
    AgentKernel, KernelHandle, export_action_log_ndjson, parse_action_log_ndjson,
    replay_action_log_ndjson,
};
use serde::{Deserialize, Serialize};

use super::kernel_app::{DaypulseKernelApp, daypulse_default_kernel_config};

/// Single structured audit entry rendered in Daypulse's live human-agent collaboration feed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionAuditItem {
    pub seq: u64,
    pub actor_kind: ActorKind,
    pub actor_id: String,
    pub action: String,
    pub revision_before: u64,
    pub revision_after: u64,
    /// Normalized outcome status (`applied`, `pending_approval`, `approved`, `rejected`,
    /// `cancelled`, `expired`, or `error`).
    pub status: String,
    pub approval_id: Option<u64>,
    pub decided_by: Option<String>,
    pub detail: Option<String>,
}

impl ActionAuditItem {
    pub fn from_entry(entry: &ActionLogEntry) -> Self {
        let (status, approval_id, decided_by, detail) = match &entry.outcome {
            ActionLogOutcome::Applied { .. } => ("applied".to_string(), None, None, None),
            ActionLogOutcome::PendingApproval { approval_id } => (
                "pending_approval".to_string(),
                Some(approval_id.value()),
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
                let status_str = match status {
                    ApprovalStatus::Approved => "approved",
                    ApprovalStatus::Rejected => "rejected",
                    ApprovalStatus::Cancelled => "cancelled",
                    ApprovalStatus::Expired => "expired",
                    ApprovalStatus::Pending => "pending",
                };
                (
                    status_str.to_string(),
                    Some(approval_id.value()),
                    Some(decided_by.id.clone()),
                    reason.clone(),
                )
            }
            ActionLogOutcome::Rejected { error } => {
                ("error".to_string(), None, None, Some(error.to_string()))
            }
        };

        Self {
            seq: entry.seq,
            actor_kind: entry.actor.kind,
            actor_id: entry.actor.id.clone(),
            action: entry.action.clone(),
            revision_before: entry.revision_before.value(),
            revision_after: entry.revision_after.value(),
            status,
            approval_id,
            decided_by,
            detail,
        }
    }

    pub fn is_agent(&self) -> bool {
        self.actor_kind == ActorKind::Agent
    }

    pub fn short_action_name(&self) -> &str {
        self.action
            .strip_prefix("daypulse.")
            .unwrap_or(&self.action)
    }
}

/// Structured summary of Daypulse `Action Log` entries distinguishing Human vs AI Agent actors,
/// revision transitions, and approval governance results.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct ActionLogSummary {
    pub current_revision: u64,
    pub total_entries: usize,
    pub human_actions: usize,
    pub agent_actions: usize,
    pub pending_approvals: usize,
    pub approved_count: usize,
    pub rejected_count: usize,
    /// Most recent audit entries (newest first, capped by `max_recent`).
    pub recent: Vec<ActionAuditItem>,
}

/// Deterministic replay verification report produced from an NDJSON `Action Log`.
#[derive(Debug, Clone, PartialEq)]
pub struct DaypulseReplayReport {
    pub target_revision: Option<Revision>,
    pub replayed_entries: usize,
    pub final_revision: Revision,
    pub semantic_tree: SemanticTree,
    pub summary: ActionLogSummary,
}

/// Aggregates a structured [`ActionLogSummary`] from raw kernel [`ActionLogEntry`] records.
pub fn summarize_action_log(
    entries: &[ActionLogEntry],
    current_revision: u64,
    pending_approvals: usize,
    max_recent: usize,
) -> ActionLogSummary {
    let mut human_actions = 0usize;
    let mut agent_actions = 0usize;
    let mut approved_count = 0usize;
    let mut rejected_count = 0usize;
    let mut inferred_rev = current_revision;

    for entry in entries {
        inferred_rev = inferred_rev.max(entry.revision_after.value());
        match entry.actor.kind {
            ActorKind::Human => human_actions += 1,
            ActorKind::Agent => agent_actions += 1,
            _ => {}
        }
        match &entry.outcome {
            ActionLogOutcome::ApprovalDecided {
                status: ApprovalStatus::Approved,
                ..
            } => approved_count += 1,
            ActionLogOutcome::ApprovalDecided {
                status: ApprovalStatus::Rejected | ApprovalStatus::Cancelled,
                ..
            }
            | ActionLogOutcome::Rejected { .. } => rejected_count += 1,
            _ => {}
        }
    }

    let recent = entries
        .iter()
        .rev()
        .take(max_recent)
        .map(ActionAuditItem::from_entry)
        .collect();

    ActionLogSummary {
        current_revision: inferred_rev,
        total_entries: entries.len(),
        human_actions,
        agent_actions,
        pending_approvals,
        approved_count,
        rejected_count,
        recent,
    }
}

/// Replays a complete NDJSON `Action Log` into a fresh [`AgentKernel<DaypulseKernelApp>`].
pub fn replay_daypulse_ndjson(ndjson: &str) -> Result<AgentKernel<DaypulseKernelApp>, String> {
    replay_action_log_ndjson(
        DaypulseKernelApp::with_sample_data(),
        daypulse_default_kernel_config(),
        ndjson,
    )
}

/// Replays an NDJSON `Action Log` up to `target_revision` (inclusive) into a fresh
/// [`DaypulseKernelApp`] and returns the reconstructed `Revision`, `SemanticTree`, and summary.
pub fn replay_daypulse_ndjson_to_revision(
    ndjson: &str,
    target_revision: Revision,
) -> Result<DaypulseReplayReport, String> {
    let entries = parse_action_log_ndjson(ndjson)?;
    let selected: Vec<ActionLogEntry> = entries
        .into_iter()
        .take_while(|entry| entry.revision_after <= target_revision)
        .collect();
    let replayed_entries = selected.len();
    let sliced = export_action_log_ndjson(&selected)?;
    let kernel = replay_daypulse_ndjson(&sliced)?;
    let final_revision = kernel.revision();
    let semantic_tree = kernel.semantic_tree().clone();
    let pending = kernel.pending_approvals().len();
    let summary = summarize_action_log(&selected, final_revision.value(), pending, 12);

    Ok(DaypulseReplayReport {
        target_revision: Some(target_revision),
        replayed_entries,
        final_revision,
        semantic_tree,
        summary,
    })
}

/// Replays `ndjson` into a fresh [`DaypulseKernelApp`] and verifies field-by-field consistency
/// of `Revision` and `SemanticTree` against the live [`KernelHandle`].
pub fn verify_daypulse_ndjson_replay(
    live_handle: &KernelHandle,
    ndjson: &str,
) -> Result<DaypulseReplayReport, String> {
    let entries = parse_action_log_ndjson(ndjson)?;
    let kernel = replay_daypulse_ndjson(ndjson)?;
    let live = live_handle.snapshot().wait();

    if kernel.revision() != live.revision {
        return Err(format!(
            "replay revision mismatch: replayed {}, live {}",
            kernel.revision(),
            live.revision
        ));
    }
    if kernel.semantic_tree() != &live.semantic_tree {
        return Err("replay semantic_tree mismatch against live DaypulseKernelApp".to_string());
    }

    let pending = kernel.pending_approvals().len();
    let summary = summarize_action_log(&entries, kernel.revision().value(), pending, 12);

    Ok(DaypulseReplayReport {
        target_revision: None,
        replayed_entries: entries.len(),
        final_revision: kernel.revision(),
        semantic_tree: kernel.semantic_tree().clone(),
        summary,
    })
}

impl DaypulseKernelApp {
    /// Builds a structured [`ActionLogSummary`] (Human vs Agent counts, revision transitions,
    /// and approval outcomes) from raw kernel log entries.
    pub fn action_log_summary(
        &self,
        entries: &[ActionLogEntry],
        max_recent: usize,
    ) -> ActionLogSummary {
        summarize_action_log(entries, 0, 0, max_recent)
    }

    /// Queries a live [`KernelHandle`] for its `Action Log` and pending approvals and returns a
    /// structured [`ActionLogSummary`].
    pub fn action_log_summary_from_handle(
        handle: &KernelHandle,
        max_recent: usize,
    ) -> Result<ActionLogSummary, String> {
        let snap = handle.snapshot().wait();
        let entries = handle.action_log().wait().map_err(|e| e.to_string())?;
        Ok(summarize_action_log(
            &entries,
            snap.revision.value(),
            snap.pending_approvals.len(),
            max_recent,
        ))
    }

    /// Deterministically replays a complete NDJSON `Action Log` into a fresh `DaypulseKernelApp`.
    pub fn replay_ndjson(ndjson: &str) -> Result<AgentKernel<Self>, String> {
        replay_daypulse_ndjson(ndjson)
    }

    /// Deterministically replays an NDJSON `Action Log` up to `target_revision` (inclusive).
    pub fn replay_ndjson_to_revision(
        ndjson: &str,
        target_revision: Revision,
    ) -> Result<DaypulseReplayReport, String> {
        replay_daypulse_ndjson_to_revision(ndjson, target_revision)
    }

    /// Replays `ndjson` and verifies field-by-field `Revision` and `SemanticTree` equality
    /// against `live_handle`.
    pub fn verify_ndjson_replay(
        live_handle: &KernelHandle,
        ndjson: &str,
    ) -> Result<DaypulseReplayReport, String> {
        verify_daypulse_ndjson_replay(live_handle, ndjson)
    }
}
