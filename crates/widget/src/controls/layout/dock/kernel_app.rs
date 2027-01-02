//! Sans-I/O `KernelApp` adapter exposing [`super::tree::DockLayoutState`] orchestration to humans
//! and AI Agents via standard semantic `Action`s (ADR-0039 §2).

use ironside_core::agent::{ActionDescriptor, ActionError, ActionRequest, ActionRisk};
use ironside_core::semantic::{
    ActionBinding, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_kernel::{KernelApp, KernelAppMetadata};
use serde_json::{Value, json};

use super::tree::{DockDropZone, DockLayoutState};

/// Sans-I/O `KernelApp` exposing [`DockLayoutState`] orchestration to humans and AI Agents via
/// standard semantic `Action`s (`dock.focus_tab`, `dock.resize_split`, `dock.dock_panel`,
/// `dock.toggle_maximize`, `dock.toggle_collapse`).
pub struct DockWorkspaceApp {
    pub state: DockLayoutState,
}

impl DockWorkspaceApp {
    pub fn new(state: DockLayoutState) -> Self {
        Self { state }
    }
}

impl KernelApp for DockWorkspaceApp {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new(
            "ironside.dock_workspace",
            "Ironside Dock Workspace",
            "0.6.0",
        )
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                "dock.focus_tab",
                "Focus Dock Tab",
                "Activates a tab inside a dock group",
                ActionRisk::Write,
                json!({ "type": "object", "required": ["group_id", "panel_id"] }),
            ),
            ActionDescriptor::new(
                "dock.resize_split",
                "Resize Dock Split",
                "Adjusts split ratio between 0.1 and 0.9",
                ActionRisk::Write,
                json!({ "type": "object", "required": ["split_id", "ratio"] }),
            ),
            ActionDescriptor::new(
                "dock.dock_panel",
                "Dock Panel",
                "Moves a panel into a five-way drop zone of a target group",
                ActionRisk::Write,
                json!({ "type": "object", "required": ["panel_id", "target_group_id", "zone"] }),
            ),
            ActionDescriptor::new(
                "dock.toggle_maximize",
                "Toggle Maximize Panel",
                "Toggles maximized state for a panel",
                ActionRisk::Write,
                json!({ "type": "object", "required": ["panel_id"] }),
            ),
        ]
    }

    fn validate_params(&self, _request: &ActionRequest) -> Result<(), ActionError> {
        Ok(())
    }

    fn execute(&mut self, req: &ActionRequest) -> Result<Value, ActionError> {
        let p = &req.params;
        match req.action.as_str() {
            "dock.focus_tab" => {
                let g = p.get("group_id").and_then(Value::as_str).unwrap_or("");
                let pid = p.get("panel_id").and_then(Value::as_str).unwrap_or("");
                let ok = self.state.focus_tab(g, pid);
                Ok(json!({ "focused": ok }))
            }
            "dock.resize_split" => {
                let sid = p.get("split_id").and_then(Value::as_str).unwrap_or("");
                let ratio = p.get("ratio").and_then(Value::as_f64).unwrap_or(0.5) as f32;
                let ok = self.state.resize_split(sid, ratio);
                Ok(json!({ "resized": ok }))
            }
            "dock.dock_panel" => {
                let pid = p.get("panel_id").and_then(Value::as_str).unwrap_or("");
                let gid = p
                    .get("target_group_id")
                    .and_then(Value::as_str)
                    .unwrap_or("");
                let zone_str = p.get("zone").and_then(Value::as_str).unwrap_or("center");
                let zone = DockDropZone::parse(zone_str)
                    .map_err(|reason| ActionError::InvalidParams { reason })?;
                let ok = self.state.dock_panel(pid, gid, zone);
                Ok(json!({ "docked": ok }))
            }
            "dock.toggle_maximize" => {
                let pid = p.get("panel_id").and_then(Value::as_str).unwrap_or("");
                let ok = self.state.toggle_maximize(pid);
                Ok(json!({ "maximized": self.state.maximized_panel, "changed": ok }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut b = SemanticTreeBuilder::new();
        let root = b.set_root(
            SemanticNodeDraft::new(SemanticKey::new("dock")?, SemanticRole::Region)
                .with_label("Dock Workspace")
                .with_action(ActionBinding::new("dock.dock_panel")),
        )?;
        for pid in self.state.panel_ids() {
            let key = SemanticKey::new(format!("dock/panel/{pid}"))
                .unwrap_or_else(|_| SemanticKey::new("dock/panel/item").unwrap());
            b.add_child(
                root,
                SemanticNodeDraft::new(key, SemanticRole::Tab)
                    .with_label(pid)
                    .with_action(ActionBinding::new("dock.toggle_maximize")),
            )?;
        }
        b.build()
    }
}
