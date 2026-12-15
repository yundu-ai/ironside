use std::io::Write;

use clap::Parser;
use ironside_core::agent::{
    ActionRequest, Actor, ApprovalDecision, ApprovalId, DispatchOutcome, Revision, SubtreeQuery,
    TraceContext,
};
use ironside_core::semantic::SemanticKey;
use ironside_kernel::KernelHandle;
use serde_json::{Value, json};

use crate::schema::{validate_action_input_params, validate_action_output};

use super::args::{ApprovalSubcommand, CliArgs, CliCommand, LogSubcommand};
use super::output::{
    CliExitCode, CliReplaySummary, CliWriter, EXIT_INTERNAL, EXIT_OK, EXIT_USAGE_OR_CONTRACT,
    emit_json_error,
};

struct InvokeOptions {
    actor: Actor,
    action: String,
    params: String,
    target: Option<String>,
    expected_revision: Option<u64>,
    traceparent: Option<String>,
}

/// 执行无头 CLI 命令，严格区分 `stdout`（数据）与 `stderr`（诊断与人类错误）。
pub fn execute_cli<I, T, F>(
    argv: I,
    kernel: &KernelHandle,
    replay_fn: Option<F>,
    stdout: &mut impl Write,
    stderr: &mut impl Write,
) -> CliExitCode
where
    I: IntoIterator<Item = T>,
    T: Into<std::ffi::OsString> + Clone,
    F: FnOnce(&str) -> Result<CliReplaySummary, String>,
{
    let raw_args: Vec<std::ffi::OsString> = argv.into_iter().map(Into::into).collect();
    let wants_json = raw_args.iter().any(|arg| arg == "--json");

    let parsed = match CliArgs::try_parse_from(&raw_args) {
        Ok(args) => args,
        Err(err) => {
            if matches!(
                err.kind(),
                clap::error::ErrorKind::DisplayHelp | clap::error::ErrorKind::DisplayVersion
            ) {
                let _ = write!(stdout, "{err}");
                return CliExitCode(EXIT_OK);
            }
            let _ = write!(stderr, "{err}");
            if wants_json {
                emit_json_error(
                    stdout,
                    "parse",
                    EXIT_USAGE_OR_CONTRACT,
                    "usage_error",
                    err.to_string(),
                    None,
                );
            }
            return CliExitCode(EXIT_USAGE_OR_CONTRACT);
        }
    };

    let actor = parsed.build_actor();
    let mut io = CliWriter {
        as_json: parsed.json,
        stdout,
        stderr,
    };

    match parsed.command {
        CliCommand::Observe {
            key,
            offset,
            limit,
            full,
        } => run_observe(&mut io, kernel, key, offset, limit, full),
        CliCommand::Actions => run_actions(&mut io, kernel, actor),
        CliCommand::Invoke {
            action,
            params,
            target,
            expected_revision,
            traceparent,
        } => run_invoke(
            &mut io,
            kernel,
            InvokeOptions {
                actor,
                action,
                params,
                target,
                expected_revision,
                traceparent,
            },
        ),
        CliCommand::Approvals { action } => run_approvals(&mut io, kernel, actor, action),
        CliCommand::Log { action } => run_log(&mut io, kernel, replay_fn, action),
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

fn run_observe<O: Write, E: Write>(
    io: &mut CliWriter<'_, O, E>,
    kernel: &KernelHandle,
    key: Option<String>,
    offset: usize,
    limit: Option<usize>,
    full: bool,
) -> CliExitCode {
    if let Some(raw_key) = key {
        let parsed_key = match parse_semantic_key(io, "observe", raw_key) {
            Ok(k) => k,
            Err(code) => return code,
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
                io.succeed("observe", serde_json::to_value(&subtree).unwrap(), &msg)
            }
            Err(err) => io.fail_action_error("observe", err),
        }
    } else if full {
        let snap = kernel.snapshot().wait();
        let msg = format!(
            "SemanticTree @ {} ({} nodes)\n",
            snap.revision,
            snap.semantic_tree.len()
        );
        io.succeed(
            "observe",
            serde_json::to_value(&snap.semantic_tree).unwrap(),
            &msg,
        )
    } else {
        let summary = kernel.observe_summary(None).wait();
        let msg = format!(
            "Summary @ {} ({} nodes, {} pending approvals)\n",
            summary.revision, summary.total_nodes, summary.pending_approvals
        );
        io.succeed("observe", serde_json::to_value(&summary).unwrap(), &msg)
    }
}

fn run_actions<O: Write, E: Write>(
    io: &mut CliWriter<'_, O, E>,
    kernel: &KernelHandle,
    actor: Actor,
) -> CliExitCode {
    let actions = kernel.actions(Some(actor)).wait();
    let lines: Vec<String> = actions
        .iter()
        .map(|a| format!("- {} ({:?}): {}", a.name, a.risk, a.description))
        .collect();
    io.succeed(
        "actions",
        serde_json::to_value(&actions).unwrap(),
        &format!("{}\n", lines.join("\n")),
    )
}

fn run_invoke<O: Write, E: Write>(
    io: &mut CliWriter<'_, O, E>,
    kernel: &KernelHandle,
    opts: InvokeOptions,
) -> CliExitCode {
    let parsed_params: Value = match serde_json::from_str(&opts.params) {
        Ok(v) => v,
        Err(err) => {
            return io.fail(
                "invoke",
                EXIT_USAGE_OR_CONTRACT,
                "invalid_json",
                format!("failed to parse --params JSON: {err}"),
                None,
            );
        }
    };

    let all_actions = kernel.actions(None).wait();
    let matched_desc = all_actions.iter().find(|d| d.name == opts.action);
    if let Some(desc) = matched_desc
        && let Err(err) = validate_action_input_params(desc, &parsed_params)
    {
        return io.fail(
            "invoke",
            EXIT_USAGE_OR_CONTRACT,
            "schema_validation_failed",
            err.to_string(),
            None,
        );
    }

    let mut request = ActionRequest::new(opts.actor, opts.action, parsed_params);
    if let Some(raw_target) = opts.target {
        match parse_semantic_key(io, "invoke", raw_target) {
            Ok(key) => request = request.with_target(key),
            Err(code) => return code,
        }
    }
    if let Some(rev) = opts.expected_revision {
        request = request.with_expected_revision(Revision::new(rev));
    }
    if let Some(tp) = opts.traceparent {
        request = request.with_trace(TraceContext {
            traceparent: Some(tp),
            tracestate: None,
        });
    }

    match kernel.dispatch(request).wait() {
        Ok(DispatchOutcome::Applied(outcome)) => {
            if let Some(desc) = matched_desc
                && let Err(err) = validate_action_output(desc, &outcome.output)
            {
                return io.fail(
                    "invoke",
                    EXIT_INTERNAL,
                    "output_schema_violation",
                    format!(
                        "action `{}` output violated output_schema: {err}",
                        desc.name
                    ),
                    None,
                );
            }
            let msg = format!("Applied @ {}: {}\n", outcome.revision, outcome.output);
            io.succeed(
                "invoke",
                serde_json::to_value(DispatchOutcome::Applied(outcome)).unwrap(),
                &msg,
            )
        }
        Ok(DispatchOutcome::PendingApproval(approval)) => {
            let msg = format!(
                "Pending approval {} ({})\n",
                approval.id, approval.impact_summary
            );
            io.pending(
                "invoke",
                serde_json::to_value(DispatchOutcome::PendingApproval(approval)).unwrap(),
                &msg,
            )
        }
        Err(err) => io.fail_action_error("invoke", err),
    }
}

fn run_approvals<O: Write, E: Write>(
    io: &mut CliWriter<'_, O, E>,
    kernel: &KernelHandle,
    actor: Actor,
    action: ApprovalSubcommand,
) -> CliExitCode {
    let (id, decision, cmd, verb, include_outcome) = match action {
        ApprovalSubcommand::List => {
            let snap = kernel.snapshot().wait();
            let msg = format!("Pending approvals: {}\n", snap.pending_approvals.len());
            return io.succeed(
                "approvals.list",
                serde_json::to_value(&snap.pending_approvals).unwrap(),
                &msg,
            );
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

    match kernel
        .decide_approval(ApprovalId::new(id), actor, decision)
        .wait()
    {
        Ok(res) => {
            let msg = format!("{verb} {}\n", res.approval.id);
            let data = if include_outcome {
                json!({ "approval": res.approval, "outcome": res.outcome })
            } else {
                json!({ "approval": res.approval })
            };
            io.succeed(cmd, data, &msg)
        }
        Err(err) => io.fail_action_error(cmd, err),
    }
}

fn run_log<O: Write, E: Write, F>(
    io: &mut CliWriter<'_, O, E>,
    kernel: &KernelHandle,
    replay_fn: Option<F>,
    action: LogSubcommand,
) -> CliExitCode
where
    F: FnOnce(&str) -> Result<CliReplaySummary, String>,
{
    match action {
        LogSubcommand::Export => match kernel.export_action_log_ndjson().wait() {
            Ok(ndjson) => {
                let entries = kernel.action_log().wait();
                let data = json!({ "ndjson": ndjson, "count": entries.len() });
                io.succeed("log.export", data, &format!("{ndjson}\n"))
            }
            Err(err) => io.fail("log.export", EXIT_INTERNAL, "export_failed", err, None),
        },
        LogSubcommand::Replay { ndjson } => {
            let raw = match ndjson.strip_prefix('@') {
                Some(path) => match std::fs::read_to_string(path) {
                    Ok(content) => content,
                    Err(err) => {
                        return io.fail(
                            "log.replay",
                            EXIT_USAGE_OR_CONTRACT,
                            "read_failed",
                            format!("failed to read `{path}`: {err}"),
                            None,
                        );
                    }
                },
                None => ndjson,
            };
            let Some(replayer) = replay_fn else {
                return io.fail(
                    "log.replay",
                    EXIT_INTERNAL,
                    "replay_unavailable",
                    "no replay handler configured".to_string(),
                    None,
                );
            };
            match replayer(&raw) {
                Ok(summary) => {
                    let msg = format!(
                        "Replayed {} entries -> {} ({} nodes)\n",
                        summary.replayed_entries, summary.revision, summary.total_nodes
                    );
                    io.succeed("log.replay", serde_json::to_value(&summary).unwrap(), &msg)
                }
                Err(err) => io.fail("log.replay", EXIT_INTERNAL, "replay_failed", err, None),
            }
        }
    }
}
