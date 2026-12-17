use std::collections::BTreeMap;

use crate::agent::{ApprovalId, ApprovalRecord, ApprovalStatus, Revision};
use crate::geometry::Rect;
use crate::semantic::{LiveRegionPoliteness, NodeId, SemanticKey, SemanticRole, SemanticTree};
use crate::types::WidgetId;

use super::synthetic::{
    append_approvals_subtree, derive_supported_actions, resolve_label_and_description,
    resolve_live_region,
};
use super::{A11yNodeId, AccessibilityTree, AccessibleNode, Role, State};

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

pub(super) struct StableIdAllocator {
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

    pub(super) fn allocate(&mut self, key: &SemanticKey) -> A11yNodeId {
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
