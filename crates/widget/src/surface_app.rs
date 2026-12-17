//! Built-in `KernelApp` adapter (`WidgetSurfaceApp`) exposing pure-component UIs to AI Agents
//! via `WidgetTree -> SemanticTree` projection and a `Send` action queue (ADR-0015 §4).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use ironside_core::agent::{ActionDescriptor, ActionError, ActionRequest, ActionRisk, Actor};
use ironside_core::semantic::{
    SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use ironside_engine::runtime::Runtime;
use ironside_kernel::{KernelApp, KernelAppMetadata, KernelHandle};
use serde_json::{Value, json};

pub const ACTION_SYNC_PROJECTION: &str = "widget.sync_projection";
pub const ACTION_PRESS: &str = "widget.press";
pub const ACTION_SET_VALUE: &str = "widget.set_value";
pub const ACTION_SELECT: &str = "widget.select";

/// Queued semantic action submitted by an Agent (or external client) for UI-thread execution.
#[derive(Debug, Clone, PartialEq)]
pub struct WidgetActionCommand {
    pub action: String,
    pub target: Option<SemanticKey>,
    pub params: Value,
}

type WakeupCallback = Box<dyn Fn() + Send + Sync>;

/// Thread-safe `Send` queue bridging `WidgetSurfaceApp` (Kernel side) and UI thread execution.
#[derive(Clone, Default)]
pub struct WidgetSurfaceQueue {
    commands: Arc<Mutex<VecDeque<WidgetActionCommand>>>,
    wakeup: Arc<Mutex<Option<WakeupCallback>>>,
}

impl WidgetSurfaceQueue {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn set_wakeup(&self, callback: impl Fn() + Send + Sync + 'static) {
        if let Ok(mut slot) = self.wakeup.lock() {
            *slot = Some(Box::new(callback));
        }
    }

    pub fn push(&self, command: WidgetActionCommand) {
        if let Ok(mut queue) = self.commands.lock() {
            queue.push_back(command);
        }
        if let Ok(slot) = self.wakeup.lock()
            && let Some(cb) = slot.as_ref()
        {
            cb();
        }
    }

    pub fn drain(&self) -> Vec<WidgetActionCommand> {
        self.commands
            .lock()
            .map(|mut q| q.drain(..).collect())
            .unwrap_or_default()
    }
}

/// Built-in [`KernelApp`] holding the latest projected [`SemanticTree`] of a pure-component UI.
pub struct WidgetSurfaceApp {
    metadata: KernelAppMetadata,
    semantic_tree: SemanticTree,
    queue: WidgetSurfaceQueue,
}

impl WidgetSurfaceApp {
    pub fn new(
        metadata: KernelAppMetadata,
        root_key: SemanticKey,
        root_label: impl Into<String>,
        queue: WidgetSurfaceQueue,
    ) -> Result<Self, SemanticTreeError> {
        let mut builder = SemanticTreeBuilder::new();
        builder.set_root(
            SemanticNodeDraft::new(root_key, SemanticRole::Document).with_label(root_label),
        )?;
        let semantic_tree = builder.build()?;
        Ok(Self {
            metadata,
            semantic_tree,
            queue,
        })
    }

    pub fn queue(&self) -> WidgetSurfaceQueue {
        self.queue.clone()
    }
}

impl KernelApp for WidgetSurfaceApp {
    fn metadata(&self) -> KernelAppMetadata {
        self.metadata.clone()
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        vec![
            ActionDescriptor::new(
                ACTION_SYNC_PROJECTION,
                "Sync Widget Projection",
                "Internal non-audited projection push from UI thread",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": { "semantic_tree": { "type": "object" } },
                    "required": ["semantic_tree"],
                    "additionalProperties": false
                }),
            )
            .with_audit(false),
            ActionDescriptor::new(
                ACTION_PRESS,
                "Press Widget",
                "Invoke press/click on a targeted semantic widget",
                ActionRisk::Write,
                json!({ "type": "object", "additionalProperties": false }),
            ),
            ActionDescriptor::new(
                ACTION_SET_VALUE,
                "Set Widget Value",
                "Set text or scalar value on a targeted semantic widget",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": { "value": { "type": "string" } },
                    "required": ["value"],
                    "additionalProperties": false
                }),
            ),
            ActionDescriptor::new(
                ACTION_SELECT,
                "Select Widget Option",
                "Select an option or tab on a targeted semantic widget",
                ActionRisk::Write,
                json!({
                    "type": "object",
                    "properties": { "value": { "type": "string" } },
                    "required": ["value"],
                    "additionalProperties": false
                }),
            ),
        ]
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        match request.action.as_str() {
            ACTION_SYNC_PROJECTION => {
                let raw = request
                    .params
                    .get("semantic_tree")
                    .cloned()
                    .ok_or_else(|| ActionError::InvalidParams {
                        reason: "missing `semantic_tree`".into(),
                    })?;
                let mut next_tree: SemanticTree =
                    serde_json::from_value(raw).map_err(|err| ActionError::InvalidParams {
                        reason: format!("invalid semantic_tree payload: {err}"),
                    })?;
                next_tree.validate_and_reindex().map_err(|err| {
                    ActionError::InvalidSemanticTree {
                        reason: err.to_string(),
                    }
                })?;
                self.semantic_tree = next_tree;
                Ok(json!({ "synced": true }))
            }
            ACTION_PRESS | ACTION_SET_VALUE | ACTION_SELECT => {
                self.queue.push(WidgetActionCommand {
                    action: request.action.clone(),
                    target: request.target.clone(),
                    params: request.params.clone(),
                });
                Ok(json!({ "queued": true }))
            }
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        Ok(self.semantic_tree.clone())
    }
}

