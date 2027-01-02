//! Deterministic terminal character fallback rasterizer for [`DrawCall::VectorGraphic`].
//!
//! Translates backend-agnostic [`VectorGraphicData`] primitives (checkmarks, grouped bar charts,
//! multi-series line charts, inline sparklines, circular progress rings, and generic vector shapes)
//! into readable Unicode/ASCII glyphs inside the target cell rectangle.

mod path;
mod shapes;

use ironside_core::geometry::Rect;
use ironside_core::semantic::{VectorColor, VectorGraphicData, VectorPrimitive};
use ironside_core::style::{Color, TextModifiers};

use crate::cell::{CellBuffer, CellRect};

use super::paint::write_line_at;
use super::primitives::LogicalRect;

use path::{draw_svg_path, parse_svg_subpaths};
use shapes::{
    draw_ellipse, draw_line_segment, draw_polygon, draw_polyline, draw_vector_rect, put_glyph,
};

/// Rasterizes a [`VectorGraphicData`] into `buffer` within `rect` clipped to `active_clip`.
pub(super) fn render_vector_graphic(
    buffer: &mut CellBuffer,
    rect: Rect<f32>,
    data: &VectorGraphicData,
    current_color: Color,
    modifiers: TextModifiers,
    active_clip: CellRect,
) {
    let Some(logical) = LogicalRect::from_rect(rect) else {
        return;
    };
    let Some(clip) = logical.intersect_cell_rect(active_clip) else {
        return;
    };

    if data.primitives.is_empty() {
        if !data.title.is_empty()
            && let Ok(row) = usize::try_from(logical.top)
        {
            write_line_at(
                buffer,
                logical.left,
                row,
                &data.title,
                Some(current_color),
                modifiers,
                clip,
            );
        }
        return;
    }

    if let Some(color) = detect_checkmark_color(data, current_color) {
        let cx = logical.left + (logical.right - logical.left) / 2;
        let cy = logical.top + (logical.bottom - logical.top) / 2;
        put_glyph(buffer, cx, cy, '✓', color, modifiers, clip);
        return;
    }

    let mapper = ViewMapper::new(data, logical);

    // Pass 1: Faint gridlines first, then axes and solid lines.
    paint_lines(
        buffer,
        &mapper,
        &data.primitives,
        current_color,
        modifiers,
        clip,
        true,
    );
    paint_lines(
        buffer,
        &mapper,
        &data.primitives,
        current_color,
        modifiers,
        clip,
        false,
    );

    // Pass 2: Bars, polylines, polygons, circles/ellipses, and paths.
    for prim in &data.primitives {
        match prim {
            VectorPrimitive::Rect {
                x,
                y,
                width,
                height,
                fill,
                stroke,
                ..
            } => {
                draw_vector_rect(
                    buffer,
                    &mapper,
                    (*x, *y, *width, *height),
                    *fill,
                    *stroke,
                    current_color,
                    modifiers,
                    clip,
                );
            }
            VectorPrimitive::Polyline {
                points,
                fill,
                stroke,
                ..
            } => {
                let color = resolve_color(*stroke, *fill, current_color);
                if color.a > 0 {
                    draw_polyline(buffer, &mapper, points, color, modifiers, clip);
                }
            }
            VectorPrimitive::Polygon {
                points,
                fill,
                stroke,
                ..
            } => {
                draw_polygon(
                    buffer,
                    &mapper,
                    points,
                    *fill,
                    *stroke,
                    current_color,
                    modifiers,
                    clip,
                );
            }
            VectorPrimitive::Circle {
                cx,
                cy,
                r,
                fill,
                stroke,
                ..
            } => {
                draw_ellipse(
                    buffer,
                    &mapper,
                    (*cx, *cy, *r, *r),
                    *fill,
                    *stroke,
                    current_color,
                    modifiers,
                    clip,
                );
            }
            VectorPrimitive::Ellipse {
                cx,
                cy,
                rx,
                ry,
                fill,
                stroke,
                ..
            } => {
                draw_ellipse(
                    buffer,
                    &mapper,
                    (*cx, *cy, *rx, *ry),
                    *fill,
                    *stroke,
                    current_color,
                    modifiers,
                    clip,
                );
            }
            VectorPrimitive::Path {
                d, fill, stroke, ..
            } => {
                let color = resolve_color(*stroke, *fill, current_color);
                if color.a > 0 {
                    draw_svg_path(buffer, &mapper, d, color, modifiers, clip);
                }
            }
            VectorPrimitive::Line { .. } | VectorPrimitive::Text { .. } => {}
        }
    }

    // Pass 3: Text labels on top so axes and bars never obscure tick labels.
    for prim in &data.primitives {
        if let VectorPrimitive::Text {
            x,
            y,
            content,
            fill,
            ..
        } = prim
            && !content.is_empty()
        {
            let color = resolve_color(*fill, None, current_color);
            if color.a == 0 {
                continue;
            }
            let col = mapper.map_x(*x);
            if let Ok(row) = usize::try_from(mapper.map_y(*y)) {
                write_line_at(buffer, col, row, content, Some(color), modifiers, clip);
            }
        }
    }
}

