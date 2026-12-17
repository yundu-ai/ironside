use std::collections::BTreeMap;

use crate::agent::ApprovalRecord;
use crate::geometry::Rect;
use crate::semantic::{
    LiveRegionPoliteness, SemanticKey, SemanticNode, SemanticPayload, SemanticRole,
};
use crate::types::WidgetId;

use super::projection::{
    APPROVALS_ROOT_KEY, StableIdAllocator, approval_action_key, approval_item_key,
};
use super::{A11yActionKind, A11yNodeId, AccessibleNode, Role, State};

pub(super) fn append_approvals_subtree(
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

pub(super) fn resolve_live_region(
    node: &SemanticNode,
    base: LiveRegionPoliteness,
) -> LiveRegionPoliteness {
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

pub(super) fn resolve_label_and_description(
    node: &SemanticNode,
) -> (Option<String>, Option<String>) {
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
