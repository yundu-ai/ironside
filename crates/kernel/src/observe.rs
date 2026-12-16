use std::cmp::Ordering;
use std::collections::HashSet;

use ironside_core::agent::{
    ActionError, PaginationCursor, Revision, RevisionPatch, SemanticSubtree, SemanticSummary,
    SubtreeQuery, SummaryNode,
};
use ironside_core::semantic::{NodeId, SemanticNode, SemanticRole, SemanticTree};
use json_patch::{PatchOperation, patch};
use serde_json::{Value, json};

/// Builds a collapsed `SemanticSummary`, preserving focus/dialog/alert ancestor paths while folding collections exceeding `collapse_threshold` into pagination cursors.
pub fn build_summary(
    tree: &SemanticTree,
    revision: Revision,
    pending_approvals: usize,
    collapse_threshold: usize,
) -> SemanticSummary {
    let focused_ancestors = collect_focused_ancestors(tree);
    let root_node = tree
        .get(tree.root_id())
        .expect("validated SemanticTree always contains root");
    let root = summarize_node(tree, root_node, &focused_ancestors, collapse_threshold);
    SemanticSummary {
        revision,
        total_nodes: tree.len(),
        pending_approvals,
        root,
    }
}

fn collect_focused_ancestors(tree: &SemanticTree) -> HashSet<NodeId> {
    let mut set = HashSet::new();
    for node in tree.nodes().values() {
        if node.state.focused
            || matches!(
                node.role,
                SemanticRole::Dialog | SemanticRole::AlertDialog | SemanticRole::Alert
            )
        {
            let mut cursor = Some(node.id);
            while let Some(id) = cursor {
                if !set.insert(id) {
                    break;
                }
                cursor = tree.get(id).and_then(|n| n.parent);
            }
        }
    }
    set
}

fn summarize_node(
    tree: &SemanticTree,
    node: &SemanticNode,
    focused_ancestors: &HashSet<NodeId>,
    collapse_threshold: usize,
) -> SummaryNode {
    let total_children = node.children.len();
    let should_collapse = node.role.is_collection() && total_children > collapse_threshold;

    let (collapsed, pagination, children) = if should_collapse {
        let kept: Vec<SummaryNode> = node
            .children
            .iter()
            .filter(|id| focused_ancestors.contains(id))
            .filter_map(|id| tree.get(*id))
            .map(|child| summarize_node(tree, child, focused_ancestors, collapse_threshold))
            .collect();
        let cursor = PaginationCursor {
            parent_key: node.key.clone(),
            offset: 0,
            limit: collapse_threshold.max(1),
            total: total_children,
        };
        (true, Some(cursor), kept)
    } else {
        let list: Vec<SummaryNode> = node
            .children
            .iter()
            .filter_map(|id| tree.get(*id))
            .map(|child| summarize_node(tree, child, focused_ancestors, collapse_threshold))
            .collect();
        (false, None, list)
    };

    SummaryNode {
        key: node.key.clone(),
        role: node.role,
        label: node.label.clone(),
        value: node.value.clone().or_else(|| node.fallback_summary()),
        focused: node.state.focused,
        total_children,
        collapsed,
        pagination,
        actions: node.actions.iter().map(|b| b.action.clone()).collect(),
        children,
    }
}

pub fn query_subtree(
    tree: &SemanticTree,
    revision: Revision,
    query: &SubtreeQuery,
) -> Result<SemanticSubtree, ActionError> {
    let start_node = match &query.root_key {
        Some(key) => tree
            .get_by_key(key)
            .ok_or_else(|| ActionError::TargetNotFound {
                target: key.clone(),
            })?,
        None => tree
            .get(tree.root_id())
            .expect("validated SemanticTree always contains root"),
    };

    let mut collected = Vec::new();
    collect_preorder(tree, start_node.id, &mut collected);

    let filtered: Vec<SemanticNode> = collected
        .into_iter()
        .filter(|node| match &query.roles {
            Some(roles) if !roles.is_empty() => roles.contains(&node.role),
            _ => true,
        })
        .collect();

    let total_matched = filtered.len();
    let offset = query.offset.min(total_matched);
    let end = match query.limit {
        Some(limit) => offset.saturating_add(limit).min(total_matched),
        None => total_matched,
    };
    let next_offset = (end < total_matched).then_some(end);
    let page = filtered[offset..end].to_vec();

    Ok(SemanticSubtree {
        revision,
        root_key: start_node.key.clone(),
        total_matched,
        offset,
        next_offset,
        nodes: page,
    })
}

fn collect_preorder(tree: &SemanticTree, current: NodeId, out: &mut Vec<SemanticNode>) {
    if let Some(node) = tree.get(current) {
        out.push(node.clone());
        for &child in &node.children {
            collect_preorder(tree, child, out);
        }
    }
}

