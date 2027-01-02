//! Streaming Markdown Agent collaboration plan builder, default [`DockLayoutState`], and
//! deterministic NDJSON Action Log replay verification for `workspace-pilot`.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use ironside_core::agent::{ActionLogEntry, ActorKind, ApprovalRecord, ApprovalStatus, EditLease};
use ironside_kernel::{KernelHandle, parse_action_log_ndjson, replay_action_log_ndjson};
use ironside_widget::{
    DockLayoutState, DockNode, DockPanelSpec, DockSplitAxis, StreamingMarkdownState,
};
use serde::{Deserialize, Serialize};

use crate::kernel_app::{WorkspacePilotKernelApp, pilot_default_kernel_config};
use crate::scanner::ScanSnapshot;

/// Creates the default draggable split-pane [`DockLayoutState`] pairing the engineering workbench
/// on the left with the tabbed AI Copilot (`StreamingMarkdownView`) & Source Inspector on the right.
pub fn default_dock_layout() -> DockLayoutState {
    DockLayoutState::new(DockNode::split(
        "pilot_root_split",
        DockSplitAxis::Horizontal,
        0.60,
        DockNode::tabs(
            "workbench_group",
            vec![DockPanelSpec::new("workbench", "工程工作台").closable(false)],
        ),
        DockNode::tabs(
            "copilot_group",
            vec![
                DockPanelSpec::new("agent_plan", "AI 协同计划书").closable(false),
                DockPanelSpec::new("inspector", "源码检查器").closable(false),
            ],
        ),
    ))
}

/// Streams a live multi-chunk Markdown collaboration plan containing inline bold/italic/code/
/// strikethrough `RichText` spans, a syntax-highlighted code fence, and an embedded
/// `[[slot:inline_approval]]` interactive governance card.
#[allow(clippy::too_many_arguments)]
pub fn build_streaming_agent_plan(
    snapshot: &ScanSnapshot,
    max_lines: usize,
    revision: u64,
    cleanup_queue: &BTreeSet<String>,
    approvals: &[ApprovalRecord],
    leases: &[EditLease],
    action_log: &[ActionLogEntry],
    replay_status: &str,
) -> StreamingMarkdownState {
    let oversized = snapshot.oversized_count(max_lines);
    let pending = approvals
        .iter()
        .filter(|a| a.status == ApprovalStatus::Pending)
        .count();
    let approved = approvals
        .iter()
        .filter(|a| a.status == ApprovalStatus::Approved)
        .count();
    let human_ops = action_log
        .iter()
        .filter(|e| e.actor.kind == ActorKind::Human)
        .count();
    let agent_ops = action_log
        .iter()
        .filter(|e| e.actor.kind == ActorKind::Agent)
        .count();

    let lease_desc = if leases.is_empty() {
        "*当前无活跃 EditLease（允许 Agent 在策略内提案）*".to_string()
    } else {
        leases
            .iter()
            .map(|l| format!("`{}` (*由 {} 锁定*)", l.target, l.holder.id))
            .collect::<Vec<_>>()
            .join("、")
    };
    let queue_desc = if cleanup_queue.is_empty() {
        "`(空)`".to_string()
    } else {
        cleanup_queue
            .iter()
            .take(4)
            .map(|p| format!("`{p}`"))
            .collect::<Vec<_>>()
            .join("、")
    };

    let mut md = StreamingMarkdownState::new();
    md.push_chunk(&format!(
        "### AI Agent 协同治理计划书 (`rev #{revision}`)\n\n"
    ));
    md.push_chunk(&format!(
        "已完成 **{} 个真实文件**（*{} 个超标源文件 > {} 行*）扫描，权限治理从 ~~Agent 宽松直写~~ 收敛为 **Default-Deny + 人类内联审批**。\n\n",
        snapshot.files.len(),
        oversized,
        max_lines
    ));
    md.push_chunk(&format!(
        "- 人机操作流：Human **{}** 次 · Agent **{}** 次 · 待审批 **{}** · 已批准 **{}**\n",
        human_ops, agent_ops, pending, approved
    ));
    md.push_chunk(&format!("- EditLease 保护：{lease_desc}\n"));
    md.push_chunk(&format!("- 清理暂存队列：{queue_desc}\n"));
    md.push_chunk(&format!("- 时间旅行校验：*{replay_status}*\n\n"));
    md.push_chunk("[[slot:inline_approval]]\n\n");
    md.push_chunk(
        "```rust\n// MCP 2026-07-28 -> AgentKernel (Default-Deny + Approval)\npilot.execute_cleanup({ \"reason\": \"workspace cleanup batch\" })\n```\n",
    );
    md.finish();
    md
}

/// Exports the live NDJSON `Action Log` from `kernel`, deterministically replays it into a fresh
/// [`WorkspacePilotKernelApp`], and verifies field-by-field `Revision` and `SemanticTree` equality.
pub fn verify_live_replay(
    kernel: &KernelHandle,
    snapshot: ScanSnapshot,
    max_lines: usize,
) -> Result<(String, String), String> {
    let ndjson = kernel
        .export_action_log_ndjson()
        .wait()
        .map_err(|e| format!("导出 NDJSON 失败：{e}"))?;
    let entry_count = parse_action_log_ndjson(&ndjson)?.len();
    let replayed = replay_action_log_ndjson(
        WorkspacePilotKernelApp::new(snapshot, max_lines),
        pilot_default_kernel_config(),
        &ndjson,
    )?;
    let live = kernel.snapshot().wait();
    if replayed.revision() != live.revision {
        return Err(format!(
            "回放 Revision 不一致：replayed={}, live={}",
            replayed.revision(),
            live.revision
        ));
    }
    if replayed.semantic_tree() != &live.semantic_tree {
        return Err("回放 SemanticTree 与线上内核不一致".to_string());
    }
    let summary = format!(
        "✓ 回放 100% 一致（{} 条日志 · rev #{} · {} 语义节点）",
        entry_count,
        replayed.revision().value(),
        replayed.semantic_tree().len()
    );
    Ok((summary, ndjson))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PilotPrefs {
    max_lines: usize,
    include_build_dirs: bool,
    last_root: Option<String>,
}

impl Default for PilotPrefs {
    fn default() -> Self {
        Self {
            max_lines: 500,
            include_build_dirs: false,
            last_root: None,
        }
    }
}

pub fn save_pilot_prefs(max_lines: usize, include_build_dirs: bool, root: &Path) {
    let prefs = PilotPrefs {
        max_lines,
        include_build_dirs,
        last_root: Some(root.display().to_string()),
    };
    let path = prefs_file_path();
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(&prefs) {
        let _ = fs::write(path, json);
    }
}

pub fn load_saved_max_lines(fallback: usize) -> usize {
    fs::read_to_string(prefs_file_path())
        .ok()
        .and_then(|s| serde_json::from_str::<PilotPrefs>(&s).ok())
        .map(|p| p.max_lines)
        .unwrap_or(fallback)
}

fn prefs_file_path() -> PathBuf {
    std::env::temp_dir()
        .join("ironside-examples")
        .join("workspace-pilot-prefs.json")
}
