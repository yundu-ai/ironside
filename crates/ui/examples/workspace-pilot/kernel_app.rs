//! Deterministic `KernelApp` for `workspace-pilot`, unifying GPU desktop, Terminal TUI, Headless
//! CLI, MCP stdio, and HTTP/SSE agents with Default-Deny capabilities and native Approval flows.

use std::collections::BTreeSet;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, ActorKind, ActorSelector,
    CapabilityPolicy, CapabilityRule,
};
use ironside_core::semantic::{
    ActionBinding, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticState, SemanticTree,
    SemanticTreeBuilder, SemanticTreeError,
};
use ironside_kernel::{KernelApp, KernelAppMetadata, KernelConfig};
use serde_json::{Value, json};

use crate::scanner::{ScanSnapshot, build_markdown_report, format_bytes};

const SCHEMA_DRAFT_2020_12: &str = "https://json-schema.org/draft/2020-12/schema";

/// Deterministic workspace governance kernel shared by human surfaces and AI agents.
#[derive(Debug, Clone)]
pub struct WorkspacePilotKernelApp {
    pub snapshot: ScanSnapshot,
    pub language_filter: String,
    pub keyword_filter: String,
    pub only_oversized: bool,
    pub max_lines: usize,
    pub inspected_path: Option<String>,
    pub cleanup_queue: BTreeSet<String>,
    pub executed_cleanups: Vec<String>,
}

impl WorkspacePilotKernelApp {
    pub fn new(snapshot: ScanSnapshot, max_lines: usize) -> Self {
        Self {
            snapshot,
            language_filter: "all".to_string(),
            keyword_filter: String::new(),
            only_oversized: false,
            max_lines: max_lines.max(50),
            inspected_path: None,
            cleanup_queue: BTreeSet::new(),
            executed_cleanups: Vec::new(),
        }
    }

    pub fn filtered_count(&self) -> usize {
        self.snapshot
            .files
            .iter()
            .filter(|f| self.matches_filter(f))
            .count()
    }

    fn matches_filter(&self, file: &crate::scanner::FileEntry) -> bool {
        if self.language_filter != "all" && file.language != self.language_filter {
            return false;
        }
        if self.only_oversized && !file.is_oversized(self.max_lines) {
            return false;
        }
        let kw = self.keyword_filter.trim();
        kw.is_empty() || file.rel_path.to_lowercase().contains(&kw.to_lowercase())
    }
}

/// Default governance policy for `workspace-pilot`:
/// - Humans & system actors are allowed across all actions.
/// - Agents may filter, inspect, export reports, and queue cleanup targets (`Write`).
/// - Executing cleanup (`pilot.execute_cleanup`, `Destructive`) always requires human `Approval`.
pub fn pilot_default_kernel_config() -> KernelConfig {
    let agent = ActorSelector::Kind {
        kind: ActorKind::Agent,
    };
    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(agent.clone())
                .with_action_pattern("pilot.*")
                .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(agent)
                .with_action_pattern("pilot.execute_cleanup")
                .with_min_risk(ActionRisk::Destructive),
        );
    KernelConfig::default().with_policy(policy)
}

fn object_schema(properties: Value, required: &[&str]) -> Value {
    let mut obj = json!({
        "$schema": SCHEMA_DRAFT_2020_12,
        "type": "object",
        "additionalProperties": false,
    });
    if let Some(map) = obj.as_object_mut() {
        if !properties.as_object().is_none_or(serde_json::Map::is_empty) {
            map.insert("properties".into(), properties);
        }
        if !required.is_empty() {
            map.insert("required".into(), json!(required));
        }
    }
    obj
}

fn draft(
    key: impl Into<String>,
    role: SemanticRole,
) -> Result<SemanticNodeDraft, SemanticTreeError> {
    let key = SemanticKey::new(key).map_err(SemanticTreeError::InvalidKey)?;
    Ok(SemanticNodeDraft::new(key, role))
}