/// UI-thread coordinator syncing a [`Runtime`] projection into a [`KernelHandle`] backed by
/// [`WidgetSurfaceApp`] and draining queued Agent actions.
pub struct WidgetSurfaceBridge {
    handle: KernelHandle,
    queue: WidgetSurfaceQueue,
    root_key: SemanticKey,
    root_label: String,
    last_projected: Option<SemanticTree>,
}

impl WidgetSurfaceBridge {
    pub fn new(
        handle: KernelHandle,
        queue: WidgetSurfaceQueue,
        root_key: SemanticKey,
        root_label: impl Into<String>,
    ) -> Self {
        Self {
            handle,
            queue,
            root_key,
            root_label: root_label.into(),
            last_projected: None,
        }
    }

    /// Projects `runtime` into a `SemanticTree` and pushes it via the non-audited
    /// `widget.sync_projection` action when changed. Returns `Ok(true)` if a sync was pushed.
    pub fn sync_from_runtime(&mut self, runtime: &Runtime) -> Result<bool, ActionError> {
        let Some(projected) = runtime
            .project_semantic_tree(self.root_key.clone(), self.root_label.clone())
            .map_err(|err| ActionError::InvalidSemanticTree {
                reason: err.to_string(),
            })?
        else {
            return Ok(false);
        };
        if self.last_projected.as_ref() == Some(&projected) {
            return Ok(false);
        }
        let payload =
            serde_json::to_value(&projected).map_err(|err| ActionError::ExecutionFailed {
                reason: format!("serialize projected semantic tree: {err}"),
            })?;
        self.handle
            .dispatch(ActionRequest::new(
                Actor::system("ui-surface"),
                ACTION_SYNC_PROJECTION,
                json!({ "semantic_tree": payload }),
            ))
            .wait()?;
        self.last_projected = Some(projected);
        Ok(true)
    }

    pub fn drain_actions(&self) -> Vec<WidgetActionCommand> {
        self.queue.drain()
    }

    pub fn handle(&self) -> &KernelHandle {
        &self.handle
    }
}
