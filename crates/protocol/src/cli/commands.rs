use std::io::Write;

use ironside_core::agent::{
    ActionRequest, Actor, ApprovalDecision, ApprovalId, DispatchOutcome, Revision, SubtreeQuery,
    TraceContext,
};
use ironside_core::semantic::SemanticKey;
use ironside_kernel::{KernelHandle, action_error_code};
use serde_json::{Value, json};

use crate::schema::{validate_action_input_params, validate_action_output};

use super::args::{ApprovalSubcommand, LogSubcommand};
use super::output::{
    CliExitCode, CliReplaySummary, CliWriter, EXIT_INTERNAL, EXIT_USAGE_OR_CONTRACT,
};

pub(super) struct InvokeOptions {
    pub(super) actor: Actor,
    pub(super) action: String,
    pub(super) params: String,
    pub(super) target: Option<String>,
    pub(super) expected_revision: Option<u64>,
    pub(super) trace: Option<TraceContext>,
}

pub(super) struct CliRunResult {
    pub(super) exit_code: CliExitCode,
    pub(super) action_outcome: Option<&'static str>,
    pub(super) approval_id: Option<ApprovalId>,
    pub(super) error_type: Option<&'static str>,
}

impl CliRunResult {
    pub(super) fn ok(exit_code: CliExitCode) -> Self {
        Self {
            exit_code,
            action_outcome: None,
            approval_id: None,
            error_type: None,
        }
    }

    pub(super) fn err(exit_code: CliExitCode, error_type: &'static str) -> Self {
        Self {
            exit_code,
            action_outcome: None,
            approval_id: None,
            error_type: Some(error_type),
        }
    }
}

fn parse_semantic_key<O: Write, E: Write>(
    io: &mut CliWriter<'_, O, E>,
    cmd: &str,
    raw: String,
) -> Result<SemanticKey, CliExitCode> {
    SemanticKey::new(raw).map_err(|err| {
        io.fail(
            cmd,
            EXIT_USAGE_OR_CONTRACT,
            "invalid_semantic_key",
            err.to_string(),
            None,
        )
    })
}

pub(super) fn run_doctor<O: Write, E: Write>(
    io: &mut CliWriter<'_, O, E>,
    kernel: &KernelHandle,
) -> CliRunResult {
    let snap = kernel.snapshot().wait();
    let schemas = crate::schema::export_core_schemas();
    let data = json!({
        "status": "ok",
        "cli_version": env!("CARGO_PKG_VERSION"),
        "schema_draft": crate::schema::SCHEMA_DRAFT_2020_12,
        "core_schema_count": schemas.len(),
        "no_color": super::output::no_color_enabled(),
        "kernel": {
            "app_id": snap.metadata.id,
            "app_name": snap.metadata.name,
            "app_version": snap.metadata.version,
            "revision": snap.revision,
            "node_count": snap.semantic_tree.len(),
        }
    });
    let human = format!(
        "Doctor OK: {} ({}) @ {} | {} nodes | {} core schemas ({})\n",
        snap.metadata.name,
        snap.metadata.id,
        snap.revision,
        snap.semantic_tree.len(),
        schemas.len(),
        crate::schema::SCHEMA_DRAFT_2020_12
    );
    CliRunResult::ok(io.succeed("doctor", data, &human))
}

pub(super) fn run_observe<O: Write, E: Write>(
    io: &mut CliWriter<'_, O, E>,
    kernel: &KernelHandle,
    key: Option<String>,
    offset: usize,
    limit: Option<usize>,
    full: bool,
) -> CliRunResult {
    if let Some(raw_key) = key {
        let parsed_key = match parse_semantic_key(io, "observe", raw_key) {
            Ok(k) => k,
            Err(code) => return CliRunResult::err(code, "invalid_semantic_key"),
        };
        let query = SubtreeQuery {
            root_key: Some(parsed_key),
            roles: None,
            offset,
            limit,
        };
        match kernel.query_subtree(query).wait() {
            Ok(subtree) => {
                let msg = format!(
                    "Subtree `{}` @ {} ({} matched, showing {})\n",
                    subtree.root_key,
                    subtree.revision,
                    subtree.total_matched,
                    subtree.nodes.len()
                );
                CliRunResult::ok(io.succeed(
                    "observe",
                    serde_json::to_value(&subtree).unwrap(),
                    &msg,
                ))
            }
            Err(err) => {
                let err_type = action_error_code(&err);
                CliRunResult::err(io.fail_action_error("observe", err), err_type)
            }
        }
    } else if full {
        let snap = kernel.snapshot().wait();
        let msg = format!(
            "SemanticTree @ {} ({} nodes)\n",
            snap.revision,
            snap.semantic_tree.len()
        );
        CliRunResult::ok(io.succeed(
            "observe",
            serde_json::to_value(&snap.semantic_tree).unwrap(),
            &msg,
        ))
    } else {
        let summary = kernel.observe_summary(None).wait();
        let msg = format!(
            "Summary @ {} ({} nodes, {} pending approvals)\n",
            summary.revision, summary.total_nodes, summary.pending_approvals
        );
        CliRunResult::ok(io.succeed("observe", serde_json::to_value(&summary).unwrap(), &msg))
    }
}

