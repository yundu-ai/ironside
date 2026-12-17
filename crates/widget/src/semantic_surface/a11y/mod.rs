//! Deterministic accessibility projection and assistive-action dispatch backed by
//! `KernelSurface`, `Runtime`, and `LayoutTree`.

mod actions;
#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::fmt;

use ironside_core::a11y::{
    A11yActionKind, A11yNodeId, A11yProjectionInput, A11ySnapshotDto, AccessibilityTree,
    AccessibilityTreeUpdate, Role,
};
use ironside_core::agent::{ActionError, ApprovalId, ApprovalStatus, DispatchOutcome};
use ironside_core::geometry::Rect;
use ironside_core::semantic::SemanticKey;
use ironside_core::types::WidgetId;
use ironside_core::widget::{Widget, WidgetKind};

type WidgetMap<V> = std::collections::HashMap<WidgetId, V>;

use ironside_engine::layout::LayoutTree;
use ironside_engine::runtime::Runtime;

use super::KernelSurfaceSync;

pub use actions::SemanticA11yDispatcher;

/// Spec-compatible alias for [`A11yDispatchResult`].
pub type A11yActionResult = A11yDispatchResult;
/// Spec-compatible alias for [`A11yDispatchError`].
pub type A11yActionError = A11yDispatchError;

/// Structured outcome produced when an assistive action is routed into `AgentKernel`.
#[derive(Debug, Clone, PartialEq)]
pub enum A11yDispatchResult {
    FocusChanged {
        focused_key: Option<SemanticKey>,
        lease_acquired: bool,
    },
    DraftUpdated {
        target: SemanticKey,
        value: String,
        dispatched: Option<DispatchOutcome>,
    },
    ActionDispatched {
        target: SemanticKey,
        action: String,
        outcome: DispatchOutcome,
    },
    ApprovalDecided {
        approval_id: ApprovalId,
        approved: bool,
        status: ApprovalStatus,
    },
}

/// Structured error returned when an assistive action cannot be bound or is rejected by governance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum A11yDispatchError {
    TargetNotFound {
        target_id: Option<A11yNodeId>,
        target_key: Option<SemanticKey>,
    },
    NodeNotInteractive {
        target: SemanticKey,
        action: A11yActionKind,
        reason: String,
    },
    UnsupportedAction {
        target: SemanticKey,
        action: A11yActionKind,
        reason: String,
    },
    InvalidPayload {
        target: SemanticKey,
        action: A11yActionKind,
        reason: String,
    },
    Kernel(ActionError),
}

impl fmt::Display for A11yDispatchError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TargetNotFound {
                target_id,
                target_key,
            } => write!(
                f,
                "a11y target not found (id={target_id:?}, key={target_key:?})"
            ),
            Self::NodeNotInteractive {
                target,
                action,
                reason,
            } => write!(f, "node `{target}` cannot accept {action:?}: {reason}"),
            Self::UnsupportedAction {
                target,
                action,
                reason,
            } => write!(
                f,
                "unsupported a11y action {action:?} on `{target}`: {reason}"
            ),
            Self::InvalidPayload {
                target,
                action,
                reason,
            } => write!(f, "invalid payload for {action:?} on `{target}`: {reason}"),
            Self::Kernel(err) => write!(f, "kernel rejected a11y action: {err}"),
        }
    }
}

impl std::error::Error for A11yDispatchError {}

impl From<ActionError> for A11yDispatchError {
    fn from(err: ActionError) -> Self {
        Self::Kernel(err)
    }
}

#[derive(Default)]
struct WidgetBindings {
    bounds_by_key: BTreeMap<SemanticKey, Rect<f32>>,
    widget_id_by_key: BTreeMap<SemanticKey, WidgetId>,
    key_by_widget_id: WidgetMap<SemanticKey>,
}

/// Projects `KernelSurface` semantic state + Taffy `ComputedGeometry` into an [`AccessibilityTree`]
/// and computes minimal incremental [`AccessibilityTreeUpdate`] deltas across frames.
#[derive(Default)]
pub struct SemanticA11yProjector {
    last_tree: Option<AccessibilityTree>,
    bindings: WidgetBindings,
}

impl SemanticA11yProjector {
    pub fn new() -> Self {
        Self::default()
    }

    /// Clears the cached baseline so the next [`Self::project_update`] emits a full tree.
    pub fn reset(&mut self) {
        self.last_tree = None;
    }

    pub fn current_tree(&self) -> Option<&AccessibilityTree> {
        self.last_tree.as_ref()
    }

