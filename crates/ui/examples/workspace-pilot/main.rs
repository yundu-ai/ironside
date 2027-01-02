//! Workspace Pilot — Flagship Agent-First native desktop workbench, >500-line health auditor,
//! `DockWorkspace` + `StreamingMarkdownView` approval studio, and deterministic replay console.
//!
//! Run modes:
//! - `--gpu` (default): Pure native GPU desktop workbench (`IRONSIDE_HEADLESS=1` auto smoke pass)
//! - `--terminal`: Synchronized Terminal TUI surface attached to the same `AgentKernel`
//! - `--mcp-stdio`: Standard MCP `2026-07-28` JSON-RPC 2.0 server over stdio
//! - `--replay <ndjson>`: Deterministic time-travel replay from NDJSON file (`<path>` / `@<path>` / `-`)
//! - `--http <addr>` (requires `--features http`): HTTP/OpenAPI/SSE gateway co-hosted with UI
//! - `--json observe` / `--json actions` / `--json invoke ...`: Headless CLI contract

mod desktop;
mod headless;
mod kernel_app;
mod plan;
mod scanner;
mod state;
mod theme;
mod view;

#[cfg(test)]
mod tests;

use std::env;
use std::path::PathBuf;
use std::process::ExitCode;

use ironside_core::agent::{ActionRisk, ActorKind, ActorSelector, CapabilityRule};
use ironside_kernel::{AgentKernel, KernelConfig, KernelHandle};

use kernel_app::{WorkspacePilotKernelApp, pilot_default_kernel_config};
use scanner::scan_workspace;
use state::load_saved_max_lines;

#[derive(Default)]
struct CliOpts {
    root: Option<PathBuf>,
    max_lines: Option<usize>,
    gpu: bool,
    terminal: bool,
    mcp_stdio: bool,
    replay: Option<String>,
    http_addr: Option<String>,
    pass_through: Vec<String>,
}

fn parse_args(args: &[String]) -> Result<CliOpts, String> {
    let mut opts = CliOpts::default();
    opts.pass_through.push(
        args.first()
            .cloned()
            .unwrap_or_else(|| "workspace-pilot".to_string()),
    );
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--root" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "--root requires a directory path".to_string())?;
                opts.root = Some(PathBuf::from(val));
                i += 1;
            }
            "--max-lines" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "--max-lines requires an integer".to_string())?;
                let parsed: usize = val
                    .parse()
                    .map_err(|_| format!("invalid --max-lines value `{val}`"))?;
                opts.max_lines = Some(parsed.clamp(50, 5000));
                i += 1;
            }
            "--gpu" => opts.gpu = true,
            "--terminal" => opts.terminal = true,
            "--mcp-stdio" => opts.mcp_stdio = true,
            "--replay" => {
                let val = args.get(i + 1).ok_or_else(|| {
                    "--replay requires an NDJSON path, `-`, or inline JSON".to_string()
                })?;
                opts.replay = Some(val.clone());
                i += 1;
            }
            "--http" => {
                let val = args
                    .get(i + 1)
                    .ok_or_else(|| "--http requires an address like 127.0.0.1:8090".to_string())?;
                opts.http_addr = Some(val.clone());
                i += 1;
            }
            other => opts.pass_through.push(other.to_string()),
        }
        i += 1;
    }
    if opts.gpu && opts.terminal {
        return Err("--gpu and --terminal cannot be combined".to_string());
    }
    Ok(opts)
}

fn build_kernel_config(enable_http: bool) -> KernelConfig {
    let mut cfg = pilot_default_kernel_config();
    if enable_http {
        let agent = ActorSelector::Kind {
            kind: ActorKind::Agent,
        };
        for cap in [
            "semantic.observe",
            "semantic.subscribe",
            "approval.read",
            "action_log.export",
        ] {
            cfg.policy.add_rule(
                CapabilityRule::allow(agent.clone())
                    .with_action_pattern(cap)
                    .with_max_risk(ActionRisk::Read),
            );
        }
    }
    cfg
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

    #[cfg(not(feature = "http"))]
    if opts.http_addr.is_some() {
        eprintln!(
            "HTTP gateway requires `--features http`: cargo run -p ironside-ui --features http --example workspace-pilot -- --http 127.0.0.1:8090"
        );
        return ExitCode::FAILURE;
    }

    let root = opts
        .root
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let max_lines = opts.max_lines.unwrap_or_else(|| load_saved_max_lines(500));
    let snapshot = scan_workspace(&root, false);

    let kernel = AgentKernel::mount_with_config(
        WorkspacePilotKernelApp::new(snapshot.clone(), max_lines),
        build_kernel_config(opts.http_addr.is_some()),
    )
    .expect("mount WorkspacePilotKernelApp");
    let handle = KernelHandle::spawn(kernel);

    if let Some(ref replay_spec) = opts.replay {
        return headless::run_replay(replay_spec, snapshot, max_lines);
    }

    if opts.mcp_stdio {
        return headless::run_mcp_stdio(handle);
    }

    #[cfg(feature = "http")]
    let http_srv = if let Some(ref addr) = opts.http_addr {
        match headless::start_http_gateway(addr, handle.clone()) {
            Ok(srv) => Some(srv),
            Err(err) => {
                eprintln!("HTTP gateway error: {err}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        None
    };

    if opts.pass_through.len() > 1 {
        let exit = headless::run_cli(&opts.pass_through, &handle, snapshot, max_lines);
        #[cfg(feature = "http")]
        if let Some(srv) = http_srv {
            let _ = srv.shutdown();
        }
        return exit;
    }

    if opts.terminal {
        let exit = headless::run_terminal(handle);
        #[cfg(feature = "http")]
        if let Some(srv) = http_srv {
            let _ = srv.shutdown();
        }
        return exit;
    }

    let exit = desktop::run(root, snapshot, max_lines, handle);
    #[cfg(feature = "http")]
    if let Some(srv) = http_srv {
        let _ = srv.shutdown();
    }
    exit
}
