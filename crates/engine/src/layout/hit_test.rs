use std::borrow::Cow;

use ironside_core::geometry::{Point, Rect, Transform};
use ironside_core::style::{Overflow, Style};
use ironside_core::types::WidgetId;
use ironside_core::widget::{WidgetKind, WidgetTree};

use super::sticky::StickyContext;
use super::tree::LayoutTree;
use super::tree::bounds::inverse_point_around_rect;

/// Resolves a child's effective `z_index` (default `0`), unwrapping transparent `Component` nodes.
pub(crate) fn widget_z_index(tree: &WidgetTree, id: WidgetId) -> i32 {
    let mut current = id;
    let max_steps = tree.len();
    for _ in 0..=max_steps {
        let Some(widget) = tree.get(current) else {
            return 0;
        };
        if let Some(style) = widget.style() {
            if let Some(z) = style.z_index {
                return z;
            }
            if style.position == Some(ironside_core::style::Position::Sticky) {
                return 1;
            }
        }
        match widget.kind() {
            WidgetKind::Component => {
                let Some(&next) = widget.children().first() else {
                    return 0;
                };
                current = next;
            }
            _ => return 0,
        }
    }
    0
}

/// Returns `children` stably sorted by ascending `z_index` (paint order: lowest first, highest
/// last, ties preserve declaration order). Borrows without allocation when all `z_index` are `0`.
pub(crate) fn children_ordered_by_z<'a>(
    tree: &WidgetTree,
    children: &'a [WidgetId],
) -> Cow<'a, [WidgetId]> {
    if children.len() <= 1 || children.iter().all(|&cid| widget_z_index(tree, cid) == 0) {
        return Cow::Borrowed(children);
    }
    let mut ordered = children.to_vec();
    ordered.sort_by_key(|&cid| widget_z_index(tree, cid));
    Cow::Owned(ordered)
}

impl LayoutTree {
    /// Returns the topmost concrete `WidgetId` hit by a point in global logical coordinates.
    pub fn hit_test(&self, tree: &WidgetTree, point: Point<f32>) -> Option<WidgetId> {
        self.hit_test_with_scroll(tree, point, |_| (0.0, 0.0))
    }

    /// Scroll-aware hit test translating coordinates across `Overflow::Scroll`/`Auto` containers.
    pub fn hit_test_with_scroll(
        &self,
        tree: &WidgetTree,
        point: Point<f32>,
        scroll_for: impl Fn(WidgetId) -> (f32, f32),
    ) -> Option<WidgetId> {
        self.hit_test_with_scroll_and_filter(tree, point, scroll_for, |_| false)
    }

    /// Scroll-aware hit test that skips any subtree for which `skip_subtree(id)` returns `true`
    /// (used to exclude `inert` subtrees from pointer hit-testing).
    pub fn hit_test_with_scroll_and_filter(
        &self,
        tree: &WidgetTree,
        point: Point<f32>,
        scroll_for: impl Fn(WidgetId) -> (f32, f32),
        skip_subtree: impl Fn(WidgetId) -> bool,
    ) -> Option<WidgetId> {
        let hit = self.hit_test_node(
            tree,
            tree.root_id(),
            point,
            None,
            StickyContext::default(),
            &scroll_for,
            &skip_subtree,
            tree.len(),
        );
        #[cfg(feature = "debug")]
        ironside_debug::debug_event!(
            ironside_debug::DebugLayer::Layout,
            ironside_debug::DebugEventKind::HitTest,
            "ui.layout.hit_test",
            match hit {
                Some(id) => format!("({:.1},{:.1}) -> widget:{}", point.x, point.y, id.as_u64()),
                None => format!("({:.1},{:.1}) -> none", point.x, point.y),
            };
            "pointer.x" => point.x,
            "pointer.y" => point.y,
            "hit.widget_id" => hit.map_or(-1i64, |id| i64::try_from(id.as_u64()).unwrap_or(i64::MAX)),
        );
        hit
    }

    /// Hit-tests a specific overlay subtree rooted at `overlay_id` (skipping nested overlays).
    pub fn hit_test_subtree(
        &self,
        tree: &WidgetTree,
        overlay_id: WidgetId,
        point: Point<f32>,
        scroll_for: impl Fn(WidgetId) -> (f32, f32),
    ) -> Option<WidgetId> {
        self.hit_test_subtree_with_filter(tree, overlay_id, point, scroll_for, |_| false)
    }