pub(super) fn run_actions<O: Write, E: Write>(
    io: &mut CliWriter<'_, O, E>,
    kernel: &KernelHandle,
    actor: Actor,
) -> CliRunResult {
    let actions = kernel.actions(Some(actor)).wait();
    let lines: Vec<String> = actions
        .iter()
        .map(|a| format!("- {} ({:?}): {}", a.name, a.risk, a.description))
        .collect();
    CliRunResult::ok(io.succeed(
        "actions",
        serde_json::to_value(&actions).unwrap(),
        &format!("{}\n", lines.join("\n")),
    ))
}

pub(super) fn run_invoke<O: Write, E: Write>(
    io: &mut CliWriter<'_, O, E>,
    kernel: &KernelHandle,
    opts: InvokeOptions,
) -> CliRunResult {
    let parsed_params: Value = match serde_json::from_str(&opts.params) {
        Ok(v) => v,
        Err(err) => {
            let code = io.fail(
                "invoke",
                EXIT_USAGE_OR_CONTRACT,
                "invalid_json",
                format!("failed to parse --params JSON: {err}"),
                None,
            );
            return CliRunResult::err(code, "invalid_json");
        }
    };

    let all_actions = kernel.actions(None).wait();
    let matched_desc = all_actions.iter().find(|d| d.name == opts.action);
    if let Some(desc) = matched_desc
        && let Err(err) = validate_action_input_params(desc, &parsed_params)
    {
        let code = io.fail(
            "invoke",
            EXIT_USAGE_OR_CONTRACT,
            "schema_validation_failed",
            err.to_string(),
            None,
        );
        return CliRunResult::err(code, "schema_validation_failed");
    }

    let mut request = ActionRequest::new(opts.actor, opts.action, parsed_params);
    if let Some(raw_target) = opts.target {
        match parse_semantic_key(io, "invoke", raw_target) {
            Ok(key) => request = request.with_target(key),
            Err(code) => return CliRunResult::err(code, "invalid_semantic_key"),
        }
    }
    if let Some(rev) = opts.expected_revision {
        request = request.with_expected_revision(Revision::new(rev));
    }
    if let Some(trace_ctx) = opts.trace {
        request = request.with_trace(trace_ctx);
    }

    match kernel.dispatch(request).wait() {
        Ok(DispatchOutcome::Applied(outcome)) => {
            if let Some(desc) = matched_desc
                && let Err(err) = validate_action_output(desc, &outcome.output)
            {
                let code = io.fail(
                    "invoke",
                    EXIT_INTERNAL,
                    "output_schema_violation",
                    format!(
                        "action `{}` output violated output_schema: {err}",
                        desc.name
                    ),
                    None,
                );
                return CliRunResult {
                    exit_code: code,
                    action_outcome: Some("applied"),
                    approval_id: None,
                    error_type: Some("output_schema_violation"),
                };
            }
            let msg = format!("Applied @ {}: {}\n", outcome.revision, outcome.output);
            let code = io.succeed(
                "invoke",
                serde_json::to_value(DispatchOutcome::Applied(outcome)).unwrap(),
                &msg,
            );
            CliRunResult {
                exit_code: code,
                action_outcome: Some("applied"),
                approval_id: None,
                error_type: None,
            }
        }
        Ok(DispatchOutcome::PendingApproval(approval)) => {
            let approval_id = approval.id;
            let msg = format!(
                "Pending approval {} ({})\n",
                approval.id, approval.impact_summary
            );
            let code = io.pending(
                "invoke",
                serde_json::to_value(DispatchOutcome::PendingApproval(approval)).unwrap(),
                &msg,
            );
            CliRunResult {
                exit_code: code,
                action_outcome: Some("pending_approval"),
                approval_id: Some(approval_id),
                error_type: None,
            }
        }
        Err(err) => {
            let err_type = action_error_code(&err);
            let code = io.fail_action_error("invoke", err);
            CliRunResult {
                exit_code: code,
                action_outcome: Some("rejected"),
                approval_id: None,
                error_type: Some(err_type),
            }
        }
    }
}

