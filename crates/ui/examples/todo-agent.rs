//! 无头 Agent-Native Todo 示例入口：
//! - `--mcp-stdio`：以标准 JSON-RPC 2.0 / MCP (`2025-03-26`) 服务端接入任意外部 AI Agent 宿主；
//! - `--terminal`：启动附着于同一 `AgentKernel` 的终端协同界面（支持外部变更异步唤醒）；
//! - `--gpu`：启动附着于同一 `AgentKernel` 的桌面 GPU 窗口（支持 `EventLoopProxy` 外部唤醒）；
//! - 其他参数：按标准化无头 CLI（支持 `--json` 与标准退出码）单次执行并返回。

use std::env;
use std::io;
use std::process::ExitCode;
use std::sync::mpsc;

use ironside_core::agent::Actor;
use ironside_kernel::{
    AgentKernel, KernelHandle, parse_action_log_ndjson, replay_action_log_ndjson,
};
use ironside_protocol::cli::{CliReplaySummary, execute_cli};
use ironside_protocol::mcp::{McpServerAdapter, serve_stdio};
use ironside_ui::todo_app::{TodoKernelApp, todo_default_kernel_config, todo_view_overrides};
use ironside_ui::{KernelSurface, SemanticRenderMetrics, TerminalHost, WindowConfig, WinitHost};

fn main() -> ExitCode {
    let args: Vec<String> = env::args().collect();
    let kernel = AgentKernel::mount_with_config(
        TodoKernelApp::with_sample_items(),
        todo_default_kernel_config(),
    )
    .expect("mount TodoKernelApp");
    let handle = KernelHandle::spawn(kernel);

    if args.get(1).map(String::as_str) == Some("--mcp-stdio") {
        let mut adapter = McpServerAdapter::new(handle, Actor::agent("mcp-stdio-client"));
        return match serve_stdio(&mut adapter) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("MCP stdio server error: {err}");
                ExitCode::FAILURE
            }
        };
    }

    if args.get(1).map(String::as_str) == Some("--terminal") {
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
        return match TerminalHost::run_with_wakeup(surface, rx, move || sync.sync_if_dirty()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("Terminal host error: {err}");
                ExitCode::FAILURE
            }
        };
    }

    if args.get(1).map(String::as_str) == Some("--gpu") {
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
        return match WinitHost::run_with_kernel_sync(config, surface, sync) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("Desktop GPU host error: {err}");
                ExitCode::FAILURE
            }
        };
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
