use ironside_core::geometry::Rect;
use ironside_core::scene::{DrawCall, RenderScene};
use ironside_core::style::{Color, Overflow};
use ironside_core::types::WidgetId;
use ironside_core::widget::WidgetTree;

use super::super::tree::LayoutTree;

/// Emits vertical and horizontal scrollbars when content overflows `rect`.
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_scrollbars_if_needed(
    scene: &mut RenderScene,
    tree: &WidgetTree,
    layout: &LayoutTree,
    id: WidgetId,
    rect: Rect<f32>,
    overflow_x: Overflow,
    overflow_y: Overflow,
    scroll: (f32, f32),
    is_cell_grid: bool,
    is_rtl: bool,
) {
    let Some((content_w, content_h)) = crate::runtime::scroll::content_extent(tree, layout, id)
    else {
        return;
    };
    let min_span = if is_cell_grid { 3.0 } else { 6.0 };
    let bar_size = if is_cell_grid {
        1.0
    } else {
        3.0_f32.min(rect.width * 0.25).min(rect.height * 0.25)
    };
    let radius = if is_cell_grid { 0.0 } else { bar_size * 0.5 };
    let min_thumb = if is_cell_grid { 1.0 } else { 24.0 };

    let v_overflows = overflow_y.is_scrollable() && content_h > rect.height + 0.5;
    if overflow_y.is_scrollable()
        && rect.height > 0.0
        && rect.width >= min_span
        && (v_overflows || overflow_y == Overflow::Scroll)
    {
        let inset = if is_cell_grid { 0.0 } else { 2.0 };
        let track_x = if is_rtl {
            rect.x + inset
        } else {
            rect.x + rect.width - bar_size - inset
        };
        if is_cell_grid {
            scene.add_draw_call(DrawCall::Rectangle {
                rect: Rect::new(track_x, rect.y, bar_size, rect.height),
                color: Color::rgba(120, 130, 145, 50),
                corner_radius: radius,
                border: None,
            });
        }
        if v_overflows {
            let ratio = (rect.height / content_h).clamp(0.1, 1.0);
            let thumb_h = (rect.height * ratio).max(min_thumb).min(rect.height);
            let max_scroll = (content_h - rect.height).max(1.0);
            let thumb_y =
                rect.y + (scroll.1 / max_scroll).clamp(0.0, 1.0) * (rect.height - thumb_h);
            scene.add_draw_call(DrawCall::Rectangle {
                rect: Rect::new(track_x, thumb_y, bar_size, thumb_h),
                color: Color::rgba(120, 125, 135, 95),
                corner_radius: radius,
                border: None,
            });
        }
    }

    let h_overflows = overflow_x.is_scrollable() && content_w > rect.width + 0.5;
    if overflow_x.is_scrollable()
        && rect.width > 0.0
        && rect.height >= min_span
        && (h_overflows || overflow_x == Overflow::Scroll)
    {
        let track_y = rect.y + rect.height - bar_size;
        let track_w = if v_overflows {
            (rect.width - bar_size).max(0.0)
        } else {
            rect.width
        };
        let track_x = if v_overflows && is_rtl {
            rect.x + bar_size
        } else {
            rect.x
        };
        if track_w > 0.0 {
            scene.add_draw_call(DrawCall::Rectangle {
                rect: Rect::new(track_x, track_y, track_w, bar_size),
                color: Color::rgba(120, 130, 145, 50),
                corner_radius: radius,
                border: None,
            });
            let ratio = (rect.width / content_w).clamp(0.1, 1.0);
            let thumb_w = (track_w * ratio).max(min_thumb).min(track_w);
            let max_scroll = (content_w - rect.width).max(1.0);
            let thumb_x = track_x + (scroll.0 / max_scroll).clamp(0.0, 1.0) * (track_w - thumb_w);
            scene.add_draw_call(DrawCall::Rectangle {
                rect: Rect::new(thumb_x, track_y, thumb_w, bar_size),
                color: Color::rgba(160, 170, 185, 160),
                corner_radius: radius,
                border: None,
            });
        }
    }
}