    /// Returns the last projected snapshot DTO if at least one projection has run.
    pub fn snapshot(&self) -> Option<A11ySnapshotDto> {
        self.last_tree.as_ref().map(A11ySnapshotDto::from)
    }

    pub fn bounds_by_key(&self) -> &BTreeMap<SemanticKey, Rect<f32>> {
        &self.bindings.bounds_by_key
    }

    pub fn widget_id_for_key(&self, key: &SemanticKey) -> Option<WidgetId> {
        self.bindings.widget_id_by_key.get(key).copied()
    }

    pub fn semantic_key_for_widget(&self, widget_id: WidgetId) -> Option<&SemanticKey> {
        self.bindings.key_by_widget_id.get(&widget_id)
    }

    /// Resolves a target [`SemanticKey`] from an explicit key or a projected [`A11yNodeId`].
    pub fn resolve_key(
        &self,
        target_id: Option<A11yNodeId>,
        target_key: Option<&SemanticKey>,
    ) -> Option<SemanticKey> {
        if let Some(key) = target_key {
            return Some(key.clone());
        }
        target_id.and_then(|id| {
            self.last_tree
                .as_ref()
                .and_then(|tree| tree.semantic_key_of_id(id))
                .cloned()
        })
    }

    /// Computes a fresh non-mutating [`AccessibilityTree`] from the current kernel snapshot,
    /// runtime focus, and computed layout geometry.
    pub fn project_snapshot(
        &self,
        sync: &KernelSurfaceSync,
        runtime: &Runtime,
        layout: &LayoutTree,
        scale_factor: f32,
    ) -> AccessibilityTree {
        let bindings = collect_widget_bindings(runtime, layout);
        build_accessibility_tree(sync, runtime, &bindings, scale_factor)
    }

    /// Collects latest widget geometry bindings, projects the next [`AccessibilityTree`], updates
    /// the cached baseline, and returns `Some(update)` only when meaningful changes occurred (or
    /// when `force_full` / scale changes require a full tree).
    pub fn project_update(
        &mut self,
        sync: &KernelSurfaceSync,
        runtime: &Runtime,
        layout: &LayoutTree,
        scale_factor: f32,
        force_full: bool,
    ) -> Option<AccessibilityTreeUpdate> {
        self.bindings = collect_widget_bindings(runtime, layout);
        let next = build_accessibility_tree(sync, runtime, &self.bindings, scale_factor);

        let scale_changed = self
            .last_tree
            .as_ref()
            .is_some_and(|prev| (prev.scale_factor - next.scale_factor).abs() > f32::EPSILON);
        let prev = if force_full || scale_changed {
            None
        } else {
            self.last_tree.as_ref()
        };

        let update = AccessibilityTree::diff(prev, &next);
        self.last_tree = Some(next);
        (!update.is_empty()).then_some(update)
    }
}

fn build_accessibility_tree(
    sync: &KernelSurfaceSync,
    runtime: &Runtime,
    bindings: &WidgetBindings,
    scale_factor: f32,
) -> AccessibilityTree {
    let view_ctx = sync.view_context();
    let snap = view_ctx.snapshot();
    let notice = view_ctx.last_notice();
    let focused_key = resolve_focused_key(sync, runtime, &bindings.key_by_widget_id);

    let input = A11yProjectionInput::new(&snap.semantic_tree)
        .with_revision(snap.revision)
        .with_scale_factor(scale_factor)
        .with_bounds(&bindings.bounds_by_key)
        .with_focused_key(focused_key.as_ref())
        .with_pending_approvals(&snap.pending_approvals)
        .with_last_notice(notice.as_deref());

    let mut tree = AccessibilityTree::project(input);
    apply_input_drafts(&mut tree, &view_ctx.drafts_snapshot());
    tree
}

fn apply_input_drafts(tree: &mut AccessibilityTree, drafts: &BTreeMap<SemanticKey, String>) {
    if drafts.is_empty() {
        return;
    }
    for node in &mut tree.nodes {
        if matches!(node.role, Role::TextInput | Role::TextField)
            && let Some(key) = &node.semantic_key
            && let Some(draft) = drafts.get(key)
        {
            node.value = Some(draft.clone());
        }
    }
    if let Some(root) = &mut tree.root
        && matches!(root.role, Role::TextInput | Role::TextField)
        && let Some(key) = &root.semantic_key
        && let Some(draft) = drafts.get(key)
    {
        root.value = Some(draft.clone());
    }
}

