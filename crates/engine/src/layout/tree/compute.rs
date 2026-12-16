use ironside_core::geometry::{Point, Rect};
use ironside_core::style::Overflow;
use ironside_core::types::WidgetId;

use crate::{WidgetMap, WidgetSet};

use super::{ComputedEntry, LayoutTree, NodeContext, NodeEntry, SubtreeBounds};
use crate::layout::geometry::{ComputedGeometry, Constraints};
use crate::layout::taffy_map::{constraints_to_available_space, to_root_taffy_style};
use crate::layout::text::TextMeasurer;

struct CollectContext<'a> {
    taffy: &'a taffy::TaffyTree<NodeContext>,
    nodes: &'a WidgetMap<NodeEntry>,
    dirty_subtrees: &'a WidgetSet,
    force_full: bool,
}

impl LayoutTree {
    /// Computes layout under `constraints` and `measurer`, updating global logical-coordinate
    /// geometry and subtree bounds for all reachable nodes.
    pub fn compute(&mut self, constraints: impl Into<Constraints>, measurer: &dyn TextMeasurer) {
        let constraints = constraints.into();

        let Some(root_id) = self.root else {
            self.computed.clear();
            self.structure_changed = false;
            self.dirty_subtrees.clear();
            return;
        };
        let Some((root_taffy, root_style_opt)) = self
            .nodes
            .get(&root_id)
            .map(|e| (e.taffy_node, e.style.clone()))
        else {
            self.computed.clear();
            self.structure_changed = false;
            self.dirty_subtrees.clear();
            return;
        };

        if self.structure_changed {
            self.computed.clear();
        }
        if self.computed.capacity() < self.nodes.len() {
            self.computed
                .reserve(self.nodes.len().saturating_sub(self.computed.len()));
        }

        if self.constrained_root != Some(root_id) {
            self.restore_constrained_root();
        }

        let fingerprint = measurer.metrics_fingerprint();
        let measurer_changed =
            fingerprint.is_none() || fingerprint != self.last_measurer_fingerprint;
        if self.has_computed && measurer_changed {
            for text_id in &self.text_nodes {
                if let Some(entry) = self.nodes.get(text_id) {
                    let _ = self.taffy.mark_dirty(entry.taffy_node);
                }
            }
        }
        self.last_measurer_fingerprint = fingerprint;

        let root_style = to_root_taffy_style(root_style_opt.as_ref(), constraints);
        let style_changed = self
            .taffy
            .style(root_taffy)
            .map(|current| *current != root_style)
            .unwrap_or(true);
        if style_changed {
            let _ = self.taffy.set_style(root_taffy, root_style);
        }
        self.constrained_root = Some(root_id);

        let available_space = constraints_to_available_space(constraints);
        let available_space_changed = self.last_available_space != Some(available_space);

        let _ = self.taffy.compute_layout_with_measure(
            root_taffy,
            available_space,
            |inputs, _node_id, node_context, taffy_style| {
                let sizing_mode = inputs.sizing_mode;
                let input_known = inputs.known_dimensions;
                taffy::compute_leaf_layout(
                    inputs,
                    taffy_style,
                    |_, _| 0.0,
                    |known_dimensions, available_space| {
                        let Some(ctx) = node_context.as_deref() else {
                            return taffy::Size::ZERO;
                        };
                        let explicit_width = match taffy_style.size.width.expand() {
                            taffy::ExpandedDimension::Length(w) => Some(w.max(0.0)),
                            _ => None,
                        };
                        let explicit_height = match taffy_style.size.height.expand() {
                            taffy::ExpandedDimension::Length(h) => Some(h.max(0.0)),
                            _ => None,
                        };
                        // Taffy passes `known_dimensions = Size::NONE` to this closure on some
                        // PerformLayout paths even when both axes are already fixed; skip text
                        // measurement when resolved under the current SizingMode while preserving
                        // ContentSize probes for CSS Flexbox automatic minimum size.
                        let resolved_w = match sizing_mode {
                            taffy::SizingMode::InherentSize => input_known.width.or(explicit_width),
                            taffy::SizingMode::ContentSize => input_known.width,
                        };
                        let resolved_h = match sizing_mode {
                            taffy::SizingMode::InherentSize => {
                                input_known.height.or(explicit_height)
                            }
                            taffy::SizingMode::ContentSize => input_known.height,
                        };
                        if let (Some(w), Some(h)) = (resolved_w, resolved_h) {
                            return taffy::Size {
                                width: w,
                                height: h,
                            };
                        }

                        let max_width = match (
                            known_dimensions.width,
                            explicit_width,
                            available_space.width,
                        ) {
                            (Some(w), _, _) => Some(w.max(0.0)),
                            (None, Some(w), _) => Some(w),
                            (None, None, taffy::AvailableSpace::Definite(w)) => Some(w.max(0.0)),
                            (None, None, taffy::AvailableSpace::MinContent) => Some(0.0),
                            (None, None, taffy::AvailableSpace::MaxContent) => None,
                        };

                        let measured = measurer.measure(&ctx.text, ctx.style.as_ref(), max_width);
                        taffy::Size {
                            width: known_dimensions.width.unwrap_or(measured.width),
                            height: known_dimensions.height.unwrap_or(measured.height),
                        }
                    },
                )
            },
        );

        let force_full = !self.has_computed
            || self.structure_changed
            || measurer_changed
            || style_changed
            || available_space_changed;
        let ctx = CollectContext {
            taffy: &self.taffy,
            nodes: &self.nodes,
            dirty_subtrees: &self.dirty_subtrees,
            force_full,
        };
        Self::collect_computed_geometry(
            &ctx,
            &mut self.computed,
            root_id,
            Point::new(0.0, 0.0),
            self.nodes.len(),
        );
        self.last_available_space = Some(available_space);
        self.has_computed = true;
        self.structure_changed = false;
        self.dirty_subtrees.clear();
    }