pub(super) fn run_approvals<O: Write, E: Write>(
    io: &mut CliWriter<'_, O, E>,
    kernel: &KernelHandle,
    actor: Actor,
    action: ApprovalSubcommand,
) -> CliRunResult {
    let (id, decision, cmd, verb, include_outcome) = match action {
        ApprovalSubcommand::List => {
            let snap = kernel.snapshot().wait();
            let msg = format!("Pending approvals: {}\n", snap.pending_approvals.len());
            return CliRunResult::ok(io.succeed(
                "approvals.list",
                serde_json::to_value(&snap.pending_approvals).unwrap(),
                &msg,
            ));
        }
        ApprovalSubcommand::Approve { id, reason } => (
            id,
            ApprovalDecision::Approve { reason },
            "approvals.approve",
            "Approved",
            true,
        ),
        ApprovalSubcommand::Reject { id, reason } => (
            id,
            ApprovalDecision::Reject { reason },
            "approvals.reject",
            "Rejected",
            false,
        ),
    };

    let approval_id = ApprovalId::new(id);
    match kernel.decide_approval(approval_id, actor, decision).wait() {
        Ok(res) => {
            let msg = format!("{verb} {}\n", res.approval.id);
            let data = if include_outcome {
                json!({ "approval": res.approval, "outcome": res.outcome })
            } else {
                json!({ "approval": res.approval })
            };
            CliRunResult {
                exit_code: io.succeed(cmd, data, &msg),
                action_outcome: None,
                approval_id: Some(approval_id),
                error_type: None,
            }
        }
        Err(err) => {
            let err_type = action_error_code(&err);
            CliRunResult {
                exit_code: io.fail_action_error(cmd, err),
                action_outcome: None,
                approval_id: Some(approval_id),
                error_type: Some(err_type),
            }
        }
    }
}

pub(super) fn run_log<O: Write, E: Write, F>(
    io: &mut CliWriter<'_, O, E>,
    kernel: &KernelHandle,
    replay_fn: Option<F>,
    action: LogSubcommand,
) -> CliRunResult
where
    F: FnOnce(&str) -> Result<CliReplaySummary, String>,
{
    match action {
        LogSubcommand::Export => match kernel.export_action_log_ndjson().wait() {
            Ok(ndjson) => match kernel.action_log().wait() {
                Ok(entries) => {
                    let data = json!({ "ndjson": ndjson, "count": entries.len() });
                    CliRunResult::ok(io.succeed("log.export", data, &format!("{ndjson}\n")))
                }
                Err(err) => CliRunResult::err(
                    io.fail(
                        "log.export",
                        EXIT_INTERNAL,
                        "export_failed",
                        err.to_string(),
                        None,
                    ),
                    "export_failed",
                ),
            },
            Err(err) => CliRunResult::err(
                io.fail(
                    "log.export",
                    EXIT_INTERNAL,
                    "export_failed",
                    err.to_string(),
                    None,
                ),
                "export_failed",
            ),
        },
        LogSubcommand::Replay { ndjson } => {
            let raw = match ndjson.strip_prefix('@') {
                Some(path) => match std::fs::read_to_string(path) {
                    Ok(content) => content,
                    Err(err) => {
                        return CliRunResult::err(
                            io.fail(
                                "log.replay",
                                EXIT_USAGE_OR_CONTRACT,
                                "read_failed",
                                format!("failed to read `{path}`: {err}"),
                                None,
                            ),
                            "read_failed",
                        );
                    }
                },
                None => ndjson,
            };
            let Some(replayer) = replay_fn else {
                return CliRunResult::err(
                    io.fail(
                        "log.replay",
                        EXIT_INTERNAL,
                        "replay_unavailable",
                        "no replay handler configured".to_string(),
                        None,
                    ),
                    "replay_unavailable",
                );
            };
            match replayer(&raw) {
                Ok(summary) => {
                    let msg = format!(
                        "Replayed {} entries -> {} ({} nodes)\n",
                        summary.replayed_entries, summary.revision, summary.total_nodes
                    );
                    CliRunResult::ok(io.succeed(
                        "log.replay",
                        serde_json::to_value(&summary).unwrap(),
                        &msg,
                    ))
                }
                Err(err) => CliRunResult::err(
                    io.fail("log.replay", EXIT_INTERNAL, "replay_failed", err, None),
                    "replay_failed",
                ),
            }
        }
    }
}