fn paint_lines(
    buffer: &mut CellBuffer,
    mapper: &ViewMapper,
    primitives: &[VectorPrimitive],
    current_color: Color,
    modifiers: TextModifiers,
    clip: CellRect,
    grid_pass: bool,
) {
    for prim in primitives {
        if let VectorPrimitive::Line {
            x1,
            y1,
            x2,
            y2,
            stroke,
            label,
            ..
        } = prim
        {
            let color = resolve_color(*stroke, None, current_color);
            if color.a == 0 {
                continue;
            }
            let is_grid = label.is_none() && color.a < 128;
            if is_grid != grid_pass {
                continue;
            }
            let line_mods = if is_grid {
                modifiers.union(TextModifiers::DIM)
            } else {
                modifiers
            };
            draw_line_segment(
                buffer,
                mapper.map_x(*x1),
                mapper.map_y(*y1),
                mapper.map_x(*x2),
                mapper.map_y(*y2),
                color,
                line_mods,
                is_grid.then_some('┄'),
                clip,
            );
        }
    }
}

pub(super) struct ViewMapper {
    pub(super) vx: f32,
    pub(super) vy: f32,
    pub(super) vw: f32,
    pub(super) vh: f32,
    pub(super) left: i64,
    pub(super) top: i64,
    pub(super) width: usize,
    pub(super) height: usize,
}

impl ViewMapper {
    fn new(data: &VectorGraphicData, logical: LogicalRect) -> Self {
        let [vx, vy, vw, vh] = data.view_box;
        let (vx, vy, vw, vh) = if vx.is_finite()
            && vy.is_finite()
            && vw.is_finite()
            && vh.is_finite()
            && vw > 0.0
            && vh > 0.0
        {
            (vx, vy, vw, vh)
        } else {
            infer_bounds(&data.primitives)
        };
        Self {
            vx,
            vy,
            vw,
            vh,
            left: logical.left,
            top: logical.top,
            width: (logical.right - logical.left).max(1) as usize,
            height: (logical.bottom - logical.top).max(1) as usize,
        }
    }

    pub(super) fn map_x(&self, x: f32) -> i64 {
        let nx = ((x - self.vx) / self.vw).clamp(0.0, 1.0);
        self.left + (nx * self.width.saturating_sub(1) as f32).round() as i64
    }

    pub(super) fn map_y(&self, y: f32) -> i64 {
        let ny = ((y - self.vy) / self.vh).clamp(0.0, 1.0);
        self.top + (ny * self.height.saturating_sub(1) as f32).round() as i64
    }

    pub(super) fn map_x_f(&self, x: f32) -> f32 {
        ((x - self.vx) / self.vw) * self.width as f32
    }

    pub(super) fn map_y_f(&self, y: f32) -> f32 {
        ((y - self.vy) / self.vh) * self.height as f32
    }
}

