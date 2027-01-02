use std::path::PathBuf;

use clap::{Parser, Subcommand, ValueEnum};

pub use super::hardware_args::{
    HardwareBoardArg, HardwareBridgeTransportArg, HardwareCommand, HardwareDisplayPresetArg,
    HardwareFrameOpArg, HardwareInputKindArg, HardwareTransportArg, HardwareTransportFilterArg,
};

/// Unified human- and AI-Agent-first CLI for Ironside (clig.dev + MCP 2026-07-28).
#[derive(Debug, Clone, Parser)]
#[command(
    name = "is",
    version,
    about = "Ironside CLI — inspect schemas, traces, live Debug Mode apps, and run MCP 2026-07-28",
    long_about = "Unified Rust-first CLI for Ironside.\n\nUse `--json` on any command for machine-readable JSON Schema Draft 2020-12 envelope output on stdout (diagnostics always go to stderr)."
)]
pub struct CliArgs {
    /// Emit machine-readable JSON envelope on stdout (diagnostics always go to stderr).
    #[arg(long, global = true)]
    pub json: bool,

    /// Override the local Debug Mode discovery registry directory (also reads `IRONSIDE_DISCOVERY_DIR`).
    #[arg(long, global = true)]
    pub discovery_dir: Option<PathBuf>,

    #[command(subcommand)]
    pub command: CliCommand,
}

