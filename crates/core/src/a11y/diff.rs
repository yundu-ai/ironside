use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::agent::Revision;
use crate::semantic::{LiveRegionPoliteness, SemanticKey};

use super::{A11yNodeId, AccessibilityTree, AccessibleNode};

/// Live-region announcement emitted when a polite or assertive node appears or updates its message.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct LiveAnnouncement {
    pub node_id: A11yNodeId,
    pub semantic_key: SemanticKey,
    pub politeness: LiveRegionPoliteness,
    pub message: String,
}

/// Minimal deterministic delta between two [`AccessibilityTree`] projections.
#[derive(Debug, Clone, PartialEq)]
pub struct AccessibilityTreeUpdate {
    pub revision: Revision,
    pub is_full_tree: bool,
    pub root_id: Option<A11yNodeId>,
    pub focus_id: Option<A11yNodeId>,
    pub focus_changed: bool,
    pub scale_factor: f32,
    pub updated_nodes: Vec<AccessibleNode>,
    pub removed_nodes: Vec<A11yNodeId>,
    pub live_announcements: Vec<LiveAnnouncement>,
}

impl AccessibilityTreeUpdate {
    /// Returns `true` when no nodes, focus, scale, or live announcements changed.
    pub fn is_empty(&self) -> bool {
        !self.is_full_tree
            && !self.focus_changed
            && self.updated_nodes.is_empty()
            && self.removed_nodes.is_empty()
            && self.live_announcements.is_empty()
    }
}

impl AccessibilityTree {
    /// Computes the minimal incremental [`AccessibilityTreeUpdate`] from `previous` to `next`.
    ///
    /// - Emits a full tree when `previous` is `None` or the root ID changed.
    /// - Otherwise emits only inserted/modified nodes (including parents whose `child_ids` changed)
    ///   and removed IDs, strictly preserving the disjointness and orphan-free invariants.
    pub fn diff(previous: Option<&Self>, next: &Self) -> AccessibilityTreeUpdate {
        let Some(prev) = previous else {
            return full_update(next, None);
        };

        if prev.root_id != next.root_id {
            return full_update(next, Some(prev));
        }

        let prev_map: BTreeMap<A11yNodeId, &AccessibleNode> =
            prev.nodes.iter().map(|n| (n.id, n)).collect();
        let next_map: BTreeMap<A11yNodeId, &AccessibleNode> =
            next.nodes.iter().map(|n| (n.id, n)).collect();

        let mut updated_nodes = Vec::new();
        let mut live_announcements = Vec::new();

        for node in &next.nodes {
            match prev_map.get(&node.id) {
                None => {
                    updated_nodes.push(node.clone());
                    if let Some(announcement) = live_announcement_for(node, None) {
                        live_announcements.push(announcement);
                    }
                }
                Some(old) => {
                    if *old != node {
                        updated_nodes.push(node.clone());
                        if let Some(announcement) = live_announcement_for(node, Some(old)) {
                            live_announcements.push(announcement);
                        }
                    }
                }
            }
        }

        let removed_nodes: Vec<A11yNodeId> = prev
            .nodes
            .iter()
            .filter(|old| !next_map.contains_key(&old.id))
            .map(|old| old.id)
            .collect();

        let focus_changed = prev.focus_id != next.focus_id;

        AccessibilityTreeUpdate {
            revision: next.revision,
            is_full_tree: false,
            root_id: next.root_id,
            focus_id: next.focus_id,
            focus_changed,
            scale_factor: next.scale_factor,
            updated_nodes,
            removed_nodes,
            live_announcements,
        }
    }
}

fn full_update(
    next: &AccessibilityTree,
    prev: Option<&AccessibilityTree>,
) -> AccessibilityTreeUpdate {
    let mut live_announcements = Vec::new();
    for node in &next.nodes {
        if let Some(announcement) = live_announcement_for(node, None) {
            live_announcements.push(announcement);
        }
    }
    let focus_changed = prev.is_none_or(|p| p.focus_id != next.focus_id);
    AccessibilityTreeUpdate {
        revision: next.revision,
        is_full_tree: true,
        root_id: next.root_id,
        focus_id: next.focus_id,
        focus_changed,
        scale_factor: next.scale_factor,
        updated_nodes: next.nodes.clone(),
        removed_nodes: Vec::new(),
        live_announcements,
    }
}

fn live_announcement_for(
    node: &AccessibleNode,
    previous: Option<&AccessibleNode>,
) -> Option<LiveAnnouncement> {
    if node.state.live_region == LiveRegionPoliteness::Off {
        return None;
    }
    let key = node.semantic_key.clone()?;
    let message = live_message_of(node)?;
    if let Some(prev) = previous
        && prev.state.live_region == node.state.live_region
        && live_message_of(prev).as_deref() == Some(message.as_str())
    {
        return None;
    }
    Some(LiveAnnouncement {
        node_id: node.id,
        semantic_key: key,
        politeness: node.state.live_region,
        message,
    })
}

fn live_message_of(node: &AccessibleNode) -> Option<String> {
    let mut parts = Vec::new();
    if let Some(label) = node.label.as_deref().filter(|s| !s.trim().is_empty()) {
        parts.push(label);
    }
    if let Some(value) = node.value.as_deref().filter(|s| !s.trim().is_empty()) {
        parts.push(value);
    }
    if let Some(desc) = node.description.as_deref().filter(|s| !s.trim().is_empty()) {
        parts.push(desc);
    }
    (!parts.is_empty()).then(|| parts.join(": "))
}
