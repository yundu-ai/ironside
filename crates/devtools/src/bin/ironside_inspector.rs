//! `ironside-inspector`: CLI, TUI, and MCP `2026-07-28` stdio debugger for Ironside Debug Mode
//! applications (ADR-0019).

use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Parser, Subcommand};
use ironside_devtools::cli_commands::{
    cmd_attach, cmd_doctor, cmd_inspect_snapshot, cmd_list, cmd_mcp_stdio, cmd_trace_export,
    cmd_trace_summary, load_tui_data,
};
use ironside_devtools::{InspectorApp, render_inspector_headless};
#[cfg(not(target_arch = "wasm32"))]
use ironside_render_terminal::TerminalHost;

#[derive(Debug, Parser)]
#[command(
    name = "ironside-inspector",
    version,
    about = "Inspect Debug Mode Ironside apps, run TreeDoctor/FrameAnalyzer, export Perfetto traces, and serve MCP 2026-07-28 over stdio"
)]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Lists discovered Debug Mode applications from the local discovery registry.
    List {
        /// Optional discovery directory (defaults to `$TMPDIR/ironside-devtools`).
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Prune stale entries whose PID is no longer alive before listing.
        #[arg(long)]
        prune: bool,
    },
    /// Attaches read-only to a running Debug Mode application via its local endpoint.
    Attach {
        /// Target PID (defaults to the first live discovered Debug Mode app).
        #[arg(long)]
        pid: Option<u32>,
        /// Optional discovery directory (defaults to `$TMPDIR/ironside-devtools`).
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Print raw captured events instead of the layer summary (shorthand for `--mode events`).
        #[arg(long)]
        events: bool,
        /// Inspection mode (`summary`, `events`, `frames`, `doctor`, `tree`, or `explain-frame`).
        #[arg(long, default_value = "summary")]
        mode: String,
        /// Frame ID to explain when `--mode explain-frame` is selected.
        #[arg(long)]
        frame: Option<u64>,
    },
    /// Runs `TreeDoctor` on an offline `UiDebugSnapshot` JSON or `FrameAnalyzer` on a trace file.
    Doctor {
        /// Path to an offline `UiDebugSnapshot` JSON file or `.ironside-trace` NDJSON file.
        input: PathBuf,
        /// Emit machine-readable JSON output instead of a human-readable summary table.
        #[arg(long)]
        json: bool,
    },
    /// Serves the read-only MCP `2026-07-28` + JSON-RPC 2.0 Inspector protocol over stdio.
    McpStdio {
        /// Target PID to proxy live requests to (defaults to first discovered app if no offline files are passed).
        #[arg(long)]
        pid: Option<u32>,
        /// Optional discovery directory (defaults to `$TMPDIR/ironside-devtools`).
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Optional offline `.ironside-trace` NDJSON file to serve when not proxying a live PID.
        #[arg(long)]
        trace: Option<PathBuf>,
        /// Optional offline `UiDebugSnapshot` JSON file to serve when not proxying a live PID.
        #[arg(long)]
        snapshot: Option<PathBuf>,
    },
    /// Converts an `.ironside-trace` NDJSON file into Perfetto / Chrome Trace Event JSON.
    TraceExport {
        /// Path to the input `.ironside-trace` NDJSON file.
        input: PathBuf,
        /// Path to the output `.perfetto.json` Chrome Trace file.
        output: PathBuf,
    },
    /// Prints a per-layer event count and total duration summary table for a trace file.
    TraceSummary {
        /// Path to the input `.ironside-trace` NDJSON file.
        input: PathBuf,
    },
    /// Inspects ActionLog entries up to an optional target Revision.
    InspectSnapshot {
        /// Path to an ActionLog NDJSON file.
        action_log: PathBuf,
        /// Maximum Revision to include (defaults to the highest revision in the log).
        #[arg(long)]
        revision: Option<u64>,
    },
    /// Launches the Ironside TUI Inspector built with `ironside-widget` and `TerminalRenderer`.
    Tui {
        /// Optional discovery directory (defaults to `$TMPDIR/ironside-devtools`).
        #[arg(long)]
        dir: Option<PathBuf>,
        /// Optional `.ironside-trace` NDJSON file to load into Console & Performance tabs.
        #[arg(long)]
        trace: Option<PathBuf>,
        /// Optional ActionLog NDJSON file to load into the Actions tab.
        #[arg(long)]
        action_log: Option<PathBuf>,
        /// Initial tab (`elements`, `console`, `performance`, or `actions`).
        #[arg(long, default_value = "elements")]
        tab: String,
        /// Render a single frame to stdout without attaching a TTY (for scripts and CI).
        #[arg(long)]
        headless_render: bool,
        /// Terminal width in columns for `--headless-render`.
        #[arg(long, default_value_t = 180)]
        cols: u16,
        /// Terminal height in rows for `--headless-render`.
        #[arg(long, default_value_t = 70)]
        rows: u16,
    },
}

fn cmd_tui(
    dir: Option<PathBuf>,
    trace: Option<PathBuf>,
    action_log: Option<PathBuf>,
    tab: String,
    headless_render: bool,
    cols: u16,
    rows: u16,
) -> Result<(), String> {
    let data = load_tui_data(dir, trace, action_log)?;
    if headless_render {
        let frame = render_inspector_headless(data, &tab, cols, rows);
        println!("{frame}");
        return Ok(());
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        let app = InspectorApp::new(data).with_active_tab(tab);
        TerminalHost::run(app).map_err(|err| format!("terminal host error: {err}"))
    }
    #[cfg(target_arch = "wasm32")]
    {
        Err("interactive TTY mode is unavailable on wasm32; pass --headless-render".to_string())
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command {
        Commands::List { dir, prune } => cmd_list(dir, prune),
        Commands::Attach {
            pid,
            dir,
            events,
            mode,
            frame,
        } => cmd_attach(pid, dir, events, &mode, frame),
        Commands::Doctor { input, json } => cmd_doctor(&input, json),
        Commands::McpStdio {
            pid,
            dir,
            trace,
            snapshot,
        } => cmd_mcp_stdio(pid, dir, trace, snapshot),
        Commands::TraceExport { input, output } => cmd_trace_export(&input, &output),
        Commands::TraceSummary { input } => cmd_trace_summary(&input),
        Commands::InspectSnapshot {
            action_log,
            revision,
        } => cmd_inspect_snapshot(&action_log, revision),
        Commands::Tui {
            dir,
            trace,
            action_log,
            tab,
            headless_render,
            cols,
            rows,
        } => cmd_tui(dir, trace, action_log, tab, headless_render, cols, rows),
    };

    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("ironside-inspector error: {err}");
            ExitCode::FAILURE
        }
    }
}
