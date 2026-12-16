use ironside_core::geometry::{Point, Rect};
use ironside_core::style::Overflow;
use ironside_core::types::WidgetId;
use ironside_core::widget::{Widget, WidgetKind, WidgetTree};

use super::tree::LayoutTree;

impl LayoutTree {
    /// Returns the topmost concrete `WidgetId` hit by a point in global logical coordinates.
    ///
    /// - Uses half-open bounds `[x, x + width) × [y, y + height)` and excludes zero-area nodes.
    /// - Traverses siblings in reverse paint order so later overlapping nodes (e.g. `StackLayout`) win.
    /// - Respects `Overflow::Clip` ancestors and prunes subtrees via exact subtree bounds.
    /// - Recurses transparently through `WidgetKind::Component`; `WidgetKind::Empty` is never hit.
    pub fn hit_test(&self, tree: &WidgetTree, point: Point<f32>) -> Option<WidgetId> {
        self.hit_test_node(tree, tree.root_id(), point, None, tree.len())
    }

    fn hit_test_node(
        &self,
        tree: &WidgetTree,
        id: WidgetId,
        point: Point<f32>,
        clip: Option<Rect<f32>>,
        remaining_steps: usize,
    ) -> Option<WidgetId> {
        if remaining_steps == 0 {
            return None;
        }
        let widget = tree.get(id)?;

        match widget.kind() {
            WidgetKind::Empty => None,
            WidgetKind::Component => {
                let &child_id = widget.children().first()?;
                self.hit_test_node(tree, child_id, point, clip, remaining_steps - 1)
            }
            WidgetKind::Container
            | WidgetKind::Text(_)
            | WidgetKind::Placeholder { .. }
            | WidgetKind::Image { .. }
            | WidgetKind::VectorGraphic(_) => {
                let entry = self.computed_entry(id)?;
                let bounds = entry.subtree_bounds?;
                if !bounds.contains_half_open(point.x, point.y) {
                    return None;
                }
                let geom = entry.geometry;

                let child_clip = if is_clip_container(widget) {
                    let effective_clip = match clip {
                        Some(parent_clip) => intersect_rects(parent_clip, geom.rect)?,
                        None => geom.rect,
                    };
                    if !rect_contains_half_open(effective_clip, point) {
                        return None;
                    }
                    Some(effective_clip)
                } else {
                    clip
                };

                for &child_id in widget.children().iter().rev() {
                    if let Some(hit) =
                        self.hit_test_node(tree, child_id, point, child_clip, remaining_steps - 1)
                    {
                        return Some(hit);
                    }
                }

                let in_self = rect_contains_half_open(geom.rect, point);
                let in_clip = clip.is_none_or(|c| rect_contains_half_open(c, point));
                if in_self && in_clip { Some(id) } else { None }
            }
        }
    }
}

fn is_clip_container(widget: &Widget) -> bool {
    widget.style().and_then(|s| s.overflow) == Some(Overflow::Clip)
}

fn rect_contains_half_open(rect: Rect<f32>, point: Point<f32>) -> bool {
    rect.width > 0.0
        && rect.height > 0.0
        && point.x >= rect.x
        && point.x < rect.x + rect.width
        && point.y >= rect.y
        && point.y < rect.y + rect.height
}

fn intersect_rects(a: Rect<f32>, b: Rect<f32>) -> Option<Rect<f32>> {
    let left = a.x.max(b.x);
    let top = a.y.max(b.y);
    let right = (a.x + a.width).min(b.x + b.width);
    let bottom = (a.y + a.height).min(b.y + b.height);
    let width = right - left;
    let height = bottom - top;
    if width > 0.0 && height > 0.0 {
        Some(Rect::new(left, top, width, height))
    } else {
        None
    }
}
