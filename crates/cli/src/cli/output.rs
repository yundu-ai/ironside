use std::io::{IsTerminal, Write};

use ironside_protocol::cli::{CliErrorBody, CliJsonEnvelope, EXIT_OK};
use serde_json::Value;

/// Returns true when ANSI color output should be suppressed per `NO_COLOR`, `CLICOLOR=0`, or non-TTY stdout.
pub fn no_color_enabled() -> bool {
    no_color_enabled_for(
        std::env::var_os("NO_COLOR").is_some_and(|v| !v.is_empty()),
        std::env::var("CLICOLOR").ok().as_deref() == Some("0"),
        std::io::stdout().is_terminal(),
    )
}

fn no_color_enabled_for(no_color: bool, clicolor_zero: bool, is_tty: bool) -> bool {
    no_color || clicolor_zero || !is_tty
}

pub struct IoContext<'a, O: Write, E: Write> {
    pub as_json: bool,
    pub stdout: &'a mut O,
    pub stderr: &'a mut E,
}

impl<'a, O: Write, E: Write> IoContext<'a, O, E> {
    pub fn new(as_json: bool, stdout: &'a mut O, stderr: &'a mut E) -> Self {
        Self {
            as_json,
            stdout,
            stderr,
        }
    }

    pub fn succeed(&mut self, command: &str, data: Value, human: &str) -> u8 {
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
            let _ = write!(self.stdout, "{human}");
        }
        EXIT_OK
    }

    pub fn fail(
        &mut self,
        command: &str,
        exit_code: u8,
        code: &str,
        message: impl Into<String>,
        hint: Option<&str>,
        details: Option<Value>,
    ) -> u8 {
        let message = message.into();
        let _ = writeln!(self.stderr, "error[{code}]: {message}");
        if let Some(h) = hint {
            let _ = writeln!(self.stderr, "hint: {h}");
        }
        if self.as_json {
            emit_json_error(self.stdout, command, exit_code, code, message, details);
        }
        exit_code
    }
}

pub fn emit_json_error(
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

#[cfg(test)]
mod tests {
    use super::no_color_enabled_for;

    #[test]
    fn suppresses_color_for_no_color_clicolor_zero_or_non_tty() {
        assert!(!no_color_enabled_for(false, false, true));
        assert!(no_color_enabled_for(true, false, true));
        assert!(no_color_enabled_for(false, true, true));
        assert!(no_color_enabled_for(false, false, false));
    }
}
