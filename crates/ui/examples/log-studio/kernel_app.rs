//! Deterministic `KernelApp` for `log-studio`, projecting real log statistics, active forensic
//! filters, and bookmarked lines into Ironside's `SemanticTree` with approval-guarded bookmark clear.

use std::collections::BTreeMap;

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

use crate::parser::{LogLevel, ParsedEntry, compute_stats, export_incident_markdown};

const SCHEMA_DRAFT_2020_12: &str = "https://json-schema.org/draft/2020-12/schema";

#[derive(Debug, Clone)]
pub struct LogStudioKernelApp {
    pub file_label: String,
    pub entries: Vec<ParsedEntry>,
    pub level_filter: String,
    pub keyword: String,
    pub inspected_line: Option<usize>,
    pub bookmarks: BTreeMap<usize, String>,
}

impl LogStudioKernelApp {
    pub fn new(file_label: String, entries: Vec<ParsedEntry>) -> Self {
        Self {
            file_label,
            entries,
            level_filter: "all".to_string(),
            keyword: String::new(),
            inspected_line: None,
            bookmarks: BTreeMap::new(),
        }
    }

    fn matches(&self, entry: &ParsedEntry) -> bool {
        if self.level_filter != "all"
            && !entry
                .level
                .as_str()
                .eq_ignore_ascii_case(&self.level_filter)
        {
            return false;
        }
        let kw = self.keyword.trim();
        kw.is_empty()
            || entry.message.to_lowercase().contains(&kw.to_lowercase())
            || entry.source.to_lowercase().contains(&kw.to_lowercase())
    }
}

