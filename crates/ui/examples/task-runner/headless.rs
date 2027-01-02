//! Headless batch execution (`--run-batch`), Terminal TUI, MCP stdio, and CLI modes for `task-runner`.

use std::io;
use std::process::ExitCode;
use std::sync::mpsc;

use ironside_core::agent::Actor;
use ironside_core::rich_text::TextSpan;
use ironside_core::semantic::SemanticKey;
use ironside_core::style::{Border, BorderSides, BorderStyle, Color};
use ironside_kernel::{KernelHandle, parse_action_log_ndjson, replay_action_log_ndjson};
use ironside_protocol::cli::{CliReplaySummary, execute_cli};
use ironside_protocol::mcp::{McpServerAdapter, serve_stdio};
use ironside_ui::{
    KernelSurface, SemanticRenderMetrics, TerminalHost, TerminalHostConfig, ViewOverrideRegistry,
    rsx,
};

use crate::kernel_app::{TaskRunnerKernelApp, runner_default_kernel_config};
use crate::recipe::JobSpec;
use crate::runner::{JobStatus, run_batch_blocking};

pub fn run_batch_cli(jobs: Vec<JobSpec>, max_concurrency: usize) -> ExitCode {
    let runnable: Vec<JobSpec> = jobs.into_iter().filter(|j| j.enabled).collect();
    let summaries = run_batch_blocking(runnable, max_concurrency);
    let any_failed = summaries.iter().any(|s| s.status == JobStatus::Failed);
    let payload = serde_json::json!({
        "max_concurrency": max_concurrency,
        "total": summaries.len(),
        "succeeded": summaries.iter().filter(|s| s.status == JobStatus::Succeeded).count(),
        "failed": summaries.iter().filter(|s| s.status == JobStatus::Failed).count(),
        "jobs": summaries,
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string())
    );
    if any_failed {
        ExitCode::FAILURE
    } else {
        ExitCode::SUCCESS
    }
}

pub fn run_mcp_stdio(handle: KernelHandle) -> ExitCode {
    let mut adapter = McpServerAdapter::new(handle, Actor::agent("mcp-task-runner"));
    match serve_stdio(&mut adapter) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("MCP stdio error: {err}");
            ExitCode::FAILURE
        }
    }
}

fn terminal_view_overrides() -> ViewOverrideRegistry {
    let mut reg = ViewOverrideRegistry::new();
    reg.register(
        SemanticKey::new("runner/header").expect("valid key"),
        |node, ctx| {
            let snap = ctx.snapshot();
            let mut spans = vec![
                TextSpan::plain("▶ TASK RUNNER ")
                    .bold()
                    .color(Color::rgb(110, 224, 155)),
            ];
            for child_id in &node.children {
                if let Some(child) = snap.semantic_tree.get(*child_id) {
                    let val = child.value.as_deref().unwrap_or("");
                    if !val.is_empty() {
                        spans.push(
                            TextSpan::plain(" · ")
                                .dim()
                                .color(Color::rgb(120, 134, 158)),
                        );
                        spans.push(TextSpan::plain(val).color(Color::rgb(228, 236, 248)));
                    }
                }
            }
            spans.push(
                TextSpan::plain("  [Tab 焦点 · Enter 执行 · Ctrl+C 退出]")
                    .dim()
                    .color(Color::rgb(140, 152, 174)),
            );
            let left_border = BorderSides {
                left: Some(Border {
                    width: 0.5,
                    color: Color::rgb(110, 224, 155),
                    style: BorderStyle::Solid,
                }),
                ..BorderSides::default()
            };
            rsx! {
                <Container
                    px={1}
                    bg={Color::rgb(20, 34, 28)}
                    border_sides={left_border}
                    h={1}
                >
                    <RichText value={spans} color={Color::rgb(228, 236, 248)} h={1} />
                </Container>
            }
        },
    );
    reg
}

pub fn run_terminal(handle: KernelHandle) -> ExitCode {
    let (surface, sync) = KernelSurface::attach(
        handle,
        Actor::human("local-user").with_session("terminal"),
        SemanticRenderMetrics::terminal(),
        terminal_view_overrides(),
    );
    let (tx, rx) = mpsc::channel();
    let _sub = sync.bind_wakeup(move |_| {
        let _ = tx.send(());
    });
    match TerminalHost::run_with_wakeup_and_config(
        surface,
        rx,
        move || sync.sync_if_dirty(),
        TerminalHostConfig::default(),
    ) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("Terminal host error: {err}");
            ExitCode::FAILURE
        }
    }
}

pub fn run_cli(
    cli_args: &[String],
    handle: &KernelHandle,
    workspace: String,
    jobs: Vec<JobSpec>,
    max_concurrency: usize,
) -> ExitCode {
    let mut stdout = io::stdout();
    let mut stderr = io::stderr();
    let replay_fn = move |ndjson: &str| -> Result<CliReplaySummary, String> {
        let count = parse_action_log_ndjson(ndjson)?.len();
        let replayed = replay_action_log_ndjson(
            TaskRunnerKernelApp::new(workspace.clone(), jobs.clone(), max_concurrency),
            runner_default_kernel_config(),
            ndjson,
        )?;
        Ok(CliReplaySummary {
            revision: replayed.revision(),
            total_nodes: replayed.semantic_tree().len(),
            replayed_entries: count,
        })
    };
    let exit = execute_cli(cli_args, handle, Some(replay_fn), &mut stdout, &mut stderr);
    ExitCode::from(exit.code())
}
