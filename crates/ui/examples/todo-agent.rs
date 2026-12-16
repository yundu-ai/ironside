//! Agent-native Todo example entry point:
//! - `--mcp-stdio`: serves JSON-RPC 2.0 / MCP (`2025-03-26`) over stdio.
//! - `--terminal`: launches a terminal surface attached to the same `AgentKernel`.
//! - `--gpu`: launches a desktop GPU window with `EventLoopProxy` external wakeups.
//! - `--http <addr>` (requires `--features http`): mounts the HTTP/OpenAPI/SSE remote gateway,
//!   either standalone headless or co-hosted with `--terminal` / `--gpu` on the same `KernelHandle`.
//! - Any other arguments: runs a single headless CLI command (`--json` supported).

use std::env;
use std::io;
use std::process::ExitCode;
use std::sync::mpsc;

use ironside_core::agent::{ActionRisk, Actor, ActorKind, ActorSelector, CapabilityRule};
use ironside_kernel::{
    AgentKernel, KernelConfig, KernelHandle, parse_action_log_ndjson, replay_action_log_ndjson,
};
use ironside_protocol::cli::{CliReplaySummary, execute_cli};
use ironside_protocol::mcp::{McpServerAdapter, serve_stdio};
use ironside_ui::todo_app::{TodoKernelApp, todo_default_kernel_config, todo_view_overrides};
use ironside_ui::{KernelSurface, SemanticRenderMetrics, TerminalHost, WindowConfig, WinitHost};

#[derive(Default)]
struct ParsedModes {
    mcp_stdio: bool,
    terminal: bool,
    gpu: bool,
    http_addr: Option<String>,
    http_token: Option<String>,
    has_other_args: bool,
}

fn parse_mode_args(args: &[String]) -> Result<ParsedModes, String> {
    let mut modes = ParsedModes::default();
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "--mcp-stdio" => modes.mcp_stdio = true,
            "--terminal" => modes.terminal = true,
            "--gpu" => modes.gpu = true,
            "--http" => {
                let addr = args.get(i + 1).ok_or_else(|| {
                    "--http requires a listen address (e.g. 127.0.0.1:8080)".to_string()
                })?;
                modes.http_addr = Some(addr.clone());
                i += 1;
            }
            "--http-token" => {
                let tok = args
                    .get(i + 1)
                    .ok_or_else(|| "--http-token requires a non-empty Bearer token".to_string())?;
                modes.http_token = Some(tok.clone());
                i += 1;
            }
            _ => modes.has_other_args = true,
        }
        i += 1;
    }
    Ok(modes)
}

fn build_kernel_config(enable_http_agent_caps: bool) -> KernelConfig {
    let mut config = todo_default_kernel_config();
    if enable_http_agent_caps {
        let agent = ActorSelector::Kind {
            kind: ActorKind::Agent,
        };
        for cap in [
            "semantic.observe",
            "semantic.subscribe",
            "approval.read",
            "action_log.export",
        ] {
            config.policy.add_rule(
                CapabilityRule::allow(agent.clone())
                    .with_action_pattern(cap)
                    .with_max_risk(ActionRisk::Read),
            );
        }
    }
    config
}

