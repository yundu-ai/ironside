use std::collections::BTreeSet;

use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, ActorKind, ActorSelector,
    CapabilityPolicy, CapabilityRule,
};
use ironside_core::semantic::{
    ActionBinding, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{KernelApp, KernelAppMetadata, KernelConfig};
use serde_json::{Value, json};

const SCHEMA_DRAFT_2020_12: &str = "https://json-schema.org/draft/2020-12/schema";

#[derive(Debug, Clone)]
pub(crate) struct PilotE2eKernelApp {
    files: Vec<(String, usize)>,
    max_lines: usize,
    cleanup_queue: BTreeSet<String>,
    pub(crate) executed_cleanups: Vec<String>,
}

impl PilotE2eKernelApp {
    pub(crate) fn sample() -> Self {
        Self {
            files: vec![
                ("src/main.rs".to_string(), 42),
                ("src/oversized.rs".to_string(), 620),
                ("README.md".to_string(), 24),
            ],
            max_lines: 500,
            cleanup_queue: BTreeSet::new(),
            executed_cleanups: Vec::new(),
        }
    }

    fn oversized_count(&self) -> usize {
        self.files
            .iter()
            .filter(|(_, n)| *n > self.max_lines)
            .count()
    }
}

pub(crate) fn pilot_e2e_config() -> KernelConfig {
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
    KernelConfig::default()
        .with_policy(policy)
        .with_human_attached(true)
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

fn draft(key: &str, role: SemanticRole) -> Result<SemanticNodeDraft, SemanticTreeError> {
    Ok(SemanticNodeDraft::new(
        SemanticKey::new(key).map_err(SemanticTreeError::InvalidKey)?,
        role,
    ))
}

impl KernelApp for PilotE2eKernelApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new(
            "ironside.workspace-pilot",
            "Ironside Workspace Pilot",
            "0.6.0",
        )
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "pilot.set_filter",
                "Set File Filter",
                "Update line-count audit threshold",
                ActionRisk::Write,
                object_schema(
                    json!({ "max_lines": { "type": "integer", "minimum": 50, "maximum": 5000 } }),
                    &[],
                ),
            ),
            ActionDescriptor::new(
                "pilot.queue_cleanup",
                "Queue Cleanup Target",
                "Stage a build cache directory for cleanup approval",
                ActionRisk::Write,
                object_schema(
                    json!({ "path": { "type": "string", "minLength": 1 } }),
                    &["path"],
                ),
            ),
            ActionDescriptor::new(
                "pilot.execute_cleanup",
                "Execute Cleanup Plan",
                "Finalize staged cleanup targets (requires human approval for AI agents)",
                ActionRisk::Destructive,
                object_schema(json!({ "reason": { "type": "string" } }), &[]),
            ),
            ActionDescriptor::new(
                "pilot.export_report",
                "Export Audit Report",
                "Return current workspace audit metrics",
                ActionRisk::Read,
                object_schema(json!({}), &[]),
            ),
        ]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "pilot.set_filter" => {
                if let Some(max) = request.params.get("max_lines").and_then(Value::as_u64) {
                    self.max_lines = (max as usize).clamp(50, 5000);
                }
                Ok(json!({
                    "max_lines": self.max_lines,
                    "oversized": self.oversized_count(),
                }))
            }
            "pilot.queue_cleanup" => {
                let path = request
                    .params
                    .get("path")
                    .and_then(Value::as_str)
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "`path` must be non-empty".into(),
                    })?
                    .to_string();
                self.cleanup_queue.insert(path.clone());
                Ok(json!({ "queued": path, "queue_len": self.cleanup_queue.len() }))
            }
            "pilot.execute_cleanup" => {
                if self.cleanup_queue.is_empty() {
                    return Err(ActionError::ExecutionFailed {
                        reason: "cleanup queue is empty".into(),
                    });
                }
                let reason = request
                    .params
                    .get("reason")
                    .and_then(Value::as_str)
                    .unwrap_or("approved cleanup")
                    .to_string();
                let batch: Vec<String> = self.cleanup_queue.iter().cloned().collect();
                self.cleanup_queue.clear();
                self.executed_cleanups.extend(batch.clone());
                Ok(json!({
                    "status": "executed",
                    "reason": reason,
                    "processed_count": batch.len(),
                    "paths": batch,
                }))
            }
            "pilot.export_report" => Ok(json!({
                "files": self.files.len(),
                "oversized": self.oversized_count(),
                "queued": self.cleanup_queue.len(),
                "executed": self.executed_cleanups.len(),
            })),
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
            draft("pilot/summary/totals", SemanticRole::Status)?
                .with_label("扫描统计")
                .with_value(format!(
                    "{} 文件 · {} 超标(>{}行)",
                    self.files.len(),
                    self.oversized_count(),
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

        let cleanup = b.add_child(
            root,
            draft("pilot/cleanup", SemanticRole::Section)?
                .with_label(format!("待审批清理队列 ({})", self.cleanup_queue.len())),
        )?;
        if !self.cleanup_queue.is_empty() {
            b.add_child(
                cleanup,
                draft("pilot/cleanup/execute", SemanticRole::Button)?
                    .with_label("执行清理计划")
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
                draft(&format!("pilot/cleanup/item-{idx}"), SemanticRole::ListItem)?
                    .with_label(path.clone()),
            )?;
        }
        b.build()
    }
}
