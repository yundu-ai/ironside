//! Headless Agent-First Todo `KernelApp` implementation.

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

use super::state::{TodoFilter, TodoItem};

const SCHEMA_DRAFT_2020_12: &str = "https://json-schema.org/draft/2020-12/schema";

/// Single-source-of-truth Todo `KernelApp` shared by headless MCP/CLI agents and UI surfaces.
#[derive(Debug, Clone)]
pub struct TodoKernelApp {
    items: Vec<TodoItem>,
    next_id: u64,
    filter: TodoFilter,
}

impl TodoKernelApp {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            next_id: 1,
            filter: TodoFilter::All,
        }
    }

    pub fn with_sample_items() -> Self {
        Self {
            items: vec![
                TodoItem {
                    id: 1,
                    title: "体验 Ironside Agent Kernel".to_string(),
                    completed: false,
                },
                TodoItem {
                    id: 2,
                    title: "验证人机协同审批闭环".to_string(),
                    completed: true,
                },
            ],
            next_id: 3,
            filter: TodoFilter::All,
        }
    }

    pub fn items(&self) -> &[TodoItem] {
        &self.items
    }

    pub const fn filter(&self) -> TodoFilter {
        self.filter
    }

    fn find_item_mut(&mut self, id: u64) -> Result<&mut TodoItem, ActionError> {
        self.items
            .iter_mut()
            .find(|i| i.id == id)
            .ok_or_else(|| ActionError::ExecutionFailed {
                reason: format!("todo {id} not found"),
            })
    }
}

impl Default for TodoKernelApp {
    fn default() -> Self {
        Self::new()
    }
}