/// Computes a minimal RFC 6902 JSON Patch between `prev` and `next` via ordered merge over `BTreeMap<NodeId, SemanticNode>`, skipping serialization of unchanged nodes.
pub fn compute_rfc6902_patch(
    prev: &SemanticTree,
    next: &SemanticTree,
    from: Revision,
    to: Revision,
) -> RevisionPatch {
    let mut operations = Vec::new();

    if prev.root_id() != next.root_id() {
        operations.push(json!({
            "op": "replace",
            "path": "/root",
            "value": next.root_id(),
        }));
    }

    let mut prev_iter = prev.nodes().iter().peekable();
    let mut next_iter = next.nodes().iter().peekable();

    while let (Some(&(&prev_id, prev_node)), Some(&(&next_id, next_node))) =
        (prev_iter.peek(), next_iter.peek())
    {
        match prev_id.cmp(&next_id) {
            Ordering::Less => {
                operations.push(json!({
                    "op": "remove",
                    "path": format!("/nodes/{}", prev_id.value()),
                }));
                prev_iter.next();
            }
            Ordering::Greater => {
                operations.push(json!({
                    "op": "add",
                    "path": format!("/nodes/{}", next_id.value()),
                    "value": serde_json::to_value(next_node).expect("SemanticNode serializes to JSON"),
                }));
                next_iter.next();
            }
            Ordering::Equal => {
                if prev_node != next_node {
                    append_node_field_patch(prev_id, prev_node, next_node, &mut operations);
                }
                prev_iter.next();
                next_iter.next();
            }
        }
    }

    for (&prev_id, _) in prev_iter {
        operations.push(json!({
            "op": "remove",
            "path": format!("/nodes/{}", prev_id.value()),
        }));
    }
    for (&next_id, next_node) in next_iter {
        operations.push(json!({
            "op": "add",
            "path": format!("/nodes/{}", next_id.value()),
            "value": serde_json::to_value(next_node).expect("SemanticNode serializes to JSON"),
        }));
    }

    RevisionPatch {
        from,
        to,
        operations,
    }
}

fn push_opt_field_patch<T: serde::Serialize + PartialEq>(
    prefix: &str,
    field: &str,
    prev: &Option<T>,
    next: &Option<T>,
    out: &mut Vec<Value>,
) {
    match (prev, next) {
        (None, Some(v)) => out.push(json!({
            "op": "add",
            "path": format!("{prefix}/{field}"),
            "value": serde_json::to_value(v).expect("field serializes to JSON"),
        })),
        (Some(_), None) => out.push(json!({
            "op": "remove",
            "path": format!("{prefix}/{field}"),
        })),
        (Some(p), Some(n)) if p != n => out.push(json!({
            "op": "replace",
            "path": format!("{prefix}/{field}"),
            "value": serde_json::to_value(n).expect("field serializes to JSON"),
        })),
        _ => {}
    }
}

fn push_vec_field_patch<T: serde::Serialize + PartialEq>(
    prefix: &str,
    field: &str,
    prev: &[T],
    next: &[T],
    out: &mut Vec<Value>,
) {
    if prev == next {
        return;
    }
    match (prev.is_empty(), next.is_empty()) {
        (true, false) => out.push(json!({
            "op": "add",
            "path": format!("{prefix}/{field}"),
            "value": serde_json::to_value(next).expect("vec field serializes to JSON"),
        })),
        (false, true) => out.push(json!({
            "op": "remove",
            "path": format!("{prefix}/{field}"),
        })),
        (false, false) => out.push(json!({
            "op": "replace",
            "path": format!("{prefix}/{field}"),
            "value": serde_json::to_value(next).expect("vec field serializes to JSON"),
        })),
        (true, true) => {}
    }
}

fn append_node_field_patch(
    id: NodeId,
    prev: &SemanticNode,
    next: &SemanticNode,
    out: &mut Vec<Value>,
) {
    let prefix = format!("/nodes/{}", id.value());
    if prev.key != next.key {
        out.push(json!({
            "op": "replace",
            "path": format!("{prefix}/key"),
            "value": next.key,
        }));
    }
    push_opt_field_patch(&prefix, "parent", &prev.parent, &next.parent, out);
    if prev.role != next.role {
        out.push(json!({
            "op": "replace",
            "path": format!("{prefix}/role"),
            "value": next.role,
        }));
    }
    push_opt_field_patch(&prefix, "label", &prev.label, &next.label, out);
    push_opt_field_patch(&prefix, "value", &prev.value, &next.value, out);
    push_opt_field_patch(
        &prefix,
        "description",
        &prev.description,
        &next.description,
        out,
    );
    if prev.state != next.state {
        out.push(json!({
            "op": "replace",
            "path": format!("{prefix}/state"),
            "value": serde_json::to_value(&next.state).expect("SemanticState serializes to JSON"),
        }));
    }
    push_opt_field_patch(&prefix, "payload", &prev.payload, &next.payload, out);
    push_vec_field_patch(&prefix, "actions", &prev.actions, &next.actions, out);
    push_vec_field_patch(&prefix, "children", &prev.children, &next.children, out);
}

/// Applies an RFC 6902 `RevisionPatch` to `base` and re-validates and re-indexes the resulting `SemanticTree`.
pub fn apply_rfc6902_patch(
    base: &SemanticTree,
    revision_patch: &RevisionPatch,
) -> Result<SemanticTree, String> {
    let mut doc = serde_json::to_value(base).map_err(|err| err.to_string())?;
    let ops: Vec<PatchOperation> = revision_patch
        .operations
        .iter()
        .cloned()
        .map(serde_json::from_value)
        .collect::<Result<Vec<_>, _>>()
        .map_err(|err| format!("invalid RFC 6902 patch operation: {err}"))?;
    patch(&mut doc, &ops).map_err(|err| format!("failed to apply RFC 6902 patch: {err}"))?;
    let mut updated: SemanticTree =
        serde_json::from_value(doc).map_err(|err| format!("patched tree decode failed: {err}"))?;
    updated
        .validate_and_reindex()
        .map_err(|err| format!("patched tree failed validation: {err}"))?;
    Ok(updated)
}
