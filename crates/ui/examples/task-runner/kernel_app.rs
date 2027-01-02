//! Deterministic `KernelApp` for `task-runner`, allowing AI agents and human surfaces to inspect
//! pipeline jobs, adjust concurrency, enqueue discovered jobs, and require human Approval before
//! an AI agent registers arbitrary custom commands.

use std::collections::HashMap;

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

use crate::recipe::{JobGroup, JobSpec, split_args};
use crate::runner::JobStatus;

const SCHEMA_DRAFT_2020_12: &str = "https://json-schema.org/draft/2020-12/schema";

#[derive(Debug, Clone)]
pub struct TaskRunnerKernelApp {
    pub workspace: String,
    pub max_concurrency: usize,
    pub skip_succeeded: bool,
    pub jobs: Vec<JobSpec>,
    pub statuses: HashMap<String, JobStatus>,
}

impl TaskRunnerKernelApp {
    pub fn new(workspace: String, jobs: Vec<JobSpec>, max_concurrency: usize) -> Self {
        Self {
            workspace,
            max_concurrency: max_concurrency.clamp(1, 8),
            skip_succeeded: true,
            jobs,
            statuses: HashMap::new(),
        }
    }

    fn status_of(&self, id: &str) -> JobStatus {
        self.statuses.get(id).copied().unwrap_or(JobStatus::Idle)
    }
}

