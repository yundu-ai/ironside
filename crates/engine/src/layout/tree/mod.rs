mod compute;

use std::hash::BuildHasherDefault;

use ironside_core::component::OverlaySpec;
use ironside_core::geometry::Rect;
use ironside_core::style::Style;
use ironside_core::types::WidgetId;

use crate::{WidgetIdHasher, WidgetMap, WidgetSet};

use super::geometry::ComputedGeometry;
use super::taffy_map::{is_stack_layout, to_taffy_style};

// Stores exact [min_x, max_x) × [min_y, max_y) endpoints rather than width/height to avoid
// IEEE-754 rounding drift in half-open hit-test bounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SubtreeBounds {
    pub(crate) min_x: f32,
    pub(crate) min_y: f32,
    pub(crate) max_x: f32,
    pub(crate) max_y: f32,
}

impl SubtreeBounds {
    #[inline]
    pub(crate) fn from_rect(rect: Rect<f32>) -> Option<Self> {
        (rect.width > 0.0 && rect.height > 0.0).then_some(Self {
            min_x: rect.x,
            min_y: rect.y,
            max_x: rect.x + rect.width,
            max_y: rect.y + rect.height,
        })
    }

    #[inline]
    pub(crate) fn union(self, other: Self) -> Self {
        Self {
            min_x: self.min_x.min(other.min_x),
            min_y: self.min_y.min(other.min_y),
            max_x: self.max_x.max(other.max_x),
            max_y: self.max_y.max(other.max_y),
        }
    }

    #[inline]
    pub(crate) fn contains_half_open(self, x: f32, y: f32) -> bool {
        x >= self.min_x && x < self.max_x && y >= self.min_y && y < self.max_y
    }
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ComputedEntry {
    pub(crate) geometry: ComputedGeometry,
    pub(crate) subtree_bounds: Option<SubtreeBounds>,
}

#[derive(Debug, Clone)]
pub(super) struct NodeContext {
    pub(super) text: String,
    pub(super) style: Option<Style>,
}

#[derive(Debug, Clone)]
pub(super) struct NodeEntry {
    pub(super) taffy_node: taffy::NodeId,
    pub(super) style: Option<Style>,
    pub(super) parent: Option<WidgetId>,
    pub(super) children: Vec<WidgetId>,
    pub(super) parent_is_stack: bool,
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
            style: style.clone(),
        });
        if context.is_some() {
            self.text_nodes.insert(id);
        } else {
            self.text_nodes.remove(&id);
        }

        if let Some(entry) = self.nodes.get_mut(&id) {
            let taffy_node = entry.taffy_node;
            let parent_is_stack = entry.parent_is_stack;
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
                let taffy_style = to_taffy_style(style.as_ref(), parent_is_stack);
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

        if let Some((taffy_node, parent_is_stack)) = self
            .nodes
            .get(&id)
            .map(|entry| (entry.taffy_node, entry.parent_is_stack))
        {
            let taffy_style = to_taffy_style(style.as_ref(), parent_is_stack);
            let _ = self.taffy.set_style(taffy_node, taffy_style);
            let _ = self.taffy.set_node_context(taffy_node, None);
            let _ = self.taffy.set_children(taffy_node, &child_taffy_nodes);

            if let Some(entry) = self.nodes.get_mut(&id) {
                entry.style = style;
                entry.children.clear();
                entry.children.extend_from_slice(children);
            }
            if self.constrained_root == Some(id) {
                self.constrained_root = None;
            }
        } else {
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
                },
            );
        }

        for &child_id in children {
            self.update_child_parent(child_id, Some(id), new_is_stack);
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

    fn detach_children(&mut self, children: &[WidgetId]) {
        for &child_id in children {
            self.update_child_parent(child_id, None, false);
        }
    }

    fn update_child_parent(
        &mut self,
        child_id: WidgetId,
        parent_id: Option<WidgetId>,
        parent_is_stack: bool,
    ) {
        if let Some(entry) = self.nodes.get_mut(&child_id) {
            entry.parent = parent_id;
            if entry.parent_is_stack != parent_is_stack {
                entry.parent_is_stack = parent_is_stack;
                let taffy_node = entry.taffy_node;
                let refreshed = to_taffy_style(entry.style.as_ref(), parent_is_stack);
                let _ = self.taffy.set_style(taffy_node, refreshed);
            }
        }
    }

    pub(super) fn restore_constrained_root(&mut self) {
        let Some(prev_root_id) = self.constrained_root.take() else {
            return;
        };
        if let Some(entry) = self.nodes.get(&prev_root_id) {
            let base_style = to_taffy_style(entry.style.as_ref(), entry.parent_is_stack);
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
