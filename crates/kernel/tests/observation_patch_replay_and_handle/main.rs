use ironside_core::agent::{
    ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor, ActorKind, ActorSelector,
    ApprovalDecision, CapabilityPolicy, CapabilityRule, CatchUpResponse, DispatchOutcome, Revision,
    SubtreeQuery, TraceContext,
};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticState, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{
    AgentKernel, KernelApp, KernelAppMetadata, KernelConfig, apply_rfc6902_patch,
    replay_action_log_ndjson,
};
use serde_json::{Value, json};

mod part_1;

struct InventoryApp {
    items: Vec<(u64, String)>,
    focused_id: Option<u64>,
    next_id: u64,
}

impl InventoryApp {
    fn with_items(count: u64) -> Self {
        let items = (1..=count)
            .map(|id| (id, format!("Item {id}")))
            .collect::<Vec<_>>();
        Self {
            items,
            focused_id: Some(count.min(3)),
            next_id: count + 1,
        }
    }
}

impl KernelApp for InventoryApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new("inventory.demo", "Inventory", "0.1.0")
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "inv.add",
                "Add Item",
                "Add a new inventory item",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": { "name": { "type": "string", "minLength": 1 } },
                    "required": ["name"],
                    "additionalProperties": false
                }),
            ),
            ActionDescriptor::new(
                "inv.remove",
                "Remove Item",
                "Remove an inventory item",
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

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            "inv.add" => {
                let name = request
                    .params
                    .get("name")
                    .and_then(Value::as_str)
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "missing name".into(),
                    })?;
                let id = self.next_id;
                self.next_id += 1;
                self.items.push((id, name.to_string()));
                self.focused_id = Some(id);
                Ok(json!({ "id": id, "name": name }))
            }
            "inv.remove" => {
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
                        reason: format!("item {id} not found"),
                    });
                }
                if self.focused_id == Some(id) {
                    self.focused_id = None;
                }
                Ok(json!({ "removed": id }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.into(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("inv")?, SemanticRole::Document)
                .with_label("Inventory"),
        )?;
        let list = b.add_child(
            root,
            SemanticNodeDraft::new(SemanticKey::new("inv/list")?, SemanticRole::List)
                .with_label("Items"),
        )?;
        for (id, name) in &self.items {
            let state = SemanticState {
                focused: self.focused_id == Some(*id),
                ..SemanticState::default()
            };
            b.add_child(
                list,
                SemanticNodeDraft::new(
                    SemanticKey::new(format!("inv/list/item:{id}"))?,
                    SemanticRole::ListItem,
                )
                .with_label(name.clone())
                .with_state(state),
            )?;
        }
        b.build()
    }
}

fn inv_config(window_cap: usize) -> KernelConfig {
    let policy = CapabilityPolicy::human_and_system_default()
        .with_rule(
            CapabilityRule::allow(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("inv.*")
            .with_max_risk(ActionRisk::Write),
        )
        .with_rule(
            CapabilityRule::require_approval(ActorSelector::Kind {
                kind: ActorKind::Agent,
            })
            .with_action_pattern("inv.*")
            .with_min_risk(ActionRisk::Destructive),
        );
    KernelConfig::default()
        .with_policy(policy)
        .with_human_attached(true)
        .with_summary_collapse_threshold(3)
        .with_action_log_capacity(window_cap)
}