    fn collect_computed_geometry(
        ctx: &CollectContext<'_>,
        computed: &mut WidgetMap<ComputedEntry>,
        widget_id: WidgetId,
        parent_offset: Point<f32>,
        remaining_depth: usize,
    ) -> Option<SubtreeBounds> {
        if remaining_depth == 0 {
            return None;
        }
        let entry = ctx.nodes.get(&widget_id)?;
        let layout = ctx.taffy.layout(entry.taffy_node).ok()?;

        let origin = Point::new(
            parent_offset.x + layout.location.x,
            parent_offset.y + layout.location.y,
        );
        let rect = Rect::new(origin.x, origin.y, layout.size.width, layout.size.height);

        if !ctx.force_full
            && !ctx.dirty_subtrees.contains(&widget_id)
            && let Some(prev) = computed.get(&widget_id)
            && prev.geometry.rect == rect
        {
            return prev.subtree_bounds;
        }

        let self_bounds = SubtreeBounds::from_rect(rect);

        let mut children_bounds: Option<SubtreeBounds> = None;
        for &child_id in &entry.children {
            if let Some(cb) = Self::collect_computed_geometry(
                ctx,
                computed,
                child_id,
                origin,
                remaining_depth - 1,
            ) {
                children_bounds = Some(match children_bounds {
                    Some(acc) => acc.union(cb),
                    None => cb,
                });
            }
        }

        let is_clip = entry.style.as_ref().and_then(|s| s.overflow) == Some(Overflow::Clip);
        let subtree_bounds = if is_clip {
            self_bounds
        } else {
            match (self_bounds, children_bounds) {
                (Some(s), Some(c)) => Some(s.union(c)),
                (Some(s), None) => Some(s),
                (None, Some(c)) => Some(c),
                (None, None) => None,
            }
        };

        let computed_entry = ComputedEntry {
            geometry: ComputedGeometry::new(rect),
            subtree_bounds,
        };
        if let Some(slot) = computed.get_mut(&widget_id) {
            *slot = computed_entry;
        } else {
            computed.insert(widget_id, computed_entry);
        }

        subtree_bounds
    }
}
