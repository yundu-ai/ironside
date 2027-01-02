use std::io::Write;

use clap::Parser;
use ironside_core::agent::{ApprovalId, TraceContext};
use ironside_kernel::KernelHandle;

use crate::telemetry::{
    CliCommandFinish, CliCommandStart, NoopProtocolTelemetry, ProtocolKind, ProtocolTelemetry,
    normalize_incoming_trace,
};

use super::args::{ApprovalSubcommand, CliArgs, CliCommand, LogSubcommand};
use super::commands::{
    InvokeOptions, run_actions, run_approvals, run_doctor, run_invoke, run_log, run_observe,
};
use super::output::{
    CliExitCode, CliReplaySummary, CliWriter, EXIT_INTERNAL, EXIT_OK, EXIT_USAGE_OR_CONTRACT,
    emit_json_error,
};

/// Executes a headless CLI invocation, separating structured/primary data on `stdout` from diagnostics and human-readable errors on `stderr`.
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
    execute_cli_with_telemetry(
        argv,
        kernel,
        replay_fn,
        &NoopProtocolTelemetry,
        stdout,
        stderr,
    )
}

/// Executes a headless CLI invocation with a custom [`ProtocolTelemetry`] observer.
pub fn execute_cli_with_telemetry<I, T, F>(
    argv: I,
    kernel: &KernelHandle,
    replay_fn: Option<F>,
    telemetry: &dyn ProtocolTelemetry,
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
    let raw_trace = if parsed.traceparent.is_some() || parsed.tracestate.is_some() {
        Some(TraceContext {
            traceparent: parsed.traceparent.clone(),
            tracestate: parsed.tracestate.clone(),
        })
    } else {
        None
    };
    let incoming = normalize_incoming_trace(ProtocolKind::Cli, raw_trace, telemetry);
    let (cmd_name, action_name, initial_approval_id) = command_meta(&parsed.command);

    let token = telemetry.start_cli_command(&CliCommandStart {
        command: cmd_name,
        json_mode: parsed.json,
        actor: &actor,
        action: action_name,
        approval_id: initial_approval_id,
        parent_trace: incoming.normalized.as_ref(),
        parsed_parent: incoming.parsed_parent,
        diagnostics: &incoming.diagnostics,
        had_invalid_traceparent: incoming.had_invalid_traceparent,
    });
    let outbound_trace = incoming.outbound_trace(token.as_ref());

    let mut io = CliWriter {
        as_json: parsed.json,
        stdout,
        stderr,
    };

    let result = match parsed.command {
        CliCommand::Doctor => run_doctor(&mut io, kernel),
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
        } => run_invoke(
            &mut io,
            kernel,
            InvokeOptions {
                actor,
                action,
                params,
                target,
                expected_revision,
                trace: outbound_trace,
            },
        ),
        CliCommand::Approvals { action } => run_approvals(&mut io, kernel, actor, action),
        CliCommand::Log { action } => run_log(&mut io, kernel, replay_fn, action),
    };

    if let Some(tok) = token {
        telemetry.finish_cli_command(
            tok,
            &CliCommandFinish {
                exit_code: result.exit_code.code(),
                action_outcome: result.action_outcome,
                approval_id: result.approval_id.or(initial_approval_id),
                error_type: result.error_type,
                is_internal_error: result.exit_code.code() == EXIT_INTERNAL,
            },
        );
    }

    result.exit_code
}

fn command_meta(cmd: &CliCommand) -> (&'static str, Option<&str>, Option<ApprovalId>) {
    match cmd {
        CliCommand::Doctor => ("doctor", None, None),
        CliCommand::Observe { .. } => ("observe", None, None),
        CliCommand::Actions => ("actions", None, None),
        CliCommand::Invoke { action, .. } => ("invoke", Some(action.as_str()), None),
        CliCommand::Approvals { action } => match action {
            ApprovalSubcommand::List => ("approvals.list", None, None),
            ApprovalSubcommand::Approve { id, .. } => {
                ("approvals.approve", None, Some(ApprovalId::new(*id)))
            }
            ApprovalSubcommand::Reject { id, .. } => {
                ("approvals.reject", None, Some(ApprovalId::new(*id)))
            }
        },
        CliCommand::Log { action } => match action {
            LogSubcommand::Export => ("log.export", None, None),
            LogSubcommand::Replay { .. } => ("log.replay", None, None),
        },
    }
}