    /// Hit-tests a specific overlay subtree rooted at `overlay_id`, skipping subtrees matched by
    /// `skip_subtree`.
    pub fn hit_test_subtree_with_filter(
        &self,
        tree: &WidgetTree,
        overlay_id: WidgetId,
        point: Point<f32>,
        scroll_for: impl Fn(WidgetId) -> (f32, f32),
        skip_subtree: impl Fn(WidgetId) -> bool,
    ) -> Option<WidgetId> {
        if skip_subtree(overlay_id) {
            return None;
        }
        let widget = tree.get(overlay_id)?;
        let geom = self.computed_entry(overlay_id)?.geometry;
        let local_point = match widget
            .style()
            .and_then(|s| s.transform)
            .filter(|t| *t != Transform::identity())
        {
            Some(t) => inverse_point_around_rect(geom.rect, t, point)?,
            None => point,
        };
        let (child_clip, child_point) = resolve_child_clip_and_point(
            overlay_id,
            widget.style(),
            geom.rect,
            local_point,
            None,
            &scroll_for,
        )?;
        for &child_id in children_ordered_by_z(tree, widget.children()).iter().rev() {
            if let Some(hit) = self.hit_test_node(
                tree,
                child_id,
                child_point,
                child_clip,
                StickyContext::default(),
                &scroll_for,
                &skip_subtree,
                tree.len(),
            ) {
                return Some(hit);
            }
        }
        rect_contains_half_open(geom.rect, local_point).then_some(overlay_id)
    }

    #[allow(clippy::too_many_arguments)]
    fn hit_test_node<F: Fn(WidgetId) -> (f32, f32), S: Fn(WidgetId) -> bool>(
        &self,
        tree: &WidgetTree,
        id: WidgetId,
        point: Point<f32>,
        clip: Option<ClipBounds>,
        sticky: StickyContext,
        scroll_for: &F,
        skip_subtree: &S,
        remaining_steps: usize,
    ) -> Option<WidgetId> {
        if remaining_steps == 0 || skip_subtree(id) {
            return None;
        }
        let widget = tree.get(id)?;

        match widget.kind() {
            WidgetKind::Empty | WidgetKind::Overlay(_) => None,
            WidgetKind::Component => {
                let &child_id = widget.children().first()?;
                self.hit_test_node(
                    tree,
                    child_id,
                    point,
                    clip,
                    sticky,
                    scroll_for,
                    skip_subtree,
                    remaining_steps - 1,
                )
            }
            WidgetKind::Container
            | WidgetKind::Text(_)
            | WidgetKind::RichText(_)
            | WidgetKind::Placeholder { .. }
            | WidgetKind::Image { .. }
            | WidgetKind::VectorGraphic(_) => {
                let entry = self.computed_entry(id)?;
                let geom = entry.geometry;

                let overflow_x = widget
                    .style()
                    .map_or(Overflow::Visible, Style::effective_overflow_x);
                let overflow_y = widget
                    .style()
                    .map_or(Overflow::Visible, Style::effective_overflow_y);
                let is_scroll = overflow_x.is_scrollable() || overflow_y.is_scrollable();
                let direction = self.resolved_direction(id);
                let (sticky_dx, sticky_dy) =
                    sticky.sticky_delta(geom.rect, widget.style(), direction);
                let is_sticky = sticky_dx != 0.0 || sticky_dy != 0.0;

                // When not inside a scrolled coordinate space and not sticky-shifted, fast-prune.
                if !is_scroll
                    && !is_sticky
                    && sticky.scroll_viewport.is_none()
                    && let Some(bounds) = entry.subtree_bounds
                    && !bounds.contains_half_open(point.x, point.y)
                {
                    return None;
                }

                if let Some(c) = clip
                    && !c.contains(point)
                {
                    return None;
                }

                let unshifted_point = if is_sticky {
                    Point::new(point.x - sticky_dx, point.y - sticky_dy)
                } else {
                    point
                };
                let unshifted_clip = if is_sticky {
                    clip.map(|c| c.translate(-sticky_dx, -sticky_dy))
                } else {
                    clip
                };

                let (local_point, base_clip) = match widget
                    .style()
                    .and_then(|s| s.transform)
                    .filter(|t| *t != Transform::identity())
                {
                    Some(t) => {
                        let inv = inverse_point_around_rect(geom.rect, t, unshifted_point)?;
                        (inv, None)
                    }
                    None => (unshifted_point, unshifted_clip),
                };

                if let Some((child_clip, child_point)) = resolve_child_clip_and_point(
                    id,
                    widget.style(),
                    geom.rect,
                    local_point,
                    base_clip,
                    scroll_for,
                ) {
                    let child_sticky = if is_scroll {
                        let (raw_sx, raw_sy) = scroll_for(id);
                        sticky.with_scroll_container(
                            geom.rect,
                            if overflow_x.is_scrollable() {
                                raw_sx
                            } else {
                                0.0
                            },
                            if overflow_y.is_scrollable() {
                                raw_sy
                            } else {
                                0.0
                            },
                        )
                    } else {
                        sticky.with_container(geom.rect)
                    };
                    for &child_id in children_ordered_by_z(tree, widget.children()).iter().rev() {
                        if let Some(hit) = self.hit_test_node(
                            tree,
                            child_id,
                            child_point,
                            child_clip,
                            child_sticky,
                            scroll_for,
                            skip_subtree,
                            remaining_steps - 1,
                        ) {
                            return Some(hit);
                        }
                    }
                }

                rect_contains_half_open(geom.rect, local_point).then_some(id)
            }
        }
    }
}

