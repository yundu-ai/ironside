//! 遵循 POSIX/GNU 与 clig.dev 约定的无头 CLI 协议适配器（含 `--json` Schema 契约与标准退出码）。

mod args;
mod output;
mod runner;

pub use args::{ApprovalSubcommand, CliArgs, CliCommand, LogSubcommand};
pub use output::{
    CliErrorBody, CliExitCode, CliJsonEnvelope, CliReplaySummary, EXIT_APPROVAL_PENDING,
    EXIT_CONFLICT, EXIT_INTERNAL, EXIT_OK, EXIT_PERMISSION_DENIED, EXIT_USAGE_OR_CONTRACT,
    cli_envelope_schema,
};
pub use runner::execute_cli;
