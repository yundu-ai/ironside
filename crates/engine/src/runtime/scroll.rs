use ironside_core::component::{PointerButton, PointerEventKind, ScrollDelta};
use ironside_core::geometry::Rect;
use ironside_core::types::WidgetId;
use ironside_core::widget::{Widget, WidgetTree};

use crate::layout::LayoutTree;

pub(crate) use super::scroll_bounds::{content_extent, max_scroll_bounds};
use super::{Runtime, RuntimeDirtyFlags};

const LINE_SCROLL_PX: f32 = 24.0;
const SCROLLBAR_THICKNESS_PX: f32 = 8.0;
const MIN_THUMB_PX: f32 = 16.0;

/// View-local scroll offset `(x, y)` in logical pixels for a scrollable container.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScrollOffset {
    pub x: f32,
    pub y: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScrollAxis {
    Vertical,
    Horizontal,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct ScrollbarDragState {
    pub(crate) container_id: WidgetId,
    pub(crate) axis: ScrollAxis,
    pub(crate) grab_offset: f32,
    pub(crate) track_start: f32,
    pub(crate) track_len: f32,
    pub(crate) thumb_len: f32,
    pub(crate) max_scroll: f32,
}

#[derive(Debug, Clone, Copy)]
struct ScrollbarMetrics {
    track: Rect<f32>,
    thumb_start: f32,
    thumb_len: f32,
    max_scroll: f32,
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
        let prev = self.scroll_offset(id);
        if (clamped.x - prev.x).abs() <= 1e-4 && (clamped.y - prev.y).abs() <= 1e-4 {
            return;
        }
        if clamped.x == 0.0 && clamped.y == 0.0 {
            self.scroll_offsets.remove(&id);
        } else {
            self.scroll_offsets.insert(id, clamped);
        }
        self.mark_dirty(RuntimeDirtyFlags::SCROLL);
    }

    /// Clamps all stored scroll offsets against each container's current `[0, max_scroll]` bounds
    /// computed from `layout`, removing entries whose widget disappeared, is no longer scrollable,
    /// or collapses back to `(0, 0)`. Returns `true` when any offset changed.
    pub fn clamp_scroll_offsets(&mut self, layout: &LayoutTree) -> bool {
        if self.scroll_offsets.is_empty() {
            return false;
        }
        let Some(tree) = self.widget_tree.as_ref() else {
            self.scroll_offsets.clear();
            self.mark_dirty(RuntimeDirtyFlags::SCROLL);
            return true;
        };

        let mut updates: Vec<(WidgetId, Option<ScrollOffset>)> = Vec::new();
        for (&id, &prev) in &self.scroll_offsets {
            let Some(widget) = tree.get(id) else {
                updates.push((id, None));
                continue;
            };
            let (can_x, can_y) = scrollable_axes(widget);
            if !can_x && !can_y {
                updates.push((id, None));
                continue;
            }
            let Some((max_x, max_y)) = max_scroll_bounds(tree, layout, id) else {
                continue;
            };
            let next = ScrollOffset {
                x: if can_x { prev.x.clamp(0.0, max_x) } else { 0.0 },
                y: if can_y { prev.y.clamp(0.0, max_y) } else { 0.0 },
            };
            if (next.x - prev.x).abs() > 1e-4 || (next.y - prev.y).abs() > 1e-4 {
                if next.x <= 1e-4 && next.y <= 1e-4 {
                    updates.push((id, None));
                } else {
                    updates.push((id, Some(next)));
                }
            }
        }

        if updates.is_empty() {
            return false;
        }
        for (id, next) in updates {
            match next {
                Some(offset) => {
                    self.scroll_offsets.insert(id, offset);
                }
                None => {
                    self.scroll_offsets.remove(&id);
                }
            }
        }
        self.mark_dirty(RuntimeDirtyFlags::SCROLL);
        true
    }

    /// Handles pointer interactions (thumb drag & track jump) on vertical or horizontal scrollbars.
    ///
    /// Returns `true` when the pointer event was consumed by a scrollbar.
    pub fn handle_scrollbar_pointer(
        &mut self,
        layout: &LayoutTree,
        kind: PointerEventKind,
        button: PointerButton,
        pos: (f32, f32),
    ) -> bool {
        match kind {
            PointerEventKind::Move => {
                let Some(drag) = self.scrollbar_drag else {
                    return false;
                };
                self.apply_scrollbar_drag(drag, pos);
                true
            }
            PointerEventKind::Up | PointerEventKind::Cancel => {
                if self.scrollbar_drag.take().is_some() {
                    self.mark_dirty(RuntimeDirtyFlags::SCROLL);
                    true
                } else {
                    false
                }
            }
            PointerEventKind::Down if button == PointerButton::Left => {
                let Some(tree) = self.widget_tree() else {
                    return false;
                };
                let Some((container_id, axis, metrics)) =
                    self.hit_test_scrollbar(tree, layout, pos)
                else {
                    return false;
                };
                let (coord, track_start, track_len) = match axis {
                    ScrollAxis::Vertical => (pos.1, metrics.track.y, metrics.track.height),
                    ScrollAxis::Horizontal => (pos.0, metrics.track.x, metrics.track.width),
                };
                let grab_offset = if coord >= metrics.thumb_start
                    && coord <= metrics.thumb_start + metrics.thumb_len
                {
                    coord - metrics.thumb_start
                } else {
                    metrics.thumb_len * 0.5
                };
                let drag = ScrollbarDragState {
                    container_id,
                    axis,
                    grab_offset,
                    track_start,
                    track_len,
                    thumb_len: metrics.thumb_len,
                    max_scroll: metrics.max_scroll,
                };
                self.scrollbar_drag = Some(drag);
                self.mark_dirty(RuntimeDirtyFlags::SCROLL);
                self.apply_scrollbar_drag(drag, pos);
                true
            }
            _ => false,
        }
    }

    fn apply_scrollbar_drag(&mut self, drag: ScrollbarDragState, pos: (f32, f32)) {
        let coord = match drag.axis {
            ScrollAxis::Vertical => pos.1,
            ScrollAxis::Horizontal => pos.0,
        };
        let travel = (drag.track_len - drag.thumb_len).max(1.0);
        let ratio = ((coord - drag.track_start - drag.grab_offset) / travel).clamp(0.0, 1.0);
        let target = ratio * drag.max_scroll;
        let mut cur = self.scroll_offset(drag.container_id);
        match drag.axis {
            ScrollAxis::Vertical => cur.y = target,
            ScrollAxis::Horizontal => cur.x = target,
        }
        self.set_scroll_offset(drag.container_id, cur);
    }

    fn hit_test_scrollbar(
        &self,
        tree: &WidgetTree,
        layout: &LayoutTree,
        pos: (f32, f32),
    ) -> Option<(WidgetId, ScrollAxis, ScrollbarMetrics)> {
        let mut hit = None;
        self.visit_scrollbars(tree, layout, tree.root_id(), (0.0, 0.0), pos, &mut hit);
        hit
    }

    fn visit_scrollbars(
        &self,
        tree: &WidgetTree,
        layout: &LayoutTree,
        id: WidgetId,
        anc_scroll: (f32, f32),
        pos: (f32, f32),
        best: &mut Option<(WidgetId, ScrollAxis, ScrollbarMetrics)>,
    ) {
        let Some(widget) = tree.get(id) else {
            return;
        };
        let mut next_scroll = anc_scroll;
        if is_scrollable(widget)
            && let Some(geom) = layout.geometry(id)
        {
            let rect = Rect::new(
                geom.rect.x - anc_scroll.0,
                geom.rect.y - anc_scroll.1,
                geom.rect.width,
                geom.rect.height,
            );
            if let Some((cw, ch)) = content_extent(tree, layout, id) {
                let (can_x, can_y) = scrollable_axes(widget);
                let off = self.scroll_offset(id);
                if can_y
                    && let Some(m) = vertical_bar_metrics(rect, ch, off.y)
                    && rect_contains_pt(m.track, pos)
                {
                    *best = Some((id, ScrollAxis::Vertical, m));
                }
                if can_x
                    && let Some(m) = horizontal_bar_metrics(rect, cw, off.x)
                    && rect_contains_pt(m.track, pos)
                {
                    *best = Some((id, ScrollAxis::Horizontal, m));
                }
                next_scroll = (
                    anc_scroll.0 + if can_x { off.x } else { 0.0 },
                    anc_scroll.1 + if can_y { off.y } else { 0.0 },
                );
            }
        }
        for &child_id in widget.children() {
            self.visit_scrollbars(tree, layout, child_id, next_scroll, pos, best);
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
            let (can_x, can_y) = scrollable_axes(widget);
            if (can_x || can_y)
                && let Some((max_x, max_y)) = max_scroll_bounds(tree, layout, id)
            {
                let prev = self.scroll_offset(id);
                let next = ScrollOffset {
                    x: if can_x {
                        (prev.x + dx).clamp(0.0, max_x)
                    } else {
                        prev.x
                    },
                    y: if can_y {
                        (prev.y + dy).clamp(0.0, max_y)
                    } else {
                        prev.y
                    },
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

fn rect_contains_pt(rect: Rect<f32>, pos: (f32, f32)) -> bool {
    pos.0 >= rect.x
        && pos.0 <= rect.x + rect.width
        && pos.1 >= rect.y
        && pos.1 <= rect.y + rect.height
}

fn vertical_bar_metrics(
    rect: Rect<f32>,
    content_h: f32,
    scroll_y: f32,
) -> Option<ScrollbarMetrics> {
    if rect.height <= 0.0 || rect.width < 6.0 || content_h <= rect.height + 0.5 {
        return None;
    }
    let bar_w = SCROLLBAR_THICKNESS_PX.min(rect.width * 0.25);
    let max_scroll = (content_h - rect.height).max(1.0);
    let ratio = (rect.height / content_h).clamp(0.1, 1.0);
    let thumb_len = (rect.height * ratio).max(MIN_THUMB_PX).min(rect.height);
    let thumb_start = rect.y + (scroll_y / max_scroll).clamp(0.0, 1.0) * (rect.height - thumb_len);
    Some(ScrollbarMetrics {
        track: Rect::new(rect.x + rect.width - bar_w, rect.y, bar_w, rect.height),
        thumb_start,
        thumb_len,
        max_scroll,
    })
}

fn horizontal_bar_metrics(
    rect: Rect<f32>,
    content_w: f32,
    scroll_x: f32,
) -> Option<ScrollbarMetrics> {
    if rect.width <= 0.0 || rect.height < 6.0 || content_w <= rect.width + 0.5 {
        return None;
    }
    let bar_h = SCROLLBAR_THICKNESS_PX.min(rect.height * 0.25);
    let max_scroll = (content_w - rect.width).max(1.0);
    let ratio = (rect.width / content_w).clamp(0.1, 1.0);
    let thumb_len = (rect.width * ratio).max(MIN_THUMB_PX).min(rect.width);
    let thumb_start = rect.x + (scroll_x / max_scroll).clamp(0.0, 1.0) * (rect.width - thumb_len);
    Some(ScrollbarMetrics {
        track: Rect::new(rect.x, rect.y + rect.height - bar_h, rect.width, bar_h),
        thumb_start,
        thumb_len,
        max_scroll,
    })
}

fn scrollable_axes(widget: &Widget) -> (bool, bool) {
    widget
        .style()
        .map(|s| {
            (
                s.effective_overflow_x().is_scrollable(),
                s.effective_overflow_y().is_scrollable(),
            )
        })
        .unwrap_or((false, false))
}

pub(super) fn is_scrollable(widget: &Widget) -> bool {
    let (can_x, can_y) = scrollable_axes(widget);
    can_x || can_y
}
