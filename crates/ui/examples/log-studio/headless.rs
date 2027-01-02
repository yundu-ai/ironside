//! Headless `--stats`, Terminal TUI, MCP stdio, and CLI modes for `log-studio`.

use std::io;
use std::process::ExitCode;
use std::sync::mpsc;

use ironside_core::agent::Actor;
use ironside_core::component::WidgetNode;
use ironside_core::rich_text::TextSpan;
use ironside_core::semantic::SemanticKey;
use ironside_core::style::{Border, BorderSides, BorderStyle, Color, FontWeight};
use ironside_kernel::{KernelHandle, parse_action_log_ndjson, replay_action_log_ndjson};
use ironside_protocol::cli::{CliReplaySummary, execute_cli};
use ironside_protocol::mcp::{McpServerAdapter, serve_stdio};
use ironside_ui::{
    KernelSurface, SemanticRenderMetrics, TerminalHost, TerminalHostConfig, ViewOverrideRegistry,
    rsx,
};

use crate::kernel_app::{LogStudioKernelApp, studio_default_kernel_config};
use crate::parser::{ParsedEntry, compute_stats};

pub fn run_stats(file_label: &str, entries: &[ParsedEntry]) -> ExitCode {
    let stats = compute_stats(entries);
    let payload = serde_json::json!({
        "file": file_label,
        "stats": stats,
    });
    println!(
        "{}",
        serde_json::to_string_pretty(&payload).unwrap_or_else(|_| "{}".to_string())
    );
    ExitCode::SUCCESS
}

pub fn run_mcp_stdio(handle: KernelHandle) -> ExitCode {
    let mut adapter = McpServerAdapter::new(handle, Actor::agent("mcp-log-studio"));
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
        SemanticKey::new("logstudio/header").expect("valid key"),
        |node, ctx| {
            let snap = ctx.snapshot();
            let mut spans = vec![
                TextSpan::plain("◈ LOG STUDIO ")
                    .bold()
                    .color(Color::rgb(255, 196, 92)),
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
            let left_border = BorderSides {
                left: Some(Border {
                    width: 0.5,
                    color: Color::rgb(255, 196, 92),
                    style: BorderStyle::Solid,
                }),
                ..BorderSides::default()
            };
            rsx! {
                <Container
                    px={1}
                    bg={Color::rgb(38, 30, 20)}
                    border_sides={left_border}
                    h={1}
                >
                    <RichText value={spans} color={Color::rgb(228, 236, 248)} h={1} />
                </Container>
            }
        },
    );
    reg.register(
        SemanticKey::new("logstudio/actions").expect("valid key"),
        |node, ctx| {
            let snap = ctx.snapshot();
            let items: Vec<WidgetNode> = node
                .children
                .iter()
                .filter_map(|id| snap.semantic_tree.get(*id))
                .map(|child| ctx.render_node(child))
                .collect();
            rsx! {
                <Row justify-between items-center gap={1} h={1}>
                    {items}
                    <Text color={Color::rgb(140, 152, 174)} font_weight={FontWeight::Light}>
                        "Tab 切焦点 · Enter/Space 执行 · Ctrl+C 退出"
                    </Text>
                </Row>
            }
        },
    );
    reg
}

pub fn run_terminal(handle: KernelHandle) -> ExitCode {
    let (surface, sync) = KernelSurface::attach(
        handle,
        Actor::human("local-analyst").with_session("terminal"),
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
    file_label: String,
    entries: Vec<ParsedEntry>,
) -> ExitCode {
    let mut stdout = io::stdout();
    let mut stderr = io::stderr();
    let replay_fn = move |ndjson: &str| -> Result<CliReplaySummary, String> {
        let count = parse_action_log_ndjson(ndjson)?.len();
        let replayed = replay_action_log_ndjson(
            LogStudioKernelApp::new(file_label.clone(), entries.clone()),
            studio_default_kernel_config(),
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
