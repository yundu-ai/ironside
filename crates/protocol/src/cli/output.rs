use std::io::Write;

use ironside_core::agent::{ActionError, Revision};
use schemars::{JsonSchema, schema_for};
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Deterministic CLI exit code contract (`0` ok, `1` internal, `2` usage/contract, `3` permission denied, `4` conflict, `5` approval pending).
pub const EXIT_OK: u8 = 0;
pub const EXIT_INTERNAL: u8 = 1;
pub const EXIT_USAGE_OR_CONTRACT: u8 = 2;
pub const EXIT_PERMISSION_DENIED: u8 = 3;
pub const EXIT_CONFLICT: u8 = 4;
pub const EXIT_APPROVAL_PENDING: u8 = 5;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CliExitCode(pub u8);

impl CliExitCode {
    pub const fn code(self) -> u8 {
        self.0
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CliReplaySummary {
    pub revision: Revision,
    pub total_nodes: usize,
    pub replayed_entries: usize,
}

/// Machine-readable `stdout` envelope emitted under `--json` (single source of truth for its JSON Schema Draft 2020-12 contract).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CliJsonEnvelope {
    pub ok: bool,
    pub exit_code: u8,
    pub command: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<CliErrorBody>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub struct CliErrorBody {
    pub code: String,
    pub message: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub details: Option<Value>,
}

pub fn cli_envelope_schema() -> Value {
    serde_json::to_value(schema_for!(CliJsonEnvelope))
        .expect("CliJsonEnvelope schema serializes to JSON")
}

pub(super) struct CliWriter<'a, O: Write, E: Write> {
    pub as_json: bool,
    pub stdout: &'a mut O,
    pub stderr: &'a mut E,
}

impl<O: Write, E: Write> CliWriter<'_, O, E> {
    pub(super) fn succeed(
        &mut self,
        command: &str,
        data: Value,
        human_output: &str,
    ) -> CliExitCode {
        if self.as_json {
            let env = CliJsonEnvelope {
                ok: true,
                exit_code: EXIT_OK,
                command: command.to_string(),
                data: Some(data),
                error: None,
            };
            let _ = writeln!(self.stdout, "{}", serde_json::to_string(&env).unwrap());
        } else {
            let _ = write!(self.stdout, "{human_output}");
            let _ = writeln!(self.stderr, "[ironside] command `{command}` completed");
        }
        CliExitCode(EXIT_OK)
    }

    pub(super) fn pending(&mut self, command: &str, data: Value, human_msg: &str) -> CliExitCode {
        let _ = write!(self.stderr, "{human_msg}");
        if self.as_json {
            let env = CliJsonEnvelope {
                ok: true,
                exit_code: EXIT_APPROVAL_PENDING,
                command: command.to_string(),
                data: Some(data),
                error: None,
            };
            let _ = writeln!(self.stdout, "{}", serde_json::to_string(&env).unwrap());
        } else {
            let _ = write!(self.stdout, "{human_msg}");
        }
        CliExitCode(EXIT_APPROVAL_PENDING)
    }

    pub(super) fn fail(
        &mut self,
        command: &str,
        exit_code: u8,
        code: &str,
        message: String,
        details: Option<Value>,
    ) -> CliExitCode {
        let _ = writeln!(self.stderr, "[error:{code}] {message}");
        if self.as_json {
            emit_json_error(self.stdout, command, exit_code, code, message, details);
        }
        CliExitCode(exit_code)
    }

    pub(super) fn fail_action_error(&mut self, command: &str, err: ActionError) -> CliExitCode {
        let (exit_code, code) = match &err {
            ActionError::UnknownAction { .. }
            | ActionError::InvalidParams { .. }
            | ActionError::TargetNotFound { .. } => (EXIT_USAGE_OR_CONTRACT, "invalid_request"),
            ActionError::PermissionDenied { .. } => (EXIT_PERMISSION_DENIED, "permission_denied"),
            ActionError::RevisionConflict { .. }
            | ActionError::LeaseConflict { .. }
            | ActionError::ApprovalStale { .. } => (EXIT_CONFLICT, "conflict"),
            ActionError::ApprovalNotFound { .. } | ActionError::ApprovalNotPending { .. } => {
                (EXIT_USAGE_OR_CONTRACT, "approval_error")
            }
            ActionError::ExecutionFailed { .. }
            | ActionError::InvalidSemanticTree { .. }
            | ActionError::StorageFailed { .. } => (EXIT_INTERNAL, "internal_error"),
        };
        let details = serde_json::to_value(&err).ok();
        self.fail(command, exit_code, code, err.to_string(), details)
    }
}

pub(super) fn emit_json_error(
    stdout: &mut impl Write,
    command: &str,
    exit_code: u8,
    code: &str,
    message: String,
    details: Option<Value>,
) {
    let env = CliJsonEnvelope {
        ok: false,
        exit_code,
        command: command.to_string(),
        data: None,
        error: Some(CliErrorBody {
            code: code.to_string(),
            message,
            details,
        }),
    };
    let _ = writeln!(stdout, "{}", serde_json::to_string(&env).unwrap());
}
