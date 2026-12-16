//! Headless CLI adapter following POSIX/GNU and clig.dev conventions, with `--json` Draft 2020-12 envelopes and deterministic exit codes.

mod args;
mod commands;
mod output;
mod runner;

pub use args::{ApprovalSubcommand, CliArgs, CliCommand, LogSubcommand};
pub use output::{
    CliErrorBody, CliExitCode, CliJsonEnvelope, CliReplaySummary, EXIT_APPROVAL_PENDING,
    EXIT_CONFLICT, EXIT_INTERNAL, EXIT_OK, EXIT_PERMISSION_DENIED, EXIT_USAGE_OR_CONTRACT,
    cli_envelope_schema,
};
pub use runner::{execute_cli, execute_cli_with_telemetry};
