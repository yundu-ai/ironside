use std::collections::BTreeMap;

use crate::agent::{ApprovalId, ApprovalRecord, ApprovalStatus, Revision};
use crate::geometry::Rect;
use crate::semantic::{
    LiveRegionPoliteness, NodeId, SemanticKey, SemanticNode, SemanticPayload, SemanticRole,
    SemanticTree,
};
use crate::types::WidgetId;

use super::{A11yActionKind, A11yNodeId, AccessibilityTree, AccessibleNode, Role, State};

/// Reserved synthetic namespace root key for native pending-approval announcements and controls.
pub const APPROVALS_ROOT_KEY: &str = "_ironside/approvals";
/// Reserved synthetic key for transient status notices surfaced by the rendering surface.
pub const NOTICE_KEY: &str = "_ironside/notice";

/// Returns the reserved synthetic `SemanticKey` for an approval group (`_ironside/approvals/approval:{id}`).
pub fn approval_item_key(id: ApprovalId) -> SemanticKey {
    SemanticKey::new(format!("{APPROVALS_ROOT_KEY}/approval:{}", id.value()))
        .expect("synthetic approval item key is always valid")
}

/// Returns the reserved synthetic `SemanticKey` for an approval action button (`approve` or `reject`).
pub fn approval_action_key(id: ApprovalId, verb: &str) -> SemanticKey {
    SemanticKey::new(format!(
        "{APPROVALS_ROOT_KEY}/approval:{}/{verb}",
        id.value()
    ))
    .expect("synthetic approval action key is always valid")
}

/// Parses `_ironside/approvals/approval:{id}/{approve|reject}` into `(ApprovalId, is_approve)`.
pub fn parse_approval_action_key(key: &SemanticKey) -> Option<(ApprovalId, bool)> {
    let rest = key
        .as_str()
        .strip_prefix(APPROVALS_ROOT_KEY)?
        .strip_prefix('/')?;
    let (item_seg, verb) = rest.split_once('/')?;
    let raw_id = item_seg.strip_prefix("approval:")?;
    let id = raw_id.parse::<u64>().ok()?;
    match verb {
        "approve" => Some((ApprovalId::new(id), true)),
        "reject" => Some((ApprovalId::new(id), false)),
        _ => None,
    }
}

/// Inputs required for deterministic zero-parallel-state accessibility projection.
pub struct A11yProjectionInput<'a> {
    pub tree: &'a SemanticTree,
    pub revision: Revision,
    pub scale_factor: f32,
    pub bounds_by_key: &'a BTreeMap<SemanticKey, Rect>,
    pub focused_key: Option<&'a SemanticKey>,
    pub pending_approvals: &'a [ApprovalRecord],
    pub last_notice: Option<&'a str>,
}

static EMPTY_BOUNDS: BTreeMap<SemanticKey, Rect> = BTreeMap::new();

impl<'a> A11yProjectionInput<'a> {
    pub fn new(tree: &'a SemanticTree) -> Self {
        Self {
            tree,
            revision: Revision::new(0),
            scale_factor: 1.0,
            bounds_by_key: &EMPTY_BOUNDS,
            focused_key: None,
            pending_approvals: &[],
            last_notice: None,
        }
    }

    pub fn with_revision(mut self, revision: Revision) -> Self {
        self.revision = revision;
        self
    }

    pub fn with_scale_factor(mut self, scale_factor: f32) -> Self {
        self.scale_factor = if scale_factor.is_finite() && scale_factor > 0.0 {
            scale_factor
        } else {
            1.0
        };
        self
    }

    pub fn with_bounds(mut self, bounds_by_key: &'a BTreeMap<SemanticKey, Rect>) -> Self {
        self.bounds_by_key = bounds_by_key;
        self
    }

    pub fn with_focused_key(mut self, focused_key: Option<&'a SemanticKey>) -> Self {
        self.focused_key = focused_key;
        self
    }

    pub fn with_pending_approvals(mut self, pending_approvals: &'a [ApprovalRecord]) -> Self {
        self.pending_approvals = pending_approvals;
        self
    }

    pub fn with_last_notice(mut self, last_notice: Option<&'a str>) -> Self {
        self.last_notice = last_notice;
        self
    }
}