impl KernelApp for WorkspacePilotKernelApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new(
            "ironside.workspace-pilot",
            "Ironside Workspace Pilot",
            env!("CARGO_PKG_VERSION"),
        )
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "pilot.set_filter",
                "Set File Filter",
                "Update language, path keyword, oversized toggle, or line-count threshold",
                ActionRisk::Write,
                object_schema(
                    json!({
                        "language": { "type": "string" },
                        "keyword": { "type": "string" },
                        "only_oversized": { "type": "boolean" },
                        "max_lines": { "type": "integer", "minimum": 50, "maximum": 5000 }
                    }),
                    &[],
                ),
            ),
            ActionDescriptor::new(
                "pilot.inspect_file",
                "Inspect File",
                "Select a workspace file by relative path and return its line/size health metrics",
                ActionRisk::Read,
                object_schema(
                    json!({ "path": { "type": "string", "minLength": 1 } }),
                    &["path"],
                ),
            ),
            ActionDescriptor::new(
                "pilot.queue_cleanup",
                "Queue Cleanup Target",
                "Stage a build cache directory or file path for cleanup review",
                ActionRisk::Write,
                object_schema(
                    json!({ "path": { "type": "string", "minLength": 1 } }),
                    &["path"],
                ),
            ),
            ActionDescriptor::new(
                "pilot.unqueue_cleanup",
                "Remove Cleanup Target",
                "Remove a staged path from the cleanup queue",
                ActionRisk::Write,
                object_schema(
                    json!({ "path": { "type": "string", "minLength": 1 } }),
                    &["path"],
                ),
            ),
            ActionDescriptor::new(
                "pilot.execute_cleanup",
                "Execute Cleanup Plan",
                "Confirm and finalize all staged cleanup targets (requires human approval for AI agents)",
                ActionRisk::Destructive,
                object_schema(json!({ "reason": { "type": "string" } }), &[]),
            ),
            ActionDescriptor::new(
                "pilot.export_report",
                "Export Audit Report",
                "Generate a Markdown engineering audit report for the current workspace snapshot",
                ActionRisk::Read,
                object_schema(json!({}), &[]),
            ),
        ]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "pilot.set_filter" => {
                if let Some(lang) = request.params.get("language").and_then(Value::as_str) {
                    self.language_filter = lang.to_string();
                }
                if let Some(kw) = request.params.get("keyword").and_then(Value::as_str) {
                    self.keyword_filter = kw.to_string();
                }
                if let Some(only) = request
                    .params
                    .get("only_oversized")
                    .and_then(Value::as_bool)
                {
                    self.only_oversized = only;
                }
                if let Some(max) = request.params.get("max_lines").and_then(Value::as_u64) {
                    self.max_lines = (max as usize).clamp(50, 5000);
                }
                Ok(json!({
                    "language": self.language_filter,
                    "keyword": self.keyword_filter,
                    "only_oversized": self.only_oversized,
                    "max_lines": self.max_lines,
                    "matched_files": self.filtered_count(),
                }))
            }
            "pilot.inspect_file" => {
                let path = require_path(&request.params)?;
                let entry = self
                    .snapshot
                    .files
                    .iter()
                    .find(|f| f.rel_path == path)
                    .ok_or_else(|| ActionError::ExecutionFailed {
                        reason: format!("file `{path}` not found in workspace snapshot"),
                    })?;
                self.inspected_path = Some(entry.rel_path.clone());
                Ok(json!({
                    "path": entry.rel_path,
                    "language": entry.language,
                    "lines": entry.line_count,
                    "bytes": entry.size_bytes,
                    "oversized": entry.is_oversized(self.max_lines),
                }))
            }
            "pilot.queue_cleanup" => {
                let path = require_path(&request.params)?;
                self.cleanup_queue.insert(path.clone());
                Ok(json!({
                    "queued": path,
                    "queue_len": self.cleanup_queue.len(),
                }))
            }
            "pilot.unqueue_cleanup" => {
                let path = require_path(&request.params)?;
                let removed = self.cleanup_queue.remove(&path);
                Ok(json!({
                    "path": path,
                    "removed": removed,
                    "queue_len": self.cleanup_queue.len(),
                }))
            }
            "pilot.execute_cleanup" => {
                if self.cleanup_queue.is_empty() {
                    return Err(ActionError::ExecutionFailed {
                        reason: "cleanup queue is empty".to_string(),
                    });
                }
                let reason = request
                    .params
                    .get("reason")
                    .and_then(Value::as_str)
                    .unwrap_or("approved cleanup batch")
                    .to_string();
                let batch: Vec<String> = self.cleanup_queue.iter().cloned().collect();
                self.cleanup_queue.clear();
                self.executed_cleanups.extend(batch.clone());
                Ok(json!({
                    "status": "archived_plan_confirmed",
                    "reason": reason,
                    "processed_count": batch.len(),
                    "paths": batch,
                }))
            }
            "pilot.export_report" => {
                let queue: Vec<String> = self.cleanup_queue.iter().cloned().collect();
                let markdown = build_markdown_report(&self.snapshot, self.max_lines, &queue);
                Ok(json!({
                    "root": self.snapshot.root,
                    "files": self.snapshot.files.len(),
                    "oversized": self.snapshot.oversized_count(self.max_lines),
                    "markdown_bytes": markdown.len(),
                    "markdown": markdown,
                }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            draft("pilot", SemanticRole::Document)?.with_label("Ironside Workspace Pilot"),
        )?;

        let summary = b.add_child(root, draft("pilot/summary", SemanticRole::Header)?)?;
        b.add_child(
            summary,
            draft("pilot/summary/root", SemanticRole::Status)?
                .with_label("工作区根目录")
                .with_value(self.snapshot.root.clone()),
        )?;
        b.add_child(
            summary,
            draft("pilot/summary/totals", SemanticRole::Status)?
                .with_label("扫描统计")
                .with_value(format!(
                    "{} 文件 · {} 行 · {} · {} 个超标(>{}行)",
                    self.snapshot.files.len(),
                    self.snapshot.total_lines,
                    format_bytes(self.snapshot.total_bytes),
                    self.snapshot.oversized_count(self.max_lines),
                    self.max_lines
                )),
        )?;

        b.add_child(
            summary,
            draft("pilot/summary/governance", SemanticRole::Status)?
                .with_label("治理状态")
                .with_value(format!(
                    "queued:{} · executed:{} · max_lines:{}",
                    self.cleanup_queue.len(),
                    self.executed_cleanups.len(),
                    self.max_lines
                )),
        )?;

        let filters = b.add_child(root, draft("pilot/filters", SemanticRole::Section)?)?;
        b.add_child(
            filters,
            draft("pilot/filters/oversized", SemanticRole::Button)?
                .with_label(if self.only_oversized {
                    "显示全部文件"
                } else {
                    "仅看超标文件"
                })
                .with_action(
                    ActionBinding::new("pilot.set_filter")
                        .with_trigger("press")
                        .with_default_params(json!({ "only_oversized": !self.only_oversized })),
                ),
        )?;
        b.add_child(
            filters,
            draft("pilot/filters/export", SemanticRole::Button)?
                .with_label("导出巡检报告")
                .with_action(ActionBinding::new("pilot.export_report").with_trigger("press")),
        )?;

        let files_list = b.add_child(
            root,
            draft("pilot/files", SemanticRole::List)?
                .with_label(format!("匹配文件 ({})", self.filtered_count())),
        )?;
        for (idx, file) in self
            .snapshot
            .files
            .iter()
            .filter(|f| self.matches_filter(f))
            .take(24)
            .enumerate()
        {
            let state = SemanticState {
                selected: self.inspected_path.as_deref() == Some(file.rel_path.as_str()),
                ..SemanticState::default()
            };
            b.add_child(
                files_list,
                draft(format!("pilot/files/item-{idx}"), SemanticRole::ListItem)?
                    .with_label(format!(
                        "{} [{} · {} 行 · {}]",
                        file.rel_path,
                        file.language,
                        file.line_count,
                        format_bytes(file.size_bytes)
                    ))
                    .with_state(state)
                    .with_action(
                        ActionBinding::new("pilot.inspect_file")
                            .with_trigger("press")
                            .with_default_params(json!({ "path": file.rel_path })),
                    ),
            )?;
        }

        let cleanup = b.add_child(
            root,
            draft("pilot/cleanup", SemanticRole::Section)?
                .with_label(format!("待审批清理队列 ({})", self.cleanup_queue.len())),
        )?;
        if !self.cleanup_queue.is_empty() {
            b.add_child(
                cleanup,
                draft("pilot/cleanup/execute", SemanticRole::Button)?
                    .with_label("执行清理计划（高危审批）")
                    .with_action(
                        ActionBinding::new("pilot.execute_cleanup")
                            .with_trigger("press")
                            .with_default_params(json!({ "reason": "workspace cleanup batch" })),
                    ),
            )?;
        }
        for (idx, path) in self.cleanup_queue.iter().enumerate() {
            b.add_child(
                cleanup,
                draft(format!("pilot/cleanup/item-{idx}"), SemanticRole::ListItem)?
                    .with_label(path.clone()),
            )?;
        }

        b.build()
    }
}

fn require_path(params: &Value) -> Result<String, ActionError> {
    let raw = params
        .get("path")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ActionError::InvalidParams {
            reason: "`path` must be a non-empty string".to_string(),
        })?;
    Ok(raw.to_string())
}