/// Governance policy:
/// - Humans can perform all pipeline operations.
/// - AI agents can adjust concurrency, enqueue/cancel existing discovered jobs (`Write`).
/// - Registering an arbitrary new shell/binary command (`runner.add_job`, `Destructive`) requires
///   native human Approval.
pub fn runner_default_kernel_config() -> KernelConfig {
    let agent = ActorSelector::Kind {
        kind: ActorKind::Agent,
    };
    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(agent.clone())
                .with_action_pattern("runner.*")
                .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(agent)
                .with_action_pattern("runner.add_job")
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

impl KernelApp for TaskRunnerKernelApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new(
            "ironside.task-runner",
            "Ironside Task Runner",
            env!("CARGO_PKG_VERSION"),
        )
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "runner.set_concurrency",
                "Set Concurrency",
                "Adjust maximum parallel worker slots (1-8) and skip-succeeded behavior",
                ActionRisk::Write,
                object_schema(
                    json!({
                        "max_concurrency": { "type": "integer", "minimum": 1, "maximum": 8 },
                        "skip_succeeded": { "type": "boolean" }
                    }),
                    &[],
                ),
            ),
            ActionDescriptor::new(
                "runner.record_status",
                "Record Job Status",
                "Update the recorded lifecycle status of an existing pipeline job",
                ActionRisk::Write,
                object_schema(
                    json!({
                        "job_id": { "type": "string", "minLength": 1 },
                        "status": {
                            "type": "string",
                            "enum": ["idle", "queued", "running", "succeeded", "failed", "cancelled", "skipped"]
                        }
                    }),
                    &["job_id", "status"],
                ),
            ),
            ActionDescriptor::new(
                "runner.add_job",
                "Register Custom Command Job",
                "Register a new arbitrary command job into the pipeline (requires human approval for AI agents)",
                ActionRisk::Destructive,
                object_schema(
                    json!({
                        "id": { "type": "string", "minLength": 1 },
                        "name": { "type": "string", "minLength": 1 },
                        "program": { "type": "string", "minLength": 1 },
                        "args": { "type": "string" },
                        "group": { "type": "string", "enum": ["build", "check", "test", "git", "custom"] }
                    }),
                    &["id", "name", "program"],
                ),
            ),
            ActionDescriptor::new(
                "runner.remove_job",
                "Remove Job",
                "Remove a job specification from the pipeline",
                ActionRisk::Write,
                object_schema(
                    json!({ "job_id": { "type": "string", "minLength": 1 } }),
                    &["job_id"],
                ),
            ),
        ]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "runner.set_concurrency" => {
                if let Some(n) = request
                    .params
                    .get("max_concurrency")
                    .and_then(Value::as_u64)
                {
                    self.max_concurrency = (n as usize).clamp(1, 8);
                }
                if let Some(skip) = request
                    .params
                    .get("skip_succeeded")
                    .and_then(Value::as_bool)
                {
                    self.skip_succeeded = skip;
                }
                Ok(json!({
                    "max_concurrency": self.max_concurrency,
                    "skip_succeeded": self.skip_succeeded,
                }))
            }
            "runner.record_status" => {
                let job_id = require_str(&request.params, "job_id")?;
                let status_str = require_str(&request.params, "status")?;
                if !self.jobs.iter().any(|j| j.id == job_id) {
                    return Err(ActionError::ExecutionFailed {
                        reason: format!("job `{job_id}` not found"),
                    });
                }
                let status = match status_str.as_str() {
                    "idle" => JobStatus::Idle,
                    "queued" => JobStatus::Queued,
                    "running" => JobStatus::Running,
                    "succeeded" => JobStatus::Succeeded,
                    "failed" => JobStatus::Failed,
                    "cancelled" => JobStatus::Cancelled,
                    "skipped" => JobStatus::Skipped,
                    other => {
                        return Err(ActionError::InvalidParams {
                            reason: format!("unknown status `{other}`"),
                        });
                    }
                };
                self.statuses.insert(job_id.clone(), status);
                Ok(json!({ "job_id": job_id, "status": status_str }))
            }
            "runner.add_job" => {
                let id = require_str(&request.params, "id")?;
                let name = require_str(&request.params, "name")?;
                let program = require_str(&request.params, "program")?;
                let args = request
                    .params
                    .get("args")
                    .and_then(Value::as_str)
                    .map(split_args)
                    .unwrap_or_default();
                let group = request
                    .params
                    .get("group")
                    .and_then(Value::as_str)
                    .map(JobGroup::parse)
                    .unwrap_or(JobGroup::Custom);

                self.jobs.retain(|j| j.id != id);
                self.jobs.push(JobSpec {
                    id: id.clone(),
                    name: name.clone(),
                    group,
                    program: program.clone(),
                    args,
                    working_dir: self.workspace.clone(),
                    enabled: true,
                });
                self.statuses.insert(id.clone(), JobStatus::Idle);
                Ok(json!({ "id": id, "name": name, "program": program }))
            }
            "runner.remove_job" => {
                let job_id = require_str(&request.params, "job_id")?;
                let before = self.jobs.len();
                self.jobs.retain(|j| j.id != job_id);
                self.statuses.remove(&job_id);
                Ok(json!({ "removed": self.jobs.len() < before, "job_id": job_id }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            draft("runner", SemanticRole::Document)?.with_label("Ironside Task Runner"),
        )?;
        let header = b.add_child(root, draft("runner/header", SemanticRole::Header)?)?;
        b.add_child(
            header,
            draft("runner/header/workspace", SemanticRole::Status)?
                .with_label("工作目录")
                .with_value(self.workspace.clone()),
        )?;
        b.add_child(
            header,
            draft("runner/header/concurrency", SemanticRole::Status)?
                .with_label("并发槽位")
                .with_value(format!(
                    "并发 {} · 跳过已完成={}",
                    self.max_concurrency, self.skip_succeeded
                )),
        )?;

        let list = b.add_child(
            root,
            draft("runner/jobs", SemanticRole::List)?
                .with_label(format!("作业队列 ({})", self.jobs.len())),
        )?;
        for (idx, job) in self.jobs.iter().enumerate() {
            let st = self.status_of(&job.id);
            b.add_child(
                list,
                draft(format!("runner/jobs/item-{idx}"), SemanticRole::ListItem)?
                    .with_label(format!(
                        "{} [{}] — `{}` ({})",
                        job.name,
                        job.group.label(),
                        job.command_line(),
                        st.label()
                    ))
                    .with_state(SemanticState {
                        checked: Some(job.enabled),
                        ..SemanticState::default()
                    })
                    .with_action(
                        ActionBinding::new("runner.record_status")
                            .with_trigger("press")
                            .with_default_params(json!({ "job_id": job.id, "status": "queued" })),
                    ),
            )?;
        }
        b.build()
    }
}

fn require_str(params: &Value, field: &str) -> Result<String, ActionError> {
    params
        .get(field)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .ok_or_else(|| ActionError::InvalidParams {
            reason: format!("`{field}` must be a non-empty string"),
        })
}