struct StableIdAllocator {
    id_to_key: BTreeMap<A11yNodeId, SemanticKey>,
    key_to_id: BTreeMap<SemanticKey, A11yNodeId>,
}

impl StableIdAllocator {
    fn new() -> Self {
        Self {
            id_to_key: BTreeMap::new(),
            key_to_id: BTreeMap::new(),
        }
    }

    fn allocate(&mut self, key: &SemanticKey) -> A11yNodeId {
        if let Some(&existing) = self.key_to_id.get(key) {
            return existing;
        }
        let mut candidate = A11yNodeId::from_semantic_key(key);
        while self.id_to_key.contains_key(&candidate) {
            candidate = candidate.next_probe();
        }
        self.id_to_key.insert(candidate, key.clone());
        self.key_to_id.insert(key.clone(), candidate);
        candidate
    }
}

impl AccessibilityTree {
    /// Deterministically projects a [`SemanticTree`] + computed layout bounds + pending approvals
    /// into a complete [`AccessibilityTree`] with stable [`A11yNodeId`]s.
    pub fn project(input: A11yProjectionInput<'_>) -> Self {
        let mut allocator = StableIdAllocator::new();

        // Allocate stable IDs in deterministic sorted SemanticKey order so collision probing
        // never depends on transient `SemanticTreeBuilder` NodeId insertion order.
        let mut sorted_keys: Vec<(&SemanticKey, NodeId)> = input
            .tree
            .nodes()
            .values()
            .map(|node| (&node.key, node.id))
            .collect();
        sorted_keys.sort_by_key(|(a, _)| *a);

        let mut node_id_map: BTreeMap<NodeId, A11yNodeId> = BTreeMap::new();
        for (key, node_id) in sorted_keys {
            let stable_id = allocator.allocate(key);
            node_id_map.insert(node_id, stable_id);
        }

        let mut nodes: Vec<AccessibleNode> = Vec::with_capacity(input.tree.len() + 8);
        let mut focus_id: Option<A11yNodeId> = None;

        // Emit nodes in deterministic preorder starting from root.
        emit_semantic_subtree(
            input.tree,
            input.tree.root_id(),
            &node_id_map,
            input.bounds_by_key,
            input.focused_key,
            &mut focus_id,
            &mut nodes,
        );

        let root_a11y_id = node_id_map.get(&input.tree.root_id()).copied();

        // Append synthetic `_ironside/approvals` and `_ironside/notice` subtrees under root.
        let mut synthetic_root_children: Vec<A11yNodeId> = Vec::new();
        let active_pending: Vec<&ApprovalRecord> = input
            .pending_approvals
            .iter()
            .filter(|rec| rec.status == ApprovalStatus::Pending)
            .collect();

        if !active_pending.is_empty() {
            let approvals_id = append_approvals_subtree(
                &active_pending,
                input.bounds_by_key,
                input.focused_key,
                &mut allocator,
                &mut focus_id,
                &mut nodes,
            );
            synthetic_root_children.push(approvals_id);
        }

        if let Some(notice) = input.last_notice.filter(|s| !s.trim().is_empty()) {
            let notice_key = SemanticKey::new(NOTICE_KEY).expect("valid synthetic notice key");
            let notice_id = allocator.allocate(&notice_key);
            let bounds = input
                .bounds_by_key
                .get(&notice_key)
                .copied()
                .unwrap_or_else(Rect::zero);
            nodes.push(AccessibleNode {
                id: notice_id,
                widget_id: WidgetId(notice_id.0),
                semantic_key: Some(notice_key),
                role: Role::Status,
                label: Some(notice.to_string()),
                value: None,
                description: None,
                state: State {
                    live_region: LiveRegionPoliteness::Polite,
                    ..State::default()
                },
                children: Vec::new(),
                child_ids: Vec::new(),
                bounds,
                supported_actions: Vec::new(),
            });
            synthetic_root_children.push(notice_id);
        }

        if !synthetic_root_children.is_empty()
            && let Some(root_id) = root_a11y_id
            && let Some(root_node) = nodes.iter_mut().find(|n| n.id == root_id)
        {
            for child_id in synthetic_root_children {
                root_node.child_ids.push(child_id);
                root_node.children.push(WidgetId(child_id.0));
            }
        }

        // Ensure focus_id exists in projected tree; fall back to root if none specified.
        let resolved_focus = focus_id
            .filter(|fid| nodes.iter().any(|n| n.id == *fid))
            .or_else(|| {
                input
                    .focused_key
                    .and_then(|k| allocator.key_to_id.get(k).copied())
            });

        let root = root_a11y_id.and_then(|rid| nodes.iter().find(|n| n.id == rid).cloned());

        Self {
            revision: input.revision,
            scale_factor: input.scale_factor,
            root_id: root_a11y_id,
            focus_id: resolved_focus,
            root,
            nodes,
            semantic_keys: allocator.id_to_key,
            key_to_id: allocator.key_to_id,
        }
    }
}

