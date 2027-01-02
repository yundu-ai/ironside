//! Recursive tree mutation and query helpers for [`super::tree::DockLayoutState`].

use super::tree::{DockDropZone, DockNode, DockPanelSpec, DockSplitAxis};

pub(super) fn resize_split_rec(node: &mut DockNode, target: &str, ratio: f32) -> bool {
    match node {
        DockNode::Tabs { .. } => false,
        DockNode::Split {
            split_id,
            ratio: r,
            first,
            second,
            ..
        } => {
            if split_id == target {
                *r = ratio;
                return true;
            }
            resize_split_rec(first, target, ratio) || resize_split_rec(second, target, ratio)
        }
    }
}

pub(super) fn focus_tab_rec(node: &mut DockNode, target_group: &str, panel_id: &str) -> bool {
    match node {
        DockNode::Tabs {
            group_id,
            tabs,
            active_index,
            collapsed,
        } => {
            if group_id == target_group
                && let Some(pos) = tabs.iter().position(|t| t.id == panel_id)
            {
                *active_index = pos;
                *collapsed = false;
                return true;
            }
            false
        }
        DockNode::Split { first, second, .. } => {
            focus_tab_rec(first, target_group, panel_id)
                || focus_tab_rec(second, target_group, panel_id)
        }
    }
}

pub(super) fn reorder_tab_rec(
    node: &mut DockNode,
    target_group: &str,
    from: usize,
    to: usize,
) -> bool {
    match node {
        DockNode::Tabs {
            group_id,
            tabs,
            active_index,
            ..
        } => {
            if group_id != target_group || from >= tabs.len() || to >= tabs.len() || from == to {
                return false;
            }
            let active_id = tabs.get(*active_index).map(|t| t.id.clone());
            let moved = tabs.remove(from);
            tabs.insert(to, moved);
            if let Some(aid) = active_id
                && let Some(new_idx) = tabs.iter().position(|t| t.id == aid)
            {
                *active_index = new_idx;
            }
            true
        }
        DockNode::Split { first, second, .. } => {
            reorder_tab_rec(first, target_group, from, to)
                || reorder_tab_rec(second, target_group, from, to)
        }
    }
}

pub(super) fn toggle_collapse_rec(node: &mut DockNode, target_group: &str) -> bool {
    match node {
        DockNode::Tabs {
            group_id,
            collapsed,
            ..
        } => {
            if group_id == target_group {
                *collapsed = !*collapsed;
                return true;
            }
            false
        }
        DockNode::Split { first, second, .. } => {
            toggle_collapse_rec(first, target_group) || toggle_collapse_rec(second, target_group)
        }
    }
}

pub(super) fn find_panel_rec<'a>(node: &'a DockNode, panel_id: &str) -> Option<&'a DockPanelSpec> {
    match node {
        DockNode::Tabs { tabs, .. } => tabs.iter().find(|t| t.id == panel_id),
        DockNode::Split { first, second, .. } => {
            find_panel_rec(first, panel_id).or_else(|| find_panel_rec(second, panel_id))
        }
    }
}

pub(super) fn remove_panel_rec(node: &mut DockNode, panel_id: &str) -> Option<DockPanelSpec> {
    match node {
        DockNode::Tabs {
            tabs, active_index, ..
        } => {
            let pos = tabs.iter().position(|t| t.id == panel_id)?;
            let removed = tabs.remove(pos);
            if *active_index >= tabs.len() {
                *active_index = tabs.len().saturating_sub(1);
            }
            Some(removed)
        }
        DockNode::Split { first, second, .. } => {
            remove_panel_rec(first, panel_id).or_else(|| remove_panel_rec(second, panel_id))
        }
    }
}

fn is_empty_tabs(node: &DockNode) -> bool {
    matches!(node, DockNode::Tabs { tabs, .. } if tabs.is_empty())
}

pub(super) fn prune_empty_groups(node: &mut DockNode) {
    if let DockNode::Split { first, second, .. } = node {
        prune_empty_groups(first);
        prune_empty_groups(second);
        if is_empty_tabs(first) {
            let replacement =
                std::mem::replace(second.as_mut(), DockNode::tabs("__empty", Vec::new()));
            *node = replacement;
        } else if is_empty_tabs(second) {
            let replacement =
                std::mem::replace(first.as_mut(), DockNode::tabs("__empty", Vec::new()));
            *node = replacement;
        }
    }
}

pub(super) fn insert_panel_rec(
    node: &mut DockNode,
    target_group: &str,
    zone: DockDropZone,
    panel: DockPanelSpec,
    new_split_id: &str,
    new_group_id: &str,
) -> bool {
    match node {
        DockNode::Tabs {
            group_id,
            tabs,
            active_index,
            collapsed,
        } => {
            if group_id != target_group {
                return false;
            }
            if zone == DockDropZone::Center {
                tabs.push(panel);
                *active_index = tabs.len() - 1;
                *collapsed = false;
                return true;
            }
            let existing = std::mem::replace(node, DockNode::tabs("__tmp", Vec::new()));
            let incoming = DockNode::tabs(new_group_id, vec![panel]);
            *node = match zone {
                DockDropZone::Left => DockNode::split(
                    new_split_id,
                    DockSplitAxis::Horizontal,
                    0.5,
                    incoming,
                    existing,
                ),
                DockDropZone::Right => DockNode::split(
                    new_split_id,
                    DockSplitAxis::Horizontal,
                    0.5,
                    existing,
                    incoming,
                ),
                DockDropZone::Top => DockNode::split(
                    new_split_id,
                    DockSplitAxis::Vertical,
                    0.5,
                    incoming,
                    existing,
                ),
                DockDropZone::Bottom => DockNode::split(
                    new_split_id,
                    DockSplitAxis::Vertical,
                    0.5,
                    existing,
                    incoming,
                ),
                DockDropZone::Center => unreachable!(),
            };
            true
        }
        DockNode::Split { first, second, .. } => {
            insert_panel_rec(
                first,
                target_group,
                zone,
                panel.clone(),
                new_split_id,
                new_group_id,
            ) || insert_panel_rec(
                second,
                target_group,
                zone,
                panel,
                new_split_id,
                new_group_id,
            )
        }
    }
}

pub(super) fn collect_panel_ids(node: &DockNode, out: &mut Vec<String>) {
    match node {
        DockNode::Tabs { tabs, .. } => out.extend(tabs.iter().map(|t| t.id.clone())),
        DockNode::Split { first, second, .. } => {
            collect_panel_ids(first, out);
            collect_panel_ids(second, out);
        }
    }
}
