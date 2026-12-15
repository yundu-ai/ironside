use ironside_core::agent::{
    ActionLogEntry, ActionLogOutcome, ActionRequest, ApprovalDecision, ApprovalStatus,
    DispatchOutcome,
};

use crate::app::KernelApp;
use crate::config::KernelConfig;
use crate::kernel::AgentKernel;
use crate::store::parse_action_log_ndjson;

/// 将导出的标准 NDJSON `ActionLog` 在全新 `KernelApp` 实例中确定性重放，
/// 还原完整提交状态、`SemanticTree` 与 `Revision`。
pub fn replay_action_log_ndjson<A: KernelApp>(
    app: A,
    config: KernelConfig,
    ndjson: &str,
) -> Result<AgentKernel<A>, String> {
    let entries = parse_action_log_ndjson(ndjson)?;
    let mut kernel = AgentKernel::mount_with_config(app, config).map_err(|err| err.to_string())?;

    for entry in entries {
        if entry.tick > kernel.clock() {
            let delta = entry.tick.value() - kernel.clock().value();
            kernel.advance_clock(delta);
        }

        match &entry.outcome {
            ActionLogOutcome::Applied { .. } => {
                let req = build_replay_request(&entry);
                let outcome = kernel
                    .dispatch(req)
                    .map_err(|err| format!("replay seq {} failed: {err}", entry.seq))?;
                if !matches!(outcome, DispatchOutcome::Applied(_)) {
                    return Err(format!(
                        "replay seq {} expected immediate Applied outcome",
                        entry.seq
                    ));
                }
            }
            ActionLogOutcome::PendingApproval { approval_id } => {
                let req = build_replay_request(&entry);
                kernel
                    .replay_pending_approval(&req, *approval_id)
                    .map_err(|err| {
                        format!("replay seq {} pending approval failed: {err}", entry.seq)
                    })?;
            }
            ActionLogOutcome::ApprovalDecided {
                approval_id,
                status,
                decided_by,
                reason,
                ..
            } => {
                let decision = match status {
                    ApprovalStatus::Approved => ApprovalDecision::Approve {
                        reason: reason.clone(),
                    },
                    ApprovalStatus::Rejected => ApprovalDecision::Reject {
                        reason: reason.clone().unwrap_or_default(),
                    },
                    ApprovalStatus::Cancelled => ApprovalDecision::Cancel {
                        reason: reason.clone().unwrap_or_default(),
                    },
                    ApprovalStatus::Expired | ApprovalStatus::Pending => continue,
                };
                kernel
                    .decide_approval(*approval_id, decided_by.clone(), decision)
                    .map_err(|err| {
                        format!("replay seq {} approval decision failed: {err}", entry.seq)
                    })?;
            }
            ActionLogOutcome::Rejected { .. } => {}
        }
    }

    Ok(kernel)
}

fn build_replay_request(entry: &ActionLogEntry) -> ActionRequest {
    let mut req = ActionRequest::new(
        entry.actor.clone(),
        entry.action.clone(),
        entry.params.clone(),
    )
    .with_expected_revision(entry.revision_before);
    if let Some(target) = &entry.target {
        req = req.with_target(target.clone());
    }
    if let Some(trace) = &entry.trace {
        req = req.with_trace(trace.clone());
    }
    req
}