fn emit_semantic_subtree(
    tree: &SemanticTree,
    node_id: NodeId,
    id_map: &BTreeMap<NodeId, A11yNodeId>,
    bounds_by_key: &BTreeMap<SemanticKey, Rect>,
    focused_key: Option<&SemanticKey>,
    focus_id: &mut Option<A11yNodeId>,
    out: &mut Vec<AccessibleNode>,
) {
    let Some(node) = tree.get(node_id) else {
        return;
    };
    let Some(&stable_id) = id_map.get(&node_id) else {
        return;
    };

    let child_ids: Vec<A11yNodeId> = node
        .children
        .iter()
        .filter_map(|cid| id_map.get(cid).copied())
        .collect();
    let child_widget_ids: Vec<WidgetId> = child_ids.iter().map(|cid| WidgetId(cid.0)).collect();

    let mut state = State::from(&node.state);
    if focused_key == Some(&node.key) {
        state.focused = true;
    }
    if node.role == SemanticRole::Heading && state.heading_level.is_none() {
        state.heading_level = Some(2);
    }
    state.live_region = resolve_live_region(node, state.live_region);

    if state.focused && focus_id.is_none() {
        *focus_id = Some(stable_id);
    }

    let (label, description) = resolve_label_and_description(node);
    let bounds = bounds_by_key
        .get(&node.key)
        .copied()
        .unwrap_or_else(Rect::zero);

    out.push(AccessibleNode {
        id: stable_id,
        widget_id: WidgetId(stable_id.0),
        semantic_key: Some(node.key.clone()),
        role: Role::from_semantic_role(node.role),
        label,
        value: node.value.clone(),
        description,
        state,
        children: child_widget_ids,
        child_ids,
        bounds,
        supported_actions: derive_supported_actions(node),
    });

    for &child in &node.children {
        emit_semantic_subtree(
            tree,
            child,
            id_map,
            bounds_by_key,
            focused_key,
            focus_id,
            out,
        );
    }
}

