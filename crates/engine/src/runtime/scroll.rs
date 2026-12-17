use ironside_core::component::ScrollDelta;
use ironside_core::types::WidgetId;
use ironside_core::widget::{Widget, WidgetTree};

use crate::layout::LayoutTree;

use super::Runtime;

const LINE_SCROLL_PX: f32 = 24.0;

/// View-local scroll offset `(x, y)` in logical pixels for a scrollable container.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScrollOffset {
    pub x: f32,
    pub y: f32,
}

impl Runtime {
    pub fn scroll_offset(&self, id: WidgetId) -> ScrollOffset {
        self.scroll_offsets.get(&id).copied().unwrap_or_default()
    }

    pub fn set_scroll_offset(&mut self, id: WidgetId, offset: ScrollOffset) {
        let clamped = ScrollOffset {
            x: if offset.x.is_finite() {
                offset.x.max(0.0)
            } else {
                0.0
            },
            y: if offset.y.is_finite() {
                offset.y.max(0.0)
            } else {
                0.0
            },
        };
        if clamped.x == 0.0 && clamped.y == 0.0 {
            self.scroll_offsets.remove(&id);
        } else {
            self.scroll_offsets.insert(id, clamped);
        }
    }

    /// Consumes a wheel scroll delta on the nearest scrollable ancestor that can still move along
    /// the scroll axis; bubbles to outer scrollable ancestors when at the scroll boundary.
    pub fn handle_wheel(
        &mut self,
        layout: &LayoutTree,
        target_id: WidgetId,
        delta: ScrollDelta,
    ) -> bool {
        let Some(tree) = self.widget_tree() else {
            return false;
        };
        let (dx, dy) = match delta {
            ScrollDelta::Lines(x, y) => (x * LINE_SCROLL_PX, y * LINE_SCROLL_PX),
            ScrollDelta::Pixels(x, y) => (x, y),
        };

        let mut cur = Some(target_id);
        while let Some(id) = cur {
            let Some(widget) = tree.get(id) else {
                break;
            };
            if is_scrollable(widget)
                && let Some((max_x, max_y)) = max_scroll_bounds(tree, layout, id)
            {
                let prev = self.scroll_offset(id);
                let next = ScrollOffset {
                    x: (prev.x + dx).clamp(0.0, max_x),
                    y: (prev.y + dy).clamp(0.0, max_y),
                };
                if (next.x - prev.x).abs() > 1e-4 || (next.y - prev.y).abs() > 1e-4 {
                    self.set_scroll_offset(id, next);
                    return true;
                }
            }
            cur = widget.parent();
        }
        false
    }

    /// Adjusts scrollable ancestors so `target_id` is visible inside each ancestor's viewport.
    pub fn scroll_into_view(&mut self, layout: &LayoutTree, target_id: WidgetId) -> bool {
        let Some(tree) = self.widget_tree() else {
            return false;
        };
        let Some(target_geom) = layout.geometry(target_id) else {
            return false;
        };
        let mut updates = Vec::new();
        let mut cur = tree.get(target_id).and_then(Widget::parent);
        while let Some(id) = cur {
            let Some(widget) = tree.get(id) else {
                break;
            };
            if is_scrollable(widget)
                && let Some(vp) = layout.geometry(id)
                && let Some((max_x, max_y)) = max_scroll_bounds(tree, layout, id)
            {
                let prev = self.scroll_offset(id);
                let rel_top = target_geom.rect.y - vp.rect.y;
                let rel_bottom = rel_top + target_geom.rect.height;
                let mut next_y = prev.y;
                if rel_top < next_y {
                    next_y = rel_top;
                } else if rel_bottom > next_y + vp.rect.height {
                    next_y = rel_bottom - vp.rect.height;
                }

                let rel_left = target_geom.rect.x - vp.rect.x;
                let rel_right = rel_left + target_geom.rect.width;
                let mut next_x = prev.x;
                if rel_left < next_x {
                    next_x = rel_left;
                } else if rel_right > next_x + vp.rect.width {
                    next_x = rel_right - vp.rect.width;
                }

                let next = ScrollOffset {
                    x: next_x.clamp(0.0, max_x),
                    y: next_y.clamp(0.0, max_y),
                };
                if (next.x - prev.x).abs() > 1e-4 || (next.y - prev.y).abs() > 1e-4 {
                    updates.push((id, next));
                }
            }
            cur = widget.parent();
        }
        let changed = !updates.is_empty();
        for (id, next) in updates {
            self.set_scroll_offset(id, next);
        }
        changed
    }
}

pub(crate) fn content_extent(
    tree: &WidgetTree,
    layout: &LayoutTree,
    container_id: WidgetId,
) -> Option<(f32, f32)> {
    let vp = layout.geometry(container_id)?.rect;
    let widget = tree.get(container_id)?;
    let mut max_right = vp.x + vp.width;
    let mut max_bottom = vp.y + vp.height;
    collect_descendant_extents(tree, layout, widget, &mut max_right, &mut max_bottom);
    Some(((max_right - vp.x).max(0.0), (max_bottom - vp.y).max(0.0)))
}

fn collect_descendant_extents(
    tree: &WidgetTree,
    layout: &LayoutTree,
    widget: &Widget,
    max_right: &mut f32,
    max_bottom: &mut f32,
) {
    for &child_id in widget.children() {
        let Some(child) = tree.get(child_id) else {
            continue;
        };
        if let Some(geom) = layout.geometry(child_id) {
            *max_right = max_right.max(geom.rect.x + geom.rect.width);
            *max_bottom = max_bottom.max(geom.rect.y + geom.rect.height);
        }
        collect_descendant_extents(tree, layout, child, max_right, max_bottom);
    }
}

fn max_scroll_bounds(
    tree: &WidgetTree,
    layout: &LayoutTree,
    container_id: WidgetId,
) -> Option<(f32, f32)> {
    let vp = layout.geometry(container_id)?.rect;
    let (cw, ch) = content_extent(tree, layout, container_id)?;
    Some(((cw - vp.width).max(0.0), (ch - vp.height).max(0.0)))
}

fn is_scrollable(widget: &Widget) -> bool {
    widget
        .style()
        .and_then(|s| s.overflow)
        .is_some_and(ironside_core::style::Overflow::is_scrollable)
}