#[cfg(feature = "http")]
fn start_http_gateway(
    raw_addr: &str,
    cli_token: Option<&str>,
    handle: KernelHandle,
) -> Result<ironside_protocol::http::HttpServerHandle, String> {
    use std::net::SocketAddr;

    use ironside_protocol::http::{HttpGatewayConfig, HttpServerHandle, StaticTokenAuthenticator};

    let addr: SocketAddr = raw_addr
        .parse()
        .map_err(|err| format!("invalid --http listen address `{raw_addr}`: {err}"))?;

    let env_agent_token = env::var("IRONSIDE_HTTP_TOKEN")
        .ok()
        .filter(|s| !s.is_empty());
    let env_human_token = env::var("IRONSIDE_HTTP_HUMAN_TOKEN")
        .ok()
        .filter(|s| !s.is_empty());
    let explicit_token = cli_token
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .or(env_agent_token);

    let mut auth = StaticTokenAuthenticator::new();
    if let Some(agent_tok) = explicit_token {
        auth = auth.with_token(agent_tok, Actor::agent("http-agent").with_session("http"));
        if let Some(human_tok) = env_human_token {
            auth = auth.with_token(human_tok, Actor::human("http-human").with_session("http"));
        }
    } else if !addr.ip().is_loopback() {
        return Err(format!(
            "refusing to bind non-loopback address `{addr}` without --http-token or IRONSIDE_HTTP_TOKEN"
        ));
    } else {
        let pid = std::process::id();
        let demo_agent = format!("ironside-demo-agent-{pid}");
        let demo_human = format!("ironside-demo-human-{pid}");
        eprintln!("Ironside HTTP gateway demo tokens (loopback only):");
        eprintln!("  Agent (Default-Deny scoped): Authorization: Bearer {demo_agent}");
        eprintln!("  Human (Approver):            Authorization: Bearer {demo_human}");
        auth = auth
            .with_token(
                demo_agent,
                Actor::agent("http-demo-agent").with_session("http"),
            )
            .with_token(
                demo_human,
                Actor::human("http-demo-human").with_session("http"),
            );
    }

    let config = HttpGatewayConfig::new().with_authenticator(auth);
    let server =
        HttpServerHandle::spawn_background(addr, handle, config).map_err(|err| err.to_string())?;
    eprintln!(
        "Ironside HTTP/SSE gateway listening on http://{} (OpenAPI: /openapi.json)",
        server.local_addr()
    );
    Ok(server)
}

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let modes = match parse_mode_args(&args) {
        Ok(m) => m,
        Err(err) => {
            eprintln!("Argument error: {err}");
            return ExitCode::FAILURE;
        }
    };

    if modes.terminal && modes.gpu {
        eprintln!("Cannot combine --terminal and --gpu in the same process");
        return ExitCode::FAILURE;
    }

    #[cfg(not(feature = "http"))]
    if modes.http_addr.is_some() {
        eprintln!(
            "HTTP gateway support is disabled in this build. Recompile with:\n  cargo run -p ironside-ui --features http --example todo-agent -- --http <addr>"
        );
        return ExitCode::FAILURE;
    }

    let kernel = AgentKernel::mount_with_config(
        TodoKernelApp::with_sample_items(),
        build_kernel_config(modes.http_addr.is_some()),
    )
    .expect("mount TodoKernelApp");
    let handle = KernelHandle::spawn(kernel);

    if modes.mcp_stdio && !modes.has_other_args && modes.http_addr.is_none() {
        let mut adapter = McpServerAdapter::new(handle, Actor::agent("mcp-stdio-client"));
        return match serve_stdio(&mut adapter) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("MCP stdio server error: {err}");
                ExitCode::FAILURE
            }
        };
    }

    #[cfg(feature = "http")]
    let http_server = if let Some(ref raw_addr) = modes.http_addr {
        match start_http_gateway(raw_addr, modes.http_token.as_deref(), handle.clone()) {
            Ok(srv) => Some(srv),
            Err(err) => {
                eprintln!("HTTP gateway startup error: {err}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        None
    };

    if modes.terminal {
        let (surface, sync) = KernelSurface::attach(
            handle,
            Actor::human("local-user").with_session("terminal"),
            SemanticRenderMetrics::terminal(),
            todo_view_overrides(),
        );
        let (tx, rx) = mpsc::channel();
        let _sub = sync.bind_wakeup(move |_| {
            let _ = tx.send(());
        });
        let exit = match TerminalHost::run_with_wakeup(surface, rx, move || sync.sync_if_dirty()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("Terminal host error: {err}");
                ExitCode::FAILURE
            }
        };
        #[cfg(feature = "http")]
        if let Some(srv) = http_server {
            let _ = srv.shutdown();
        }
        return exit;
    }

    if modes.gpu {
        let (surface, sync) = KernelSurface::attach(
            handle,
            Actor::human("local-user").with_session("desktop"),
            SemanticRenderMetrics::desktop(),
            todo_view_overrides(),
        );
        let config = WindowConfig {
            title: "Ironside Agent Todo (GPU)".to_string(),
            width: 820,
            height: 560,
            resizable: true,
        };
        let exit = match WinitHost::run_with_kernel_sync(config, surface, sync) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("Desktop GPU host error: {err}");
                ExitCode::FAILURE
            }
        };
        #[cfg(feature = "http")]
        if let Some(srv) = http_server {
            let _ = srv.shutdown();
        }
        return exit;
    }

    #[cfg(feature = "http")]
    if let Some(_srv) = http_server {
        eprintln!("Running headless HTTP gateway (press Ctrl-C to stop)...");
        loop {
            std::thread::park();
        }
    }

    let mut stdout = io::stdout();
    let mut stderr = io::stderr();
    let replay_fn = |ndjson: &str| -> Result<CliReplaySummary, String> {
        let count = parse_action_log_ndjson(ndjson)?.len();
        let replayed = replay_action_log_ndjson(
            TodoKernelApp::with_sample_items(),
            todo_default_kernel_config(),
            ndjson,
        )?;
        Ok(CliReplaySummary {
            revision: replayed.revision(),
            total_nodes: replayed.semantic_tree().len(),
            replayed_entries: count,
        })
    };
    let exit = execute_cli(&args, &handle, Some(replay_fn), &mut stdout, &mut stderr);
    ExitCode::from(exit.code())
}