fn append_approvals_subtree(
    approvals: &[&ApprovalRecord],
    bounds_by_key: &BTreeMap<SemanticKey, Rect>,
    focused_key: Option<&SemanticKey>,
    allocator: &mut StableIdAllocator,
    focus_id: &mut Option<A11yNodeId>,
    out: &mut Vec<AccessibleNode>,
) -> A11yNodeId {
    let root_key = SemanticKey::new(APPROVALS_ROOT_KEY).expect("valid approvals root key");
    let root_id = allocator.allocate(&root_key);
    let mut item_ids = Vec::with_capacity(approvals.len());
    let mut item_nodes = Vec::with_capacity(approvals.len() * 3);

    for rec in approvals {
        let item_key = approval_item_key(rec.id);
        let item_id = allocator.allocate(&item_key);
        let approve_key = approval_action_key(rec.id, "approve");
        let approve_id = allocator.allocate(&approve_key);
        let reject_key = approval_action_key(rec.id, "reject");
        let reject_id = allocator.allocate(&reject_key);

        let approve_focused = focused_key == Some(&approve_key);
        if approve_focused {
            *focus_id = Some(approve_id);
        }
        let reject_focused = focused_key == Some(&reject_key);
        if reject_focused {
            *focus_id = Some(reject_id);
        }

        item_ids.push(item_id);
        item_nodes.push(AccessibleNode {
            id: item_id,
            widget_id: WidgetId(item_id.0),
            semantic_key: Some(item_key.clone()),
            role: Role::Group,
            label: Some(format!("审批 {}", rec.id)),
            value: None,
            description: Some(rec.impact_summary.clone()),
            state: State::default(),
            children: vec![WidgetId(approve_id.0), WidgetId(reject_id.0)],
            child_ids: vec![approve_id, reject_id],
            bounds: bounds_by_key
                .get(&item_key)
                .copied()
                .unwrap_or_else(Rect::zero),
            supported_actions: Vec::new(),
        });
        item_nodes.push(AccessibleNode {
            id: approve_id,
            widget_id: WidgetId(approve_id.0),
            semantic_key: Some(approve_key.clone()),
            role: Role::Button,
            label: Some("批准".to_string()),
            value: None,
            description: Some(format!("批准 {} ({})", rec.id, rec.request.action)),
            state: State {
                focused: approve_focused,
                ..State::default()
            },
            children: Vec::new(),
            child_ids: Vec::new(),
            bounds: bounds_by_key
                .get(&approve_key)
                .copied()
                .unwrap_or_else(Rect::zero),
            supported_actions: vec![A11yActionKind::Focus, A11yActionKind::Click],
        });
        item_nodes.push(AccessibleNode {
            id: reject_id,
            widget_id: WidgetId(reject_id.0),
            semantic_key: Some(reject_key.clone()),
            role: Role::Button,
            label: Some("拒绝".to_string()),
            value: None,
            description: Some(format!("拒绝 {} ({})", rec.id, rec.request.action)),
            state: State {
                focused: reject_focused,
                ..State::default()
            },
            children: Vec::new(),
            child_ids: Vec::new(),
            bounds: bounds_by_key
                .get(&reject_key)
                .copied()
                .unwrap_or_else(Rect::zero),
            supported_actions: vec![A11yActionKind::Focus, A11yActionKind::Click],
        });
    }

    let summary_text = approvals
        .iter()
        .map(|rec| format!("{}: {}", rec.id, rec.impact_summary))
        .collect::<Vec<_>>()
        .join("; ");

    out.push(AccessibleNode {
        id: root_id,
        widget_id: WidgetId(root_id.0),
        semantic_key: Some(root_key.clone()),
        role: Role::Region,
        label: Some(format!("待人工审批 ({})", approvals.len())),
        value: None,
        description: Some(summary_text),
        state: State {
            live_region: LiveRegionPoliteness::Assertive,
            ..State::default()
        },
        children: item_ids.iter().map(|id| WidgetId(id.0)).collect(),
        child_ids: item_ids,
        bounds: bounds_by_key
            .get(&root_key)
            .copied()
            .unwrap_or_else(Rect::zero),
        supported_actions: Vec::new(),
    });
    out.extend(item_nodes);
    root_id
}

fn resolve_live_region(node: &SemanticNode, base: LiveRegionPoliteness) -> LiveRegionPoliteness {
    let min_politeness = match node.role {
        SemanticRole::Alert | SemanticRole::AlertDialog => LiveRegionPoliteness::Assertive,
        SemanticRole::Status => LiveRegionPoliteness::Polite,
        SemanticRole::MediaTrack => match &node.payload {
            Some(SemanticPayload::MediaTrack(track)) if track.active => {
                LiveRegionPoliteness::Polite
            }
            _ => LiveRegionPoliteness::Off,
        },
        _ => LiveRegionPoliteness::Off,
    };
    match (base, min_politeness) {
        (LiveRegionPoliteness::Assertive, _) | (_, LiveRegionPoliteness::Assertive) => {
            LiveRegionPoliteness::Assertive
        }
        (LiveRegionPoliteness::Polite, _) | (_, LiveRegionPoliteness::Polite) => {
            LiveRegionPoliteness::Polite
        }
        _ => LiveRegionPoliteness::Off,
    }
}

