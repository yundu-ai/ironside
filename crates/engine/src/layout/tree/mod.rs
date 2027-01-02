pub(crate) mod bounds;
mod compute;
mod direction;

use std::hash::BuildHasherDefault;

use ironside_core::component::OverlaySpec;
use ironside_core::rich_text::{TextSpan, rich_text_plain};
use ironside_core::style::{LayoutDirection, Style};
use ironside_core::types::WidgetId;

use crate::{WidgetIdHasher, WidgetMap, WidgetSet};

pub(crate) use bounds::SubtreeBounds;
use direction::effective_direction;

use super::geometry::ComputedGeometry;
use super::taffy_map::{is_stack_layout, to_taffy_style, to_taffy_style_with_direction};

#[derive(Debug, Clone, Copy)]
pub(crate) struct ComputedEntry {
    pub(crate) geometry: ComputedGeometry,
    pub(crate) subtree_bounds: Option<SubtreeBounds>,
}

#[derive(Debug, Clone)]
pub(super) struct NodeContext {
    pub(super) text: String,
    pub(super) rich_spans: Option<Vec<TextSpan>>,
    pub(super) style: Option<Style>,
}

#[derive(Debug, Clone)]
pub(super) struct NodeEntry {
    pub(super) taffy_node: taffy::NodeId,
    pub(super) style: Option<Style>,
    pub(super) parent: Option<WidgetId>,
    pub(super) children: Vec<WidgetId>,
    pub(super) parent_is_stack: bool,
    pub(super) inherited_direction: LayoutDirection,
}

#[derive(Debug, Clone)]
pub(crate) struct OverlayLayoutRoot {
    pub(crate) widget_id: WidgetId,
    pub(crate) parent_id: Option<WidgetId>,
    pub(crate) spec: OverlaySpec,
}

/// Taffy-backed layout tree producing global logical-coordinate `ComputedGeometry` and subtree
/// bounds for each reachable `WidgetId`.
pub struct LayoutTree {
    pub(super) taffy: taffy::TaffyTree<NodeContext>,
    pub(super) nodes: WidgetMap<NodeEntry>,
    pub(super) text_nodes: WidgetSet,
    pub(super) computed: WidgetMap<ComputedEntry>,
    pub(crate) transparent_aliases: WidgetMap<WidgetId>,
    pub(crate) overlay_roots: Vec<OverlayLayoutRoot>,
    pub(super) root: Option<WidgetId>,
    pub(super) constrained_root: Option<WidgetId>,
    pub(super) last_measurer_fingerprint: Option<u64>,
    pub(super) last_available_space: Option<taffy::Size<taffy::AvailableSpace>>,
    pub(super) has_computed: bool,
    pub(super) structure_changed: bool,
    pub(super) dirty_subtrees: WidgetSet,
}

impl LayoutTree {
    /// Creates an empty layout tree with Taffy pixel rounding disabled to preserve logical-coordinate precision.
    pub fn new() -> Self {
        let mut taffy = taffy::TaffyTree::new();
        taffy.disable_rounding();

        Self {
            taffy,
            nodes: WidgetMap::default(),
            text_nodes: WidgetSet::default(),
            computed: WidgetMap::default(),
            transparent_aliases: WidgetMap::default(),
            overlay_roots: Vec::new(),
            root: None,
            constrained_root: None,
            last_measurer_fingerprint: None,
            last_available_space: None,
            has_computed: false,
            structure_changed: true,
            dirty_subtrees: WidgetSet::default(),
        }
    }

    pub(super) fn mark_subtree_dirty(&mut self, id: WidgetId) {
        let mut cursor = Some(id);
        let mut steps = self.nodes.len() + 1;
        while let Some(cur) = cursor {
            if !self.dirty_subtrees.insert(cur) || steps == 0 {
                break;
            }
            steps -= 1;
            cursor = self.nodes.get(&cur).and_then(|e| e.parent);
        }
    }

    pub fn upsert_leaf(&mut self, id: WidgetId, style: Option<Style>, text: Option<String>) {
        let context = text.map(|content| NodeContext {
            text: content,
            rich_spans: None,
            style: style.clone(),
        });
        self.upsert_leaf_with_context(id, style, context);
    }

    pub fn upsert_rich_text_leaf(
        &mut self,
        id: WidgetId,
        style: Option<Style>,
        spans: Vec<TextSpan>,
    ) {
        let context = Some(NodeContext {
            text: rich_text_plain(&spans),
            rich_spans: Some(spans),
            style: style.clone(),
        });
        self.upsert_leaf_with_context(id, style, context);
    }