#[derive(Debug, Clone, Subcommand)]
pub enum CliCommand {
    /// Scaffold a new pure-native Ironside project (`minimal`, `desktop-agent`, or `six-platform`).
    New {
        /// Project directory and crate name (valid Rust identifier / kebab-case).
        name: String,
        /// Starter template kind.
        #[arg(long, value_enum, default_value_t = ProjectTemplate::Minimal)]
        template: ProjectTemplate,
        /// Parent directory where `<name>` will be created (defaults to current working directory).
        #[arg(long)]
        dir: Option<PathBuf>,
    },
    /// Check toolchain, protocol versions, core schemas, and local discovery status (works offline).
    Doctor {
        /// Optional native platform target diagnostics (`desktop`, `macos`, `linux`, `windows`, `ios`).
        #[arg(long, value_enum)]
        target: Option<DevTarget>,
    },
    /// Build, sign, install, and run an Ironside app on desktop or iOS in one command.
    Run {
        /// Target native platform.
        #[arg(long, value_enum, default_value_t = DevTarget::Desktop)]
        target: DevTarget,
        /// Optional physical/simulator device identifier (e.g. iPhone UDID).
        #[arg(long)]
        device: Option<String>,
        /// Build in release mode (strips all debug & dev-reload hooks).
        #[arg(long)]
        release: bool,
        /// Print the resolved command plan without executing it.
        #[arg(long)]
        dry_run: bool,
    },
    /// Start honest dev loop: Level 1 <=50ms asset/token/i18n hot reload + Action-Log state-preserving incremental restart (zero JS/Web runtime).
    Dev {
        /// Target native platform.
        #[arg(long, value_enum, default_value_t = DevTarget::Desktop)]
        target: DevTarget,
        /// Optional physical/simulator device identifier.
        #[arg(long)]
        device: Option<String>,
        /// Optional path to persist Action-Log + transient UI dev reload snapshots (set IRONSIDE_DEV_RESET_STATE=1 to cold-reset state on launch).
        #[arg(long)]
        state_file: Option<PathBuf>,
        /// Run a single dry-run plan verification cycle and exit.
        #[arg(long)]
        once: bool,
        /// Start the long-lived LAN `RenderScene` preview relay and print a scannable terminal QR code.
        #[arg(long)]
        qr: bool,
        /// Override the advertised LAN host/IP embedded in the `ironside-dev://` preview URI.
        #[arg(long)]
        host: Option<String>,
        /// TCP port for the preview relay server (`0` auto-assigns an available port).
        #[arg(long, default_value_t = 0)]
        port: u16,
        /// Print wired USB forwarding hints (`iproxy` for iOS / `adb reverse` for Android).
        #[arg(long)]
        usb: bool,
        /// Withdrawn per ADR-0053 (kept hidden solely to emit an explicit fail-loud diagnostic).
        #[arg(long, hide = true)]
        hotpatch: bool,
        /// Cargo package to run in dev mode (defaults to `ironside-ui` when omitted).
        #[arg(long)]
        package: Option<String>,
        /// Cargo binary target to run in dev mode.
        #[arg(long)]
        bin: Option<String>,
        /// Cargo example target to run in dev mode (defaults to `daypulse` when no `--bin` is set).
        #[arg(long)]
        example: Option<String>,
        /// Explicitly allow wildcard `0.0.0.0` binding for the LAN preview relay (disabled by default).
        #[arg(long)]
        allow_wildcard_bind: bool,
        /// Hardware live preview transport (`serial`, `tcp`, or `sim`) when `--target esp32|embedded`.
        #[arg(long, value_enum)]
        transport: Option<HardwareTransportArg>,
        /// Serial baud rate override for hardware live preview (default: 921600).
        #[arg(long)]
        baud: Option<u32>,
        /// Display target preset or `<W>x<H>:<format>` override (e.g. `st7789`, `ssd1306`, `240x320:rgb565`).
        #[arg(long)]
        display: Option<String>,
        /// Directory to watch for source/asset hot-reload changes.
        #[arg(long)]
        watch: Option<PathBuf>,
        /// Start the localhost hot-reloading Web DevTools inspector (7 panels: Elements, Performance, Console/ActionLog, Reactivity, Cache, Storage, Network).
        #[arg(long, alias = "debug")]
        devtools: bool,
        /// Loopback TCP port for the Web DevTools server (`0` auto-assigns an available port).
        #[arg(long, default_value_t = 0)]
        devtools_port: u16,
    },
    /// Discover, inspect, initialize, flash, and interact with embedded MCU hardware preview targets (ADR-0044).
    Hardware {
        #[command(subcommand)]
        action: HardwareCommand,
    },
    /// Package a distributable native bundle via `ironside-xtask` with zero Web DOM & Debug audit.
    Package {
        /// Target native platform.
        #[arg(long, value_enum, default_value_t = DevTarget::Desktop)]
        target: DevTarget,
        /// Print the packaging command plan without executing it.
        #[arg(long)]
        dry_run: bool,
    },
    /// Discover or resolve live Debug Mode Ironside applications.
    Apps {
        #[command(subcommand)]
        action: AppsCommand,
    },
    /// Observe the Semantic Tree of a live Ironside application.
    Observe {
        /// Target Debug Mode application PID.
        #[arg(long)]
        pid: Option<u32>,
        /// Explicit local socket or pipe endpoint path.
        #[arg(long)]
        endpoint: Option<String>,
        /// Optional SemanticKey for a paginated subtree query.
        #[arg(long)]
        key: Option<String>,
        /// Pagination start offset (used with `--key`).
        #[arg(long, default_value_t = 0)]
        offset: usize,
        /// Maximum nodes returned per page (used with `--key`).
        #[arg(long)]
        limit: Option<usize>,
        /// Fetch the full Semantic Tree snapshot instead of the summary.
        #[arg(long)]
        full: bool,
    },
    /// List Actions authorized on a live Ironside application along with their Draft 2020-12 schemas.
    Actions {
        /// Target Debug Mode application PID.
        #[arg(long)]
        pid: Option<u32>,
        /// Explicit local socket or pipe endpoint path.
        #[arg(long)]
        endpoint: Option<String>,
    },
    /// Invoke a typed Action on a live Ironside application.
    Invoke {
        /// Action name (for example, `todo.add`).
        action: String,
        /// JSON object of action parameters.
        #[arg(long, default_value = "{}")]
        params: String,
        /// Optional target node SemanticKey.
        #[arg(long)]
        target: Option<String>,
        /// Optional expected Revision for optimistic concurrency.
        #[arg(long)]
        expected_revision: Option<u64>,
        /// Validate parameters against the target action's inputSchema without mutating state.
        #[arg(long)]
        dry_run: bool,
        /// Target Debug Mode application PID.
        #[arg(long)]
        pid: Option<u32>,
        /// Explicit local socket or pipe endpoint path.
        #[arg(long)]
        endpoint: Option<String>,
    },
    /// Raw JSON-RPC 2.0 / MCP escape hatch against a live endpoint.
    Rpc {
        /// JSON-RPC method name (for example, `server/discover`).
        method: String,
        /// JSON object of method parameters.
        #[arg(long, default_value = "{}")]
        params: String,
        /// Target Debug Mode application PID.
        #[arg(long)]
        pid: Option<u32>,
        /// Explicit local socket or pipe endpoint path.
        #[arg(long)]
        endpoint: Option<String>,
    },
    /// Start the unified Ironside developer MCP 2026-07-28 server (`stdio` or Streamable HTTP).
    Mcp {
        /// Transport mode (`stdio` or `http`).
        #[arg(long, value_enum, default_value_t = McpTransport::Stdio)]
        transport: McpTransport,
        /// Bind address when `--transport http` is used.
        #[arg(long, default_value = "127.0.0.1:7788")]
        bind: String,
        /// Optional default Debug Mode application PID for live-attach tools.
        #[arg(long)]
        pid: Option<u32>,
        /// Optional default local socket/pipe endpoint for live-attach tools.
        #[arg(long)]
        endpoint: Option<String>,
    },
    /// List, export, or validate Ironside core JSON Schema Draft 2020-12 contracts offline.
    Schema {
        #[command(subcommand)]
        action: SchemaCommand,
    },
    /// Summarize `.ironside-trace` NDJSON, export Perfetto JSON, or replay Action Logs read-only.
    Trace {
        #[command(subcommand)]
        action: TraceCommand,
    },
    /// Generate shell completion scripts for `is`.
    Completions {
        /// Target shell.
        #[arg(value_enum)]
        shell: ShellKind,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum ProjectTemplate {
    Minimal,
    #[value(name = "desktop-agent")]
    DesktopAgent,
    #[value(name = "six-platform")]
    SixPlatform,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum DevTarget {
    Desktop,
    Macos,
    Linux,
    Windows,
    Ios,
    Android,
    Harmonyos,
    Esp32,
    Embedded,
}

impl DevTarget {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Desktop => "desktop",
            Self::Macos => "macos",
            Self::Linux => "linux",
            Self::Windows => "windows",
            Self::Ios => "ios",
            Self::Android => "android",
            Self::Harmonyos => "harmonyos",
            Self::Esp32 => "esp32",
            Self::Embedded => "embedded",
        }
    }
}

#[derive(Debug, Clone, Subcommand)]
pub enum AppsCommand {
    /// List discovered live Debug Mode applications.
    List {
        /// Remove stale discovery files whose PIDs are no longer alive.
        #[arg(long)]
        prune: bool,
    },
    /// Resolve an app name substring or PID into a stable discovery entry and endpoint.
    Resolve {
        /// PID or application name substring.
        query: String,
    },
}

#[derive(Debug, Clone, Subcommand)]
pub enum SchemaCommand {
    /// List all exported core JSON Schema Draft 2020-12 names.
    List,
    /// Export a core schema by name to stdout or `--out <file>`.
    Export {
        /// Core schema name (for example, `SemanticTree` or `DispatchOutcome`).
        name: String,
        /// Optional output file path.
        #[arg(long)]
        out: Option<PathBuf>,
    },
    /// Validate a JSON file (or `-` for stdin) against a core schema offline.
    Validate {
        /// Core schema name (for example, `SemanticTree`).
        name: String,
        /// Path to JSON file to validate, or `-` to read from stdin.
        file: String,
    },
}

#[derive(Debug, Clone, Subcommand)]
pub enum TraceCommand {
    /// Print per-layer event counts and durations from a `.ironside-trace` NDJSON file.
    Summary {
        /// Path to `.ironside-trace` NDJSON file.
        file: PathBuf,
    },
    /// Export a `.ironside-trace` NDJSON file to Chrome / Perfetto Trace Event JSON.
    Export {
        /// Input `.ironside-trace` NDJSON file.
        file: PathBuf,
        /// Output Perfetto JSON file path.
        #[arg(long)]
        out: PathBuf,
    },
    /// Inspect an Action Log NDJSON file up to an optional target Revision (read-only).
    Replay {
        /// Path to Action Log NDJSON file.
        file: PathBuf,
        /// Optional maximum Revision to include in the replay summary.
        #[arg(long)]
        revision: Option<u64>,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum McpTransport {
    Stdio,
    Http,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ShellKind {
    Bash,
    Zsh,
    Fish,
    Powershell,
}