fn infer_bounds(prims: &[VectorPrimitive]) -> (f32, f32, f32, f32) {
    let (mut min_x, mut min_y) = (f32::INFINITY, f32::INFINITY);
    let (mut max_x, mut max_y) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    let mut include = |x: f32, y: f32| {
        if x.is_finite() && y.is_finite() {
            min_x = min_x.min(x);
            min_y = min_y.min(y);
            max_x = max_x.max(x);
            max_y = max_y.max(y);
        }
    };
    for prim in prims {
        match prim {
            VectorPrimitive::Rect {
                x,
                y,
                width,
                height,
                ..
            } => {
                include(*x, *y);
                include(*x + *width, *y + *height);
            }
            VectorPrimitive::Circle { cx, cy, r, .. } => {
                include(*cx - *r, *cy - *r);
                include(*cx + *r, *cy + *r);
            }
            VectorPrimitive::Ellipse { cx, cy, rx, ry, .. } => {
                include(*cx - *rx, *cy - *ry);
                include(*cx + *rx, *cy + *ry);
            }
            VectorPrimitive::Line { x1, y1, x2, y2, .. } => {
                include(*x1, *y1);
                include(*x2, *y2);
            }
            VectorPrimitive::Polyline { points, .. } | VectorPrimitive::Polygon { points, .. } => {
                for &[x, y] in points {
                    include(x, y);
                }
            }
            VectorPrimitive::Text { x, y, .. } => include(*x, *y),
            VectorPrimitive::Path { d, .. } => {
                for seg in parse_svg_subpaths(d) {
                    for [x, y] in seg {
                        include(x, y);
                    }
                }
            }
        }
    }
    if !min_x.is_finite() || !max_x.is_finite() || max_x <= min_x || max_y <= min_y {
        (0.0, 0.0, 1.0, 1.0)
    } else {
        (min_x, min_y, max_x - min_x, max_y - min_y)
    }
}

fn detect_checkmark_color(data: &VectorGraphicData, current_color: Color) -> Option<Color> {
    if data.primitives.len() > 2 {
        return None;
    }
    let title_l = data.title.trim().to_ascii_lowercase();
    let title_is_check = matches!(title_l.as_str(), "[x]" | "check" | "checkmark" | "tick");

    for prim in &data.primitives {
        match prim {
            VectorPrimitive::Path {
                d,
                fill,
                stroke,
                label,
                ..
            } => {
                let label_is_check = label.as_deref().is_some_and(|l| {
                    matches!(
                        l.to_ascii_lowercase().as_str(),
                        "checked" | "checkmark" | "tick"
                    )
                });
                let geom_is_check = parse_svg_subpaths(d)
                    .first()
                    .is_some_and(|pts| is_checkmark_points(pts));
                if title_is_check || label_is_check || geom_is_check {
                    return Some(resolve_color(*stroke, *fill, current_color));
                }
            }
            VectorPrimitive::Polyline {
                points,
                fill,
                stroke,
                label,
                ..
            } => {
                let label_is_check = label.as_deref().is_some_and(|l| {
                    matches!(
                        l.to_ascii_lowercase().as_str(),
                        "checked" | "checkmark" | "tick"
                    )
                });
                if title_is_check || label_is_check || is_checkmark_points(points) {
                    return Some(resolve_color(*stroke, *fill, current_color));
                }
            }
            _ => {}
        }
    }
    None
}

fn is_checkmark_points(pts: &[[f32; 2]]) -> bool {
    if pts.len() != 3 {
        return false;
    }
    let [p0, p1, p2] = [pts[0], pts[1], pts[2]];
    p0[0] < p1[0] && p1[0] < p2[0] && p1[1] > p0[1] && p1[1] > p2[1] && p2[1] <= p0[1]
}

fn resolve_color(
    primary: Option<VectorColor>,
    fallback: Option<VectorColor>,
    current: Color,
) -> Color {
    primary
        .or(fallback)
        .map_or(current, |vc| vc.resolve(current))
}
