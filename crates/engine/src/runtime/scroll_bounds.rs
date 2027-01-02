//! Scrollable content extent and maximum scroll bounds computation.
//!
//! Descendants are measured through unclipped ancestors only: once a child clips its own
//! overflow (`Clip`/`Scroll`/`Auto`), its subtree cannot contribute to an ancestor's scrollable
//! content extent. This keeps virtualized lists (with huge virtual tracks inside a clipped
//! viewport) from inflating outer page scroll bounds.

use ironside_core::types::WidgetId;
use ironside_core::widget::{Widget, WidgetTree};

use crate::layout::LayoutTree;

/// Computes the maximum scrollable `(x, y)` offset for `container_id` against its viewport rect.
pub fn max_scroll_bounds(
    tree: &WidgetTree,
    layout: &LayoutTree,
    container_id: WidgetId,
) -> Option<(f32, f32)> {
    let vp = layout.geometry(container_id)?.rect;
    let (cw, ch) = content_extent(tree, layout, container_id)?;
    Some(((cw - vp.width).max(0.0), (ch - vp.height).max(0.0)))
}

/// Computes the `(width, height)` of `container_id`'s scrollable content extent.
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
        let clips_children = child.style().is_some_and(|style| {
            style.effective_overflow_x().clips_children()
                || style.effective_overflow_y().clips_children()
        });
        if !clips_children {
            collect_descendant_extents(tree, layout, child, max_right, max_bottom);
        }
    }
}