fn resolve_label_and_description(node: &SemanticNode) -> (Option<String>, Option<String>) {
    let fallback = node.fallback_summary();
    match &node.payload {
        Some(SemanticPayload::VectorGraphic(vg)) => {
            let label = node.label.clone().or_else(|| Some(vg.title.clone()));
            let labeled_primitives: Vec<&str> = vg
                .primitives
                .iter()
                .filter_map(|p| match p {
                    crate::semantic::VectorPrimitive::Rect { label, .. }
                    | crate::semantic::VectorPrimitive::Circle { label, .. }
                    | crate::semantic::VectorPrimitive::Ellipse { label, .. }
                    | crate::semantic::VectorPrimitive::Line { label, .. }
                    | crate::semantic::VectorPrimitive::Polyline { label, .. }
                    | crate::semantic::VectorPrimitive::Polygon { label, .. }
                    | crate::semantic::VectorPrimitive::Path { label, .. } => label.as_deref(),
                    crate::semantic::VectorPrimitive::Text { content, .. } => {
                        Some(content.as_str())
                    }
                })
                .filter(|s| !s.is_empty())
                .collect();
            let mut parts = Vec::new();
            if let Some(desc) = node.description.as_deref().or(vg.description.as_deref())
                && !desc.is_empty()
            {
                parts.push(desc.to_string());
            }
            if !labeled_primitives.is_empty() {
                parts.push(format!("elements: {}", labeled_primitives.join(", ")));
            } else if let Some(fb) = fallback {
                parts.push(fb);
            }
            let description = (!parts.is_empty()).then(|| parts.join(" | "));
            (label, description)
        }
        Some(SemanticPayload::Media(_)) | Some(SemanticPayload::MediaTrack(_)) => {
            let description = match (&node.description, fallback) {
                (Some(desc), Some(fb)) if !desc.is_empty() && !desc.contains(&fb) => {
                    Some(format!("{desc} | {fb}"))
                }
                (Some(desc), _) if !desc.is_empty() => Some(desc.clone()),
                (_, fb) => fb,
            };
            (node.label.clone(), description)
        }
        _ => {
            let description = node.description.clone().or(fallback);
            (node.label.clone(), description)
        }
    }
}

pub(super) fn derive_supported_actions(node: &SemanticNode) -> Vec<A11yActionKind> {
    if node.state.disabled {
        return Vec::new();
    }
    let mut actions = Vec::new();
    let push_unique = |list: &mut Vec<A11yActionKind>, action: A11yActionKind| {
        if !list.contains(&action) {
            list.push(action);
        }
    };

    match node.role {
        SemanticRole::Button
        | SemanticRole::Link
        | SemanticRole::Tab
        | SemanticRole::MenuItem
        | SemanticRole::Checkbox
        | SemanticRole::Switch
        | SemanticRole::Radio => {
            push_unique(&mut actions, A11yActionKind::Focus);
            push_unique(&mut actions, A11yActionKind::Click);
        }
        SemanticRole::Disclosure => {
            push_unique(&mut actions, A11yActionKind::Focus);
            push_unique(&mut actions, A11yActionKind::Click);
            push_unique(&mut actions, A11yActionKind::Expand);
            push_unique(&mut actions, A11yActionKind::Collapse);
        }
        SemanticRole::TextInput | SemanticRole::TextArea => {
            push_unique(&mut actions, A11yActionKind::Focus);
            push_unique(&mut actions, A11yActionKind::Blur);
            if !node.state.readonly {
                push_unique(&mut actions, A11yActionKind::SetValue);
            }
            if !node.actions.is_empty() {
                push_unique(&mut actions, A11yActionKind::Click);
            }
        }
        SemanticRole::Slider | SemanticRole::SpinButton => {
            push_unique(&mut actions, A11yActionKind::Focus);
            push_unique(&mut actions, A11yActionKind::SetValue);
            push_unique(&mut actions, A11yActionKind::Increment);
            push_unique(&mut actions, A11yActionKind::Decrement);
        }
        SemanticRole::Select | SemanticRole::Combobox => {
            push_unique(&mut actions, A11yActionKind::Focus);
            push_unique(&mut actions, A11yActionKind::SetValue);
            push_unique(&mut actions, A11yActionKind::Expand);
            push_unique(&mut actions, A11yActionKind::Collapse);
        }
        SemanticRole::TreeItem => {
            push_unique(&mut actions, A11yActionKind::Focus);
            if node.state.expanded.is_some() {
                push_unique(&mut actions, A11yActionKind::Expand);
                push_unique(&mut actions, A11yActionKind::Collapse);
            }
            if !node.actions.is_empty() {
                push_unique(&mut actions, A11yActionKind::Click);
            }
        }
        _ => {
            if !node.actions.is_empty() {
                push_unique(&mut actions, A11yActionKind::Focus);
                push_unique(&mut actions, A11yActionKind::Click);
            }
        }
    }

    actions
}