/// Default governance policy for the Todo app:
/// - Humans and system actors are allowed by default.
/// - Agents may execute `todo.*` actions up to [`ActionRisk::Write`].
/// - Destructive agent actions (`todo.delete`, `todo.clear_completed`) require native approval.
pub fn todo_default_kernel_config() -> KernelConfig {
    let agent = ActorSelector::Kind {
        kind: ActorKind::Agent,
    };
    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(agent.clone())
                .with_action_pattern("todo.*")
                .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(agent)
                .with_action_pattern("todo.*")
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

impl KernelApp for TodoKernelApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("ironside.todo", "Ironside Todo", env!("CARGO_PKG_VERSION"))
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        let id_prop = || json!({ "type": "integer", "minimum": 1 });
        let title_prop = || json!({ "type": "string", "minLength": 1 });
        vec![
            ActionDescriptor::new(
                "todo.add",
                "Add Todo",
                "Create a new todo item with a non-empty title",
                ActionRisk::Write,
                object_schema(json!({ "title": title_prop() }), &["title"]),
            )
            .with_output_schema(object_schema(
                json!({ "id": id_prop(), "title": title_prop() }),
                &["id", "title"],
            )),
            ActionDescriptor::new(
                "todo.toggle",
                "Toggle Todo",
                "Toggle completion status of a todo item by id",
                ActionRisk::Write,
                object_schema(json!({ "id": id_prop() }), &["id"]),
            ),
            ActionDescriptor::new(
                "todo.rename",
                "Rename Todo",
                "Rename an existing todo item",
                ActionRisk::Write,
                object_schema(
                    json!({ "id": id_prop(), "title": title_prop() }),
                    &["id", "title"],
                ),
            ),
            ActionDescriptor::new(
                "todo.set_filter",
                "Set Filter",
                "Switch active todo list filter (all, active, done)",
                ActionRisk::Write,
                object_schema(
                    json!({ "filter": { "type": "string", "enum": ["all", "active", "done"] } }),
                    &["filter"],
                ),
            ),
            ActionDescriptor::new(
                "todo.delete",
                "Delete Todo",
                "Permanently delete a todo item by id",
                ActionRisk::Destructive,
                object_schema(json!({ "id": id_prop() }), &["id"]),
            ),
            ActionDescriptor::new(
                "todo.clear_completed",
                "Clear Completed",
                "Permanently delete all completed todo items",
                ActionRisk::Destructive,
                object_schema(json!({}), &[]),
            ),
        ]
    }

    fn validate_params(&self, request: &ActionRequest) -> Result<(), ActionError> {
        match request.action.as_str() {
            "todo.add" | "todo.rename" => {
                require_title(&request.params)?;
            }
            "todo.set_filter"
                if !matches!(
                    request.params.get("filter").and_then(Value::as_str),
                    Some("all" | "active" | "done")
                ) =>
            {
                return Err(ActionError::InvalidParams {
                    reason: "filter must be one of `all`, `active`, `done`".to_string(),
                });
            }
            _ => {}
        }
        Ok(())
    }

    fn affected_targets(&self, request: &ActionRequest) -> Vec<SemanticKey> {
        let mut keys: Vec<SemanticKey> = request.target.iter().cloned().collect();
        match request.action.as_str() {
            "todo.add" => {
                if let Ok(key) = SemanticKey::new("todo/input") {
                    keys.push(key);
                }
            }
            "todo.toggle" | "todo.rename" | "todo.delete" => {
                if let Some(id) = request.params.get("id").and_then(Value::as_u64)
                    && let Ok(key) = SemanticKey::new(format!("todo/list/item:{id}"))
                {
                    keys.push(key);
                }
            }
            "todo.clear_completed" => {
                for item in self.items.iter().filter(|i| i.completed) {
                    if let Ok(key) = SemanticKey::new(format!("todo/list/item:{}", item.id)) {
                        keys.push(key);
                    }
                }
            }
            _ => {}
        }
        keys
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "todo.add" => {
                let title = require_title(&request.params)?;
                let id = self.next_id;
                self.next_id += 1;
                self.items.push(TodoItem {
                    id,
                    title: title.clone(),
                    completed: false,
                });
                Ok(json!({ "id": id, "title": title }))
            }
            "todo.toggle" => {
                let id = require_id(&request.params)?;
                let item = self.find_item_mut(id)?;
                item.completed = !item.completed;
                Ok(json!({ "id": id, "completed": item.completed }))
            }
            "todo.rename" => {
                let id = require_id(&request.params)?;
                let title = require_title(&request.params)?;
                self.find_item_mut(id)?.title = title.clone();
                Ok(json!({ "id": id, "title": title }))
            }
            "todo.set_filter" => {
                let filter_str = request
                    .params
                    .get("filter")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "missing filter".into(),
                    })?;
                self.filter = match filter_str {
                    "all" => TodoFilter::All,
                    "active" => TodoFilter::Active,
                    "done" => TodoFilter::Done,
                    other => {
                        return Err(ActionError::InvalidParams {
                            reason: format!("unknown filter `{other}`"),
                        });
                    }
                };
                Ok(json!({ "filter": filter_str }))
            }
            "todo.delete" => {
                let id = require_id(&request.params)?;
                let before = self.items.len();
                self.items.retain(|i| i.id != id);
                if self.items.len() == before {
                    return Err(ActionError::ExecutionFailed {
                        reason: format!("todo {id} not found"),
                    });
                }
                Ok(json!({ "deleted": id }))
            }
            "todo.clear_completed" => {
                let before = self.items.len();
                self.items.retain(|i| !i.completed);
                Ok(json!({ "removed": before - self.items.len() }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root =
            b.set_root(draft("todo", SemanticRole::Document)?.with_label("Ironside Todo"))?;
        let remaining = self.items.iter().filter(|i| !i.completed).count();

        let header = b.add_child(root, draft("todo/header", SemanticRole::Header)?)?;
        b.add_child(
            header,
            draft("todo/header/title", SemanticRole::Heading)?.with_label("协同待办"),
        )?;
        b.add_child(
            header,
            draft("todo/header/remaining", SemanticRole::Status)?
                .with_label("待办")
                .with_value(remaining.to_string()),
        )?;

        b.add_child(
            root,
            draft("todo/input", SemanticRole::TextInput)?
                .with_label("输入待办后按 Enter 添加")
                .with_action(
                    ActionBinding::new("todo.add")
                        .with_trigger("submit")
                        .with_default_params(json!({ "title": "" })),
                ),
        )?;

        let filters = b.add_child(root, draft("todo/filters", SemanticRole::TabList)?)?;
        for (slug, label, variant) in [
            ("all", "全部 All", TodoFilter::All),
            ("active", "未完成 Active", TodoFilter::Active),
            ("done", "已完成 Done", TodoFilter::Done),
        ] {
            b.add_child(
                filters,
                draft(&format!("todo/filters/{slug}"), SemanticRole::Tab)?
                    .with_label(label)
                    .with_state(SemanticState {
                        selected: self.filter == variant,
                        ..SemanticState::default()
                    })
                    .with_action(
                        ActionBinding::new("todo.set_filter")
                            .with_trigger("press")
                            .with_default_params(json!({ "filter": slug })),
                    ),
            )?;
        }
        b.add_child(
            filters,
            draft("todo/actions/clear_completed", SemanticRole::Button)?
                .with_label("清理已完成")
                .with_action(
                    ActionBinding::new("todo.clear_completed")
                        .with_trigger("press")
                        .with_default_params(json!({})),
                ),
        )?;

        let list = b.add_child(
            root,
            draft("todo/list", SemanticRole::List)?.with_label("待办列表"),
        )?;
        for item in self.items.iter().filter(|item| match self.filter {
            TodoFilter::All => true,
            TodoFilter::Active => !item.completed,
            TodoFilter::Done => item.completed,
        }) {
            let row = b.add_child(
                list,
                draft(
                    &format!("todo/list/item:{}", item.id),
                    SemanticRole::ListItem,
                )?,
            )?;
            b.add_child(
                row,
                draft(
                    &format!("todo/list/item:{}/toggle", item.id),
                    SemanticRole::Checkbox,
                )?
                .with_label(item.title.clone())
                .with_state(SemanticState {
                    checked: Some(item.completed),
                    ..SemanticState::default()
                })
                .with_action(
                    ActionBinding::new("todo.toggle")
                        .with_trigger("press")
                        .with_default_params(json!({ "id": item.id })),
                ),
            )?;
            b.add_child(
                row,
                draft(
                    &format!("todo/list/item:{}/delete", item.id),
                    SemanticRole::Button,
                )?
                .with_label("删")
                .with_action(
                    ActionBinding::new("todo.delete")
                        .with_trigger("press")
                        .with_default_params(json!({ "id": item.id })),
                ),
            )?;
        }

        b.build()
    }
}

fn draft(key: &str, role: SemanticRole) -> Result<SemanticNodeDraft, SemanticTreeError> {
    Ok(SemanticNodeDraft::new(SemanticKey::new(key)?, role))
}

fn require_title(params: &Value) -> Result<String, ActionError> {
    params
        .get("title")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToString::to_string)
        .ok_or_else(|| ActionError::InvalidParams {
            reason: "title must be a non-empty string".to_string(),
        })
}

fn require_id(params: &Value) -> Result<u64, ActionError> {
    params
        .get("id")
        .and_then(Value::as_u64)
        .filter(|&id| id >= 1)
        .ok_or_else(|| ActionError::InvalidParams {
            reason: "id must be a positive integer".into(),
        })
}