    fn upsert_leaf_with_context(
        &mut self,
        id: WidgetId,
        style: Option<Style>,
        context: Option<NodeContext>,
    ) {
        if context.is_some() {
            self.text_nodes.insert(id);
        } else {
            self.text_nodes.remove(&id);
        }

        if let Some(entry) = self.nodes.get_mut(&id) {
            let taffy_node = entry.taffy_node;
            let parent_is_stack = entry.parent_is_stack;
            let inherited_direction = entry.inherited_direction;
            let style_changed = entry.style != style;
            let detached = if entry.children.is_empty() {
                None
            } else {
                Some(std::mem::take(&mut entry.children))
            };
            if style_changed {
                entry.style = style.clone();
            }

            if let Some(old_children) = detached {
                self.detach_children(&old_children);
                let _ = self.taffy.set_children(taffy_node, &[]);
                self.structure_changed = true;
            }
            if style_changed {
                let taffy_style = to_taffy_style_with_direction(
                    style.as_ref(),
                    parent_is_stack,
                    inherited_direction,
                );
                let _ = self.taffy.set_style(taffy_node, taffy_style);
                if self.constrained_root == Some(id) {
                    self.constrained_root = None;
                }
            }
            let _ = self.taffy.set_node_context(taffy_node, context);
            self.mark_subtree_dirty(id);
            return;
        }

        let taffy_style = to_taffy_style(style.as_ref(), false);
        let taffy_node = match context {
            Some(ctx) => self
                .taffy
                .new_leaf_with_context(taffy_style, ctx)
                .expect("taffy new_leaf_with_context should succeed"),
            None => self
                .taffy
                .new_leaf(taffy_style)
                .expect("taffy new_leaf should succeed"),
        };

        self.nodes.insert(
            id,
            NodeEntry {
                taffy_node,
                style,
                parent: None,
                children: Vec::new(),
                parent_is_stack: false,
                inherited_direction: LayoutDirection::Ltr,
            },
        );
        self.structure_changed = true;
    }

    /// Inserts or updates a container and its ordered children, deduplicating IDs and dropping
    /// self/ancestor cycles to preserve an acyclic forest.
    pub fn upsert_container(&mut self, id: WidgetId, style: Option<Style>, children: &[WidgetId]) {
        self.text_nodes.remove(&id);
        let new_is_stack = is_stack_layout(style.as_ref());

        let mut sanitized_children = Vec::with_capacity(children.len());
        let mut seen_children = WidgetSet::with_capacity_and_hasher(
            children.len(),
            BuildHasherDefault::<WidgetIdHasher>::default(),
        );
        for &child_id in children {
            if child_id == id
                || !seen_children.insert(child_id)
                || self.would_create_cycle(id, child_id)
            {
                continue;
            }
            sanitized_children.push(child_id);
        }
        let children = sanitized_children.as_slice();

        let removed_children = if let Some(existing) = self.nodes.get(&id) {
            if existing.children.as_slice() != children {
                self.structure_changed = true;
            }
            existing
                .children
                .iter()
                .copied()
                .filter(|old_child| !seen_children.contains(old_child))
                .collect::<Vec<_>>()
        } else {
            self.structure_changed = true;
            Vec::new()
        };
        if !removed_children.is_empty() {
            self.detach_children(&removed_children);
        }

        let mut child_taffy_nodes = Vec::with_capacity(children.len());
        for &child_id in children {
            let child_taffy = self.ensure_placeholder_node(child_id);
            child_taffy_nodes.push(child_taffy);

            if let Some(prev_parent) = self.nodes.get(&child_id).and_then(|entry| entry.parent) {
                if prev_parent != id {
                    self.remove_child_reference(prev_parent, child_id);
                    self.structure_changed = true;
                }
            }
        }

        let new_dir = if let Some((taffy_node, parent_is_stack, inherited_direction)) =
            self.nodes.get(&id).map(|entry| {
                (
                    entry.taffy_node,
                    entry.parent_is_stack,
                    entry.inherited_direction,
                )
            }) {
            let taffy_style =
                to_taffy_style_with_direction(style.as_ref(), parent_is_stack, inherited_direction);
            let _ = self.taffy.set_style(taffy_node, taffy_style);
            let _ = self.taffy.set_node_context(taffy_node, None);
            let _ = self.taffy.set_children(taffy_node, &child_taffy_nodes);

            let effective = effective_direction(style.as_ref(), inherited_direction);
            if let Some(entry) = self.nodes.get_mut(&id) {
                entry.style = style;
                entry.children.clear();
                entry.children.extend_from_slice(children);
            }
            if self.constrained_root == Some(id) {
                self.constrained_root = None;
            }
            effective
        } else {
            let effective = effective_direction(style.as_ref(), LayoutDirection::Ltr);
            let taffy_style = to_taffy_style(style.as_ref(), false);
            let taffy_node = self
                .taffy
                .new_with_children(taffy_style, &child_taffy_nodes)
                .expect("taffy new_with_children should succeed");

            self.nodes.insert(
                id,
                NodeEntry {
                    taffy_node,
                    style,
                    parent: None,
                    children: children.to_vec(),
                    parent_is_stack: false,
                    inherited_direction: LayoutDirection::Ltr,
                },
            );
            effective
        };

        for &child_id in children {
            self.update_child_parent(child_id, Some(id), new_is_stack, new_dir);
        }
        self.mark_subtree_dirty(id);
    }

