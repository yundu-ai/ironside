use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    ApprovalDecision, ApprovalStatus, CapabilityPolicy, CapabilityRule, DispatchOutcome,
    HeadlessApprovalPolicy, LeaseConflictPolicy, LogicalTick, Revision,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{AgentKernel, KernelApp, KernelAppMetadata, KernelConfig};
use serde_json::{Value, json};

mod part_1;
mod part_2;

struct NotesApp {
    items: Vec<(u64, String)>,
}

impl NotesApp {
    fn sample() -> Self {
        Self {
            items: vec![(1, "Draft Architecture".into()), (2, "Write Tests".into())],
        }
    }
}

impl KernelApp for NotesApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("notes.app", "Notes", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "notes.read",
                "Read Notes",
                "Read current notes count",
                ActionRisk::Read,
                json!({ "type": "object", "additionalProperties": false }),
            ),
            ActionDescriptor::new(
                "notes.rename",
                "Rename Note",
                "Rename an existing note",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": {
                        "id": { "type": "integer", "minimum": 1 },
                        "title": { "type": "string", "minLength": 1 }
                    },
                    "required": ["id", "title"],
                    "additionalProperties": false
                }),
            ),
            ActionDescriptor::new(
                "notes.delete",
                "Delete Note",
                "Permanently delete a note",
                ActionRisk::Destructive,
                json!({
                    "type": "object",
                    "properties": { "id": { "type": "integer", "minimum": 1 } },
                    "required": ["id"],
                    "additionalProperties": false
                }),
            ),
        ]
    }

    fn validate_params(&self, request: &ActionRequest) -> Result<(), ActionError> {
        if request.action == "notes.rename" {
            let valid = request
                .params
                .get("title")
                .and_then(Value::as_str)
                .is_some_and(|s| !s.trim().is_empty());
            if !valid {
                return Err(ActionError::InvalidParams {
                    reason: "title must be non-empty".into(),
                });
            }
        }
        Ok(())
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "notes.read" => Ok(json!({ "count": self.items.len() })),
            "notes.rename" => {
                let id = request
                    .params
                    .get("id")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "missing id".into(),
                    })?;
                let title = request
                    .params
                    .get("title")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "missing title".into(),
                    })?;
                let item = self
                    .items
                    .iter_mut()
                    .find(|(item_id, _)| *item_id == id)
                    .ok_or_else(|| ActionError::ExecutionFailed {
                        reason: format!("note {id} not found"),
                    })?;
                item.1 = title.to_string();
                Ok(json!({ "id": id, "title": title }))
            }
            "notes.delete" => {
                let id = request
                    .params
                    .get("id")
                    .and_then(Value::as_u64)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "missing id".into(),
                    })?;
                let before = self.items.len();
                self.items.retain(|(item_id, _)| *item_id != id);
                if self.items.len() == before {
                    return Err(ActionError::ExecutionFailed {
                        reason: format!("note {id} not found"),
                    });
                }
                Ok(json!({ "deleted": id }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.into(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("notes")?, SemanticRole::Document)
                .with_label("Notes"),
        )?;
        let list = b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("notes/list")?, SemanticRole::List),
        )?;
        for (id, title) in &self.items {
            let item = b.add_child(
                list,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("notes/list/item:{id}"))?,
                    SemanticRole::ListItem,
                ),
            )?;
            b.add_child(
                item,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("notes/list/item:{id}/title"))?,
                    SemanticRole::TextInput,
                )
                .with_value(title.clone()),
            )?;
        }
        b.build()
    }
}

fn agent_policy() -> CapabilityPolicy {
    CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("notes.*")
            .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("notes.*")
            .with_min_risk(ActionRisk::Destructive),
        )
}