fn resolve_focused_key(
    sync: &KernelSurfaceSync,
    runtime: &Runtime,
    key_by_widget_id: &WidgetMap<SemanticKey>,
) -> Option<SemanticKey> {
    if let Some(focused_id) = runtime.focused_widget()
        && let Some(tree) = runtime.widget_tree()
    {
        let mut cursor = Some(focused_id);
        while let Some(id) = cursor {
            if let Some(key) = key_by_widget_id.get(&id) {
                return Some(key.clone());
            }
            cursor = tree.get(id).and_then(Widget::parent);
        }
    }
    sync.focused_key()
}

pub(super) fn find_widget_id_for_key(runtime: &Runtime, target: &SemanticKey) -> Option<WidgetId> {
    let tree = runtime.widget_tree()?;
    let mut best: Option<WidgetId> = None;
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let Some(widget) = tree.get(id) else {
            continue;
        };
        if widget.semantic_key() == Some(target) {
            best = match best {
                None => Some(id),
                Some(prev) if should_prefer_widget(runtime, tree, prev, id, widget) => Some(id),
                some => some,
            };
        }
        for &child_id in widget.children().iter().rev() {
            stack.push(child_id);
        }
    }
    best
}

fn collect_widget_bindings(runtime: &Runtime, layout: &LayoutTree) -> WidgetBindings {
    let mut bindings = WidgetBindings::default();
    let Some(tree) = runtime.widget_tree() else {
        return bindings;
    };

    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let Some(widget) = tree.get(id) else {
            continue;
        };
        if let Some(key) = widget.semantic_key() {
            bindings.key_by_widget_id.insert(id, key.clone());
            let update_widget = match bindings.widget_id_by_key.get(key) {
                None => true,
                Some(&prev) => should_prefer_widget(runtime, tree, prev, id, widget),
            };
            if update_widget {
                bindings.widget_id_by_key.insert(key.clone(), id);
            }
            if let Some(geom) = layout.geometry(id) {
                let prev_empty = bindings
                    .bounds_by_key
                    .get(key)
                    .is_none_or(|r| r.width <= 0.0 || r.height <= 0.0);
                if prev_empty || (geom.rect.width > 0.0 && geom.rect.height > 0.0) {
                    bindings.bounds_by_key.insert(key.clone(), geom.rect);
                }
            }
        }
        for &child_id in widget.children().iter().rev() {
            stack.push(child_id);
        }
    }
    bindings
}

fn should_prefer_widget(
    runtime: &Runtime,
    tree: &ironside_core::widget::WidgetTree,
    existing: WidgetId,
    candidate: WidgetId,
    candidate_widget: &Widget,
) -> bool {
    if !runtime.is_focusable(existing) && runtime.is_focusable(candidate) {
        return true;
    }
    matches!(
        tree.get(existing).map(Widget::kind),
        Some(WidgetKind::Component)
    ) && !matches!(candidate_widget.kind(), WidgetKind::Component)
}

pub(super) fn unsupported(
    target: &SemanticKey,
    action: A11yActionKind,
    reason: &str,
) -> A11yDispatchError {
    A11yDispatchError::UnsupportedAction {
        target: target.clone(),
        action,
        reason: reason.to_string(),
    }
}

pub(super) fn invalid_payload(
    target: &SemanticKey,
    action: A11yActionKind,
    reason: &str,
) -> A11yDispatchError {
    A11yDispatchError::InvalidPayload {
        target: target.clone(),
        action,
        reason: reason.to_string(),
    }
}

pub(super) fn find_binding<'a>(
    node: &'a ironside_core::semantic::SemanticNode,
    triggers: &[&str],
) -> Option<&'a ironside_core::semantic::ActionBinding> {
    node.actions.iter().find(|b| {
        b.trigger
            .as_deref()
            .is_some_and(|t| triggers.iter().any(|wanted| t.eq_ignore_ascii_case(wanted)))
    })
}

pub(super) fn build_numeric_params(
    binding: &ironside_core::semantic::ActionBinding,
    numeric: f64,
) -> serde_json::Value {
    let mut base = binding
        .default_params
        .clone()
        .unwrap_or_else(|| serde_json::json!({ "value": numeric }));
    let number = serde_json::Number::from_f64(numeric)
        .map(serde_json::Value::Number)
        .unwrap_or_else(|| serde_json::json!(0));
    if let Some(obj) = base.as_object_mut() {
        let field = obj
            .iter()
            .find_map(|(k, v)| v.is_number().then(|| k.clone()))
            .or_else(|| {
                ["value", "level", "volume", "position"]
                    .into_iter()
                    .find(|k| obj.contains_key(*k))
                    .map(ToString::to_string)
            })
            .unwrap_or_else(|| "value".to_string());
        obj.insert(field, number);
        base
    } else {
        serde_json::json!({ "value": number })
    }
}
