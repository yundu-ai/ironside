//! Log Studio — Multi-format real log analyzer, Live Tail monitor, JSON/ActionLog NDJSON tree
//! inspector, and incident postmortem workbench built on Ironside.
//!
//! Run modes:
//! - default: Multi-window GPU workbench (`--file <path>`)
//! - `--stats`: Prints structured JSON severity & source statistics and exits
//! - `--terminal`: Terminal TUI surface attached to the same `AgentKernel`
//! - `--mcp-stdio`: Standard MCP (`2025-03-26`) JSON-RPC 2.0 server over stdio
//! - `--json observe` / `--json actions` / `--json act ...`: Standard headless CLI

mod desktop;
mod headless;
mod kernel_app;
mod parser;
mod state;
mod theme;
mod view;

#[cfg(test)]
mod tests;

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use ironside_kernel::{AgentKernel, KernelHandle};

use kernel_app::{LogStudioKernelApp, studio_default_kernel_config};
use parser::{TailCursor, ensure_live_sample_log};

#[derive(Default)]
struct CliOpts {
    file: Option<PathBuf>,
    stats: bool,
    terminal: bool,
    mcp_stdio: bool,
    pass_through: Vec<String>,
}

fn parse_args(args: &[String]) -> Result<CliOpts, String> {
    let mut opts = CliOpts::default();
    opts.pass_through
        .push(args.first().cloned().unwrap_or_else(|| "log-studio".into()));
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--file" => {
                let v = args
                    .get(i + 1)
                    .ok_or_else(|| "--file requires a log file path".to_string())?;
                opts.file = Some(PathBuf::from(v));
                i += 1;
            }
            "--stats" => opts.stats = true,
            "--terminal" => opts.terminal = true,
            "--mcp-stdio" => opts.mcp_stdio = true,
            other => opts.pass_through.push(other.to_string()),
        }
        i += 1;
    }
    Ok(opts)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let opts = match parse_args(&args) {
        Ok(o) => o,
        Err(err) => {
            eprintln!("Argument error: {err}");
            return ExitCode::FAILURE;
        }
    };

    let path = match opts.file {
        Some(p) => p,
        None => {
            let sample = std::env::temp_dir()
                .join("ironside-examples")
                .join("log-studio-live.ndjson");
            if let Err(err) = ensure_live_sample_log(&sample) {
                eprintln!("{err}");
                return ExitCode::FAILURE;
            }
            sample
        }
    };

    let mut cursor = TailCursor::default();
    let entries = match cursor.read_initial(&path) {
        Ok(e) => e,
        Err(err) => {
            eprintln!("Failed to load `{}`: {err}", path.display());
            return ExitCode::FAILURE;
        }
    };
    let file_label = path.display().to_string();

    if opts.stats {
        return headless::run_stats(&file_label, &entries);
    }

    let kernel = AgentKernel::mount_with_config(
        LogStudioKernelApp::new(file_label.clone(), entries.clone()),
        studio_default_kernel_config(),
    )
    .expect("mount LogStudioKernelApp");
    let handle = KernelHandle::spawn(kernel);

    if opts.mcp_stdio {
        return headless::run_mcp_stdio(handle);
    }
    if opts.pass_through.len() > 1 {
        return headless::run_cli(&opts.pass_through, &handle, file_label, entries);
    }
    if opts.terminal {
        return headless::run_terminal(handle);
    }
    desktop::run(path, entries, cursor, handle)
}
