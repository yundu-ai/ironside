//! Task Runner — Multi-concurrency real local subprocess pipeline orchestrator and streaming log
//! workbench built on Ironside (multi-window GPU + Terminal TUI + Headless Batch + MCP/CLI).
//!
//! Run modes:
//! - default: Multi-window GPU workbench (`--dir <path>`, `--concurrency <1..8>`, `--recipe <file>`)
//! - `--run-batch`: Executes all enabled jobs with real bounded parallelism and prints JSON report
//! - `--terminal`: Terminal TUI surface attached to the same `AgentKernel`
//! - `--mcp-stdio`: Standard MCP (`2025-03-26`) JSON-RPC 2.0 server over stdio
//! - `--json observe` / `--json actions` / `--json act ...`: Standard headless CLI

mod desktop;
mod headless;
mod kernel_app;
mod recipe;
mod runner;
mod state;
mod theme;
mod view;

#[cfg(test)]
mod tests;

use std::env;
use std::fs;
use std::path::PathBuf;
use std::process::ExitCode;

use ironside_kernel::{AgentKernel, KernelHandle};

use kernel_app::{TaskRunnerKernelApp, runner_default_kernel_config};
use recipe::{PipelineRecipe, discover_project_jobs};

#[derive(Default)]
struct CliOpts {
    dir: Option<PathBuf>,
    recipe: Option<PathBuf>,
    concurrency: Option<usize>,
    run_batch: bool,
    terminal: bool,
    mcp_stdio: bool,
    pass_through: Vec<String>,
}

fn parse_args(args: &[String]) -> Result<CliOpts, String> {
    let mut opts = CliOpts::default();
    opts.pass_through.push(
        args.first()
            .cloned()
            .unwrap_or_else(|| "task-runner".into()),
    );
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--dir" => {
                let v = args
                    .get(i + 1)
                    .ok_or_else(|| "--dir requires a directory path".to_string())?;
                opts.dir = Some(PathBuf::from(v));
                i += 1;
            }
            "--recipe" => {
                let v = args
                    .get(i + 1)
                    .ok_or_else(|| "--recipe requires a JSON file path".to_string())?;
                opts.recipe = Some(PathBuf::from(v));
                i += 1;
            }
            "--concurrency" => {
                let v = args
                    .get(i + 1)
                    .ok_or_else(|| "--concurrency requires an integer (1-8)".to_string())?;
                let n: usize = v
                    .parse()
                    .map_err(|_| format!("invalid --concurrency `{v}`"))?;
                opts.concurrency = Some(n.clamp(1, 8));
                i += 1;
            }
            "--run-batch" => opts.run_batch = true,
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

    let workspace = opts
        .dir
        .unwrap_or_else(|| env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let (jobs, default_conc) = if let Some(recipe_path) = opts.recipe {
        match fs::read_to_string(&recipe_path)
            .map_err(|e| e.to_string())
            .and_then(|raw| PipelineRecipe::from_json(&raw))
        {
            Ok(r) => (r.jobs, r.max_concurrency.clamp(1, 8)),
            Err(err) => {
                eprintln!("Failed to load recipe `{}`: {err}", recipe_path.display());
                return ExitCode::FAILURE;
            }
        }
    } else {
        (discover_project_jobs(&workspace), 3)
    };
    let max_concurrency = opts.concurrency.unwrap_or(default_conc);

    if opts.run_batch {
        return headless::run_batch_cli(jobs, max_concurrency);
    }

    let ws_str = workspace.display().to_string();
    let kernel = AgentKernel::mount_with_config(
        TaskRunnerKernelApp::new(ws_str.clone(), jobs.clone(), max_concurrency),
        runner_default_kernel_config(),
    )
    .expect("mount TaskRunnerKernelApp");
    let handle = KernelHandle::spawn(kernel);

    if opts.mcp_stdio {
        return headless::run_mcp_stdio(handle);
    }
    if opts.pass_through.len() > 1 {
        return headless::run_cli(&opts.pass_through, &handle, ws_str, jobs, max_concurrency);
    }
    if opts.terminal {
        return headless::run_terminal(handle);
    }
    desktop::run(workspace, jobs, max_concurrency, handle)
}