/// Half-open clip region `[min_x, max_x) × [min_y, max_y)` supporting independent X/Y axis clipping.
#[derive(Debug, Clone, Copy)]
struct ClipBounds {
    min_x: f32,
    max_x: f32,
    min_y: f32,
    max_y: f32,
}

impl ClipBounds {
    fn from_axes(rect: Rect<f32>, clip_x: bool, clip_y: bool) -> Option<Self> {
        let (min_x, max_x) = if clip_x {
            if rect.width <= 0.0 {
                return None;
            }
            (rect.x, rect.x + rect.width)
        } else {
            (f32::NEG_INFINITY, f32::INFINITY)
        };
        let (min_y, max_y) = if clip_y {
            if rect.height <= 0.0 {
                return None;
            }
            (rect.y, rect.y + rect.height)
        } else {
            (f32::NEG_INFINITY, f32::INFINITY)
        };
        Some(Self {
            min_x,
            max_x,
            min_y,
            max_y,
        })
    }

    fn intersect(self, other: Self) -> Option<Self> {
        let min_x = self.min_x.max(other.min_x);
        let max_x = self.max_x.min(other.max_x);
        let min_y = self.min_y.max(other.min_y);
        let max_y = self.max_y.min(other.max_y);
        (min_x < max_x && min_y < max_y).then_some(Self {
            min_x,
            max_x,
            min_y,
            max_y,
        })
    }

    fn translate(self, dx: f32, dy: f32) -> Self {
        Self {
            min_x: self.min_x + dx,
            max_x: self.max_x + dx,
            min_y: self.min_y + dy,
            max_y: self.max_y + dy,
        }
    }

    #[inline]
    fn contains(self, point: Point<f32>) -> bool {
        point.x >= self.min_x
            && point.x < self.max_x
            && point.y >= self.min_y
            && point.y < self.max_y
    }
}

fn resolve_child_clip_and_point<F: Fn(WidgetId) -> (f32, f32)>(
    id: WidgetId,
    style: Option<&Style>,
    rect: Rect<f32>,
    point: Point<f32>,
    parent_clip: Option<ClipBounds>,
    scroll_for: &F,
) -> Option<(Option<ClipBounds>, Point<f32>)> {
    let overflow_x = style.map_or(Overflow::Visible, Style::effective_overflow_x);
    let overflow_y = style.map_or(Overflow::Visible, Style::effective_overflow_y);
    let clip_x = overflow_x.clips_children();
    let clip_y = overflow_y.clips_children();
    if !clip_x && !clip_y {
        return Some((parent_clip, point));
    }

    let node_clip = ClipBounds::from_axes(rect, clip_x, clip_y)?;
    let effective_clip = match parent_clip {
        Some(parent) => parent.intersect(node_clip)?,
        None => node_clip,
    };
    if !effective_clip.contains(point) {
        return None;
    }

    let scroll_x = overflow_x.is_scrollable();
    let scroll_y = overflow_y.is_scrollable();
    if scroll_x || scroll_y {
        let (raw_sx, raw_sy) = scroll_for(id);
        let sx = if scroll_x { raw_sx } else { 0.0 };
        let sy = if scroll_y { raw_sy } else { 0.0 };
        Some((
            Some(effective_clip.translate(sx, sy)),
            Point::new(point.x + sx, point.y + sy),
        ))
    } else {
        Some((Some(effective_clip), point))
    }
}

fn rect_contains_half_open(rect: Rect<f32>, point: Point<f32>) -> bool {
    rect.width > 0.0
        && rect.height > 0.0
        && point.x >= rect.x
        && point.x < rect.x + rect.width
        && point.y >= rect.y
        && point.y < rect.y + rect.height
}