    pub fn remove_node(&mut self, id: WidgetId) {
        self.transparent_aliases.remove(&id);
        let Some(entry) = self.nodes.remove(&id) else {
            return;
        };
        self.structure_changed = true;
        self.text_nodes.remove(&id);

        let parent_taffy = entry.parent.and_then(|parent_id| {
            let parent = self.nodes.get_mut(&parent_id)?;
            parent.children.retain(|child| *child != id);
            Some(parent.taffy_node)
        });

        self.detach_children(&entry.children);

        let _ = self.taffy.remove(entry.taffy_node);
        if let Some(parent_taffy) = parent_taffy {
            let _ = self.taffy.mark_dirty(parent_taffy);
        }
        self.computed.remove(&id);
        if !self.transparent_aliases.is_empty() {
            self.transparent_aliases
                .retain(|wrapper, target| *wrapper != id && *target != id);
        }

        if self.root == Some(id) {
            self.root = None;
        }
        if self.constrained_root == Some(id) {
            self.constrained_root = None;
        }
    }

    pub fn set_root(&mut self, root: Option<WidgetId>) {
        if self.root != root {
            self.structure_changed = true;
        }
        if self.constrained_root != root {
            self.restore_constrained_root();
        }
        self.root = root;
    }

    pub fn root(&self) -> Option<WidgetId> {
        self.root
    }

    /// Returns the last computed global logical-coordinate geometry for `id`, resolving
    /// transparent `WidgetKind::Component` aliases to their concrete target.
    pub fn geometry(&self, id: WidgetId) -> Option<ComputedGeometry> {
        self.computed_entry(id).map(|entry| entry.geometry)
    }

    #[inline]
    pub(crate) fn computed_entry(&self, id: WidgetId) -> Option<ComputedEntry> {
        self.computed
            .get(&id)
            .or_else(|| {
                self.transparent_aliases
                    .get(&id)
                    .and_then(|target| self.computed.get(target))
            })
            .copied()
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub(crate) fn contains_node(&self, id: WidgetId) -> bool {
        self.nodes.contains_key(&id)
    }

    pub(crate) fn node_parent(&self, id: WidgetId) -> Option<WidgetId> {
        self.nodes.get(&id).and_then(|entry| entry.parent)
    }

    pub(crate) fn node_ids(&self) -> Vec<WidgetId> {
        self.nodes.keys().copied().collect()
    }

    pub(crate) fn clear_computed(&mut self) {
        self.computed.clear();
        self.structure_changed = true;
    }

    fn ensure_placeholder_node(&mut self, id: WidgetId) -> taffy::NodeId {
        if let Some(entry) = self.nodes.get(&id) {
            return entry.taffy_node;
        }
        let taffy_node = self
            .taffy
            .new_leaf(to_taffy_style(None, false))
            .expect("taffy new_leaf placeholder should succeed");
        self.nodes.insert(
            id,
            NodeEntry {
                taffy_node,
                style: None,
                parent: None,
                children: Vec::new(),
                parent_is_stack: false,
                inherited_direction: LayoutDirection::Ltr,
            },
        );
        self.structure_changed = true;
        taffy_node
    }

    fn remove_child_reference(&mut self, parent_id: WidgetId, child_id: WidgetId) {
        let (parent_taffy, remaining_ids) = {
            let Some(parent) = self.nodes.get_mut(&parent_id) else {
                return;
            };
            parent.children.retain(|c| *c != child_id);
            (parent.taffy_node, parent.children.clone())
        };
        let remaining: Vec<taffy::NodeId> = remaining_ids
            .iter()
            .filter_map(|cid| self.nodes.get(cid).map(|e| e.taffy_node))
            .collect();
        let _ = self.taffy.set_children(parent_taffy, &remaining);
    }

    pub(super) fn restore_constrained_root(&mut self) {
        let Some(prev_root_id) = self.constrained_root.take() else {
            return;
        };
        if let Some(entry) = self.nodes.get(&prev_root_id) {
            let base_style = to_taffy_style_with_direction(
                entry.style.as_ref(),
                entry.parent_is_stack,
                entry.inherited_direction,
            );
            let _ = self.taffy.set_style(entry.taffy_node, base_style);
        }
    }

    fn would_create_cycle(&self, parent_id: WidgetId, candidate_child: WidgetId) -> bool {
        let mut cursor = self.nodes.get(&parent_id).and_then(|e| e.parent);
        let mut steps = self.nodes.len();
        while let Some(ancestor) = cursor {
            if ancestor == candidate_child || steps == 0 {
                return true;
            }
            steps -= 1;
            cursor = self.nodes.get(&ancestor).and_then(|e| e.parent);
        }
        false
    }
}

impl Default for LayoutTree {
    fn default() -> Self {
        Self::new()
    }
}