/// Default governance policy:
/// - Humans can perform all forensic actions.
/// - AI agents can filter, inspect lines, bookmark findings, and export incident reports.
/// - Clearing all forensic bookmarks (`log.clear_bookmarks`, `Destructive`) requires human Approval.
pub fn studio_default_kernel_config() -> KernelConfig {
    let agent = ActorSelector::Kind {
        kind: ActorKind::Agent,
    };
    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(agent.clone())
                .with_action_pattern("log.*")
                .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(agent)
                .with_action_pattern("log.clear_bookmarks")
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

impl KernelApp for LogStudioKernelApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new(
            "ironside.log-studio",
            "Ironside Log Studio",
            env!("CARGO_PKG_VERSION"),
        )
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "log.set_filter",
                "Set Log Filter",
                "Filter loaded log entries by severity level and keyword",
                ActionRisk::Write,
                object_schema(
                    json!({
                        "level": { "type": "string", "enum": ["all", "ERROR", "WARN", "INFO", "DEBUG", "TRACE"] },
                        "keyword": { "type": "string" }
                    }),
                    &[],
                ),
            ),
            ActionDescriptor::new(
                "log.inspect_line",
                "Inspect Log Line",
                "Inspect a parsed log line and return its structured JSON or audit fields",
                ActionRisk::Read,
                object_schema(
                    json!({ "line_no": { "type": "integer", "minimum": 1 } }),
                    &["line_no"],
                ),
            ),
            ActionDescriptor::new(
                "log.bookmark_line",
                "Bookmark & Annotate Line",
                "Add or update a forensic bookmark and note on a specific log line",
                ActionRisk::Write,
                object_schema(
                    json!({
                        "line_no": { "type": "integer", "minimum": 1 },
                        "note": { "type": "string" }
                    }),
                    &["line_no"],
                ),
            ),
            ActionDescriptor::new(
                "log.clear_bookmarks",
                "Clear All Bookmarks",
                "Clear all forensic bookmarks and incident notes (requires human approval for AI agents)",
                ActionRisk::Destructive,
                object_schema(json!({}), &[]),
            ),
            ActionDescriptor::new(
                "log.export_report",
                "Export Incident Report",
                "Generate a Markdown incident postmortem report from current log statistics and bookmarks",
                ActionRisk::Read,
                object_schema(json!({}), &[]),
            ),
        ]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "log.set_filter" => {
                if let Some(level) = request.params.get("level").and_then(Value::as_str) {
                    self.level_filter = level.to_string();
                }
                if let Some(kw) = request.params.get("keyword").and_then(Value::as_str) {
                    self.keyword = kw.to_string();
                }
                let matched = self.entries.iter().filter(|e| self.matches(e)).count();
                Ok(json!({
                    "level": self.level_filter,
                    "keyword": self.keyword,
                    "matched": matched,
                }))
            }
            "log.inspect_line" => {
                let line_no = require_line_no(&request.params)?;
                let entry = self
                    .entries
                    .iter()
                    .find(|e| e.line_no == line_no)
                    .ok_or_else(|| ActionError::ExecutionFailed {
                        reason: format!("log line {line_no} not found"),
                    })?;
                self.inspected_line = Some(line_no);
                Ok(json!({
                    "line_no": entry.line_no,
                    "level": entry.level.as_str(),
                    "source": entry.source,
                    "message": entry.message,
                    "has_json": entry.json_fields.is_some(),
                    "is_action_log": entry.action_meta.is_some(),
                }))
            }
            "log.bookmark_line" => {
                let line_no = require_line_no(&request.params)?;
                if !self.entries.iter().any(|e| e.line_no == line_no) {
                    return Err(ActionError::ExecutionFailed {
                        reason: format!("log line {line_no} not found"),
                    });
                }
                let note = request
                    .params
                    .get("note")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_string();
                self.bookmarks.insert(line_no, note.clone());
                Ok(json!({
                    "line_no": line_no,
                    "note": note,
                    "bookmark_count": self.bookmarks.len(),
                }))
            }
            "log.clear_bookmarks" => {
                let cleared = self.bookmarks.len();
                self.bookmarks.clear();
                Ok(json!({ "cleared": cleared }))
            }
            "log.export_report" => {
                let md = export_incident_markdown(&self.file_label, &self.entries, &self.bookmarks);
                Ok(json!({
                    "file": self.file_label,
                    "bookmarks": self.bookmarks.len(),
                    "markdown_bytes": md.len(),
                    "markdown": md,
                }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let stats = compute_stats(&self.entries);
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            draft("logstudio", SemanticRole::Document)?.with_label("Ironside Log Studio"),
        )?;

        let header = b.add_child(root, draft("logstudio/header", SemanticRole::Header)?)?;
        b.add_child(
            header,
            draft("logstudio/header/file", SemanticRole::Status)?
                .with_label("日志文件")
                .with_value(self.file_label.clone()),
        )?;
        b.add_child(
            header,
            draft("logstudio/header/stats", SemanticRole::Status)?
                .with_label("级别汇总")
                .with_value(format!(
                    "总 {} · ERR {} · WARN {} · INFO {} · ActionLog {} · 书签 {}",
                    stats.total,
                    stats.errors,
                    stats.warns,
                    stats.infos,
                    stats.action_entries,
                    self.bookmarks.len()
                )),
        )?;

        let matched: Vec<&ParsedEntry> = self.entries.iter().filter(|e| self.matches(e)).collect();
        let list = b.add_child(
            root,
            draft("logstudio/entries", SemanticRole::List)?
                .with_label(format!("匹配日志 ({})", matched.len())),
        )?;
        for (idx, entry) in matched.iter().take(24).enumerate() {
            let state = SemanticState {
                selected: self.inspected_line == Some(entry.line_no),
                checked: Some(self.bookmarks.contains_key(&entry.line_no)),
                ..SemanticState::default()
            };
            b.add_child(
                list,
                draft(
                    format!("logstudio/entries/item-{idx}"),
                    SemanticRole::ListItem,
                )?
                .with_label(format!(
                    "#{} [{}] {} — {}",
                    entry.line_no,
                    entry.level.as_str(),
                    entry.source,
                    entry.message
                ))
                .with_state(state)
                .with_action(
                    ActionBinding::new("log.inspect_line")
                        .with_trigger("press")
                        .with_default_params(json!({ "line_no": entry.line_no })),
                ),
            )?;
        }

        let quick = b.add_child(root, draft("logstudio/actions", SemanticRole::Section)?)?;
        b.add_child(
            quick,
            draft("logstudio/actions/only-error", SemanticRole::Button)?
                .with_label(if self.level_filter == LogLevel::Error.as_str() {
                    "显示全部级别"
                } else {
                    "仅看 ERROR 日志"
                })
                .with_action(
                    ActionBinding::new("log.set_filter")
                        .with_trigger("press")
                        .with_default_params(json!({
                            "level": if self.level_filter == "ERROR" { "all" } else { "ERROR" }
                        })),
                ),
        )?;
        b.add_child(
            quick,
            draft("logstudio/actions/export", SemanticRole::Button)?
                .with_label("导出事故复盘报告")
                .with_action(ActionBinding::new("log.export_report").with_trigger("press")),
        )?;
        b.build()
    }
}

fn require_line_no(params: &Value) -> Result<usize, ActionError> {
    params
        .get("line_no")
        .and_then(Value::as_u64)
        .filter(|&n| n >= 1)
        .map(|n| n as usize)
        .ok_or_else(|| ActionError::InvalidParams {
            reason: "`line_no` must be an integer >= 1".to_string(),
        })
}
