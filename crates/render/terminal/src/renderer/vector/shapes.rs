//! Primitive rasterization helpers (bars, polylines, polygons, ellipses, lines) for
//! [`super::render_vector_graphic`].

use ironside_core::semantic::VectorColor;
use ironside_core::style::{Color, TextModifiers};

use crate::cell::{CellBuffer, CellRect};

use super::ViewMapper;

const BLOCK_LEVELS: [char; 9] = [' ', '▁', '▂', '▃', '▄', '▅', '▆', '▇', '█'];

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_vector_rect(
    buffer: &mut CellBuffer,
    mapper: &ViewMapper,
    (x, y, width, height): (f32, f32, f32, f32),
    fill: Option<VectorColor>,
    stroke: Option<VectorColor>,
    current_color: Color,
    modifiers: TextModifiers,
    clip: CellRect,
) {
    if !x.is_finite()
        || !y.is_finite()
        || !width.is_finite()
        || !height.is_finite()
        || width <= 0.0
        || height <= 0.0
    {
        return;
    }
    let x0_f = mapper.map_x_f(x).clamp(0.0, mapper.width as f32);
    let x1_f = mapper.map_x_f(x + width).clamp(0.0, mapper.width as f32);
    let y0_f = mapper.map_y_f(y).clamp(0.0, mapper.height as f32);
    let y1_f = mapper.map_y_f(y + height).clamp(0.0, mapper.height as f32);

    let c0 = (x0_f.floor() as usize).min(mapper.width.saturating_sub(1));
    let c1 = (x1_f.ceil() as usize).max(c0 + 1).min(mapper.width);
    let r0 = (y0_f.floor() as usize).min(mapper.height.saturating_sub(1));
    let r1 = (y1_f.ceil() as usize).max(r0 + 1).min(mapper.height);

    if let Some(fill_vc) = fill {
        let color = fill_vc.resolve(current_color);
        if color.a > 0 {
            for r in r0..r1 {
                let overlap = (y1_f.min(r as f32 + 1.0) - y0_f.max(r as f32)).clamp(0.0, 1.0);
                let glyph = if r == r0 && overlap < 0.95 {
                    let level = (overlap * 8.0).round() as usize;
                    BLOCK_LEVELS[level.clamp(1, 8)]
                } else {
                    '█'
                };
                for c in c0..c1 {
                    put_glyph(
                        buffer,
                        mapper.left + c as i64,
                        mapper.top + r as i64,
                        glyph,
                        color,
                        modifiers,
                        clip,
                    );
                }
            }
            return;
        }
    }

    if let Some(stroke_vc) = stroke {
        let color = stroke_vc.resolve(current_color);
        if color.a == 0 {
            return;
        }
        let (x0, x1) = (mapper.left + c0 as i64, mapper.left + c1 as i64 - 1);
        let (y0, y1) = (mapper.top + r0 as i64, mapper.top + r1 as i64 - 1);
        if x0 == x1 && y0 == y1 {
            put_glyph(buffer, x0, y0, '□', color, modifiers, clip);
        } else {
            draw_line_segment(buffer, x0, y0, x1, y0, color, modifiers, Some('─'), clip);
            draw_line_segment(buffer, x0, y1, x1, y1, color, modifiers, Some('─'), clip);
            draw_line_segment(buffer, x0, y0, x0, y1, color, modifiers, Some('│'), clip);
            draw_line_segment(buffer, x1, y0, x1, y1, color, modifiers, Some('│'), clip);
            if x0 < x1 && y0 < y1 {
                put_glyph(buffer, x0, y0, '┌', color, modifiers, clip);
                put_glyph(buffer, x1, y0, '┐', color, modifiers, clip);
                put_glyph(buffer, x0, y1, '└', color, modifiers, clip);
                put_glyph(buffer, x1, y1, '┘', color, modifiers, clip);
            }
        }
    }
}

pub(super) fn draw_polyline(
    buffer: &mut CellBuffer,
    mapper: &ViewMapper,
    points: &[[f32; 2]],
    color: Color,
    modifiers: TextModifiers,
    clip: CellRect,
) {
    if points.is_empty() {
        return;
    }
    if points.len() == 1 {
        let [x, y] = points[0];
        put_glyph(
            buffer,
            mapper.map_x(x),
            mapper.map_y(y),
            '•',
            color,
            modifiers,
            clip,
        );
        return;
    }
    // Single-row compact sparkline: encode vertical trend with 8-level lower block glyphs.
    if mapper.height == 1 {
        let cols = mapper.width;
        let last_idx = points.len() - 1;
        for c in 0..cols {
            let t = if cols <= 1 {
                0.0
            } else {
                c as f32 / (cols - 1) as f32
            };
            let pos = t * last_idx as f32;
            let i0 = (pos.floor() as usize).min(last_idx);
            let i1 = (i0 + 1).min(last_idx);
            let frac = pos - i0 as f32;
            let y = points[i0][1] + (points[i1][1] - points[i0][1]) * frac;
            let norm = (1.0 - (y - mapper.vy) / mapper.vh).clamp(0.0, 1.0);
            let level = (norm * 7.0).round() as usize + 1;
            put_glyph(
                buffer,
                mapper.left + c as i64,
                mapper.top,
                BLOCK_LEVELS[level.clamp(1, 8)],
                color,
                modifiers,
                clip,
            );
        }
        return;
    }

    for seg in points.windows(2) {
        let [x1, y1] = seg[0];
        let [x2, y2] = seg[1];
        draw_line_segment(
            buffer,
            mapper.map_x(x1),
            mapper.map_y(y1),
            mapper.map_x(x2),
            mapper.map_y(y2),
            color,
            modifiers,
            None,
            clip,
        );
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_polygon(
    buffer: &mut CellBuffer,
    mapper: &ViewMapper,
    points: &[[f32; 2]],
    fill: Option<VectorColor>,
    stroke: Option<VectorColor>,
    current_color: Color,
    modifiers: TextModifiers,
    clip: CellRect,
) {
    if points.len() < 2 {
        return;
    }
    if let Some(fill_vc) = fill {
        let color = fill_vc.resolve(current_color);
        if color.a > 0 && points.len() >= 3 {
            for r in 0..mapper.height {
                let vy = mapper.vy + ((r as f32 + 0.5) / mapper.height as f32) * mapper.vh;
                for c in 0..mapper.width {
                    let vx = mapper.vx + ((c as f32 + 0.5) / mapper.width as f32) * mapper.vw;
                    if point_in_polygon(vx, vy, points) {
                        put_glyph(
                            buffer,
                            mapper.left + c as i64,
                            mapper.top + r as i64,
                            '▓',
                            color,
                            modifiers,
                            clip,
                        );
                    }
                }
            }
        }
    }
    if let Some(stroke_vc) = stroke {
        let color = stroke_vc.resolve(current_color);
        if color.a > 0 {
            draw_polyline(buffer, mapper, points, color, modifiers, clip);
            let first = points[0];
            let last = points[points.len() - 1];
            draw_line_segment(
                buffer,
                mapper.map_x(last[0]),
                mapper.map_y(last[1]),
                mapper.map_x(first[0]),
                mapper.map_y(first[1]),
                color,
                modifiers,
                None,
                clip,
            );
        }
    }
}

fn point_in_polygon(px: f32, py: f32, pts: &[[f32; 2]]) -> bool {
    let mut inside = false;
    let mut j = pts.len() - 1;
    for i in 0..pts.len() {
        let (xi, yi) = (pts[i][0], pts[i][1]);
        let (xj, yj) = (pts[j][0], pts[j][1]);
        if ((yi > py) != (yj > py)) && (px < (xj - xi) * (py - yi) / (yj - yi + f32::EPSILON) + xi)
        {
            inside = !inside;
        }
        j = i;
    }
    inside
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_ellipse(
    buffer: &mut CellBuffer,
    mapper: &ViewMapper,
    (cx, cy, rx, ry): (f32, f32, f32, f32),
    fill: Option<VectorColor>,
    stroke: Option<VectorColor>,
    current_color: Color,
    modifiers: TextModifiers,
    clip: CellRect,
) {
    let rx_c = (rx.abs() / mapper.vw) * mapper.width as f32;
    let ry_c = (ry.abs() / mapper.vh) * mapper.height as f32;
    let center_col = mapper.map_x(cx);
    let center_row = mapper.map_y(cy);

    if rx_c < 0.9 && ry_c < 0.9 {
        let (glyph, color) = if let Some(f) = fill {
            ('•', f.resolve(current_color))
        } else if let Some(s) = stroke {
            ('○', s.resolve(current_color))
        } else {
            ('•', current_color)
        };
        if color.a > 0 {
            put_glyph(
                buffer, center_col, center_row, glyph, color, modifiers, clip,
            );
        }
        return;
    }

    if let Some(fill_vc) = fill {
        let color = fill_vc.resolve(current_color);
        if color.a > 0 {
            let cx_f = mapper.map_x_f(cx);
            let cy_f = mapper.map_y_f(cy);
            let rx_safe = rx_c.max(0.5);
            let ry_safe = ry_c.max(0.5);
            let mut drew_any = false;
            for r in 0..mapper.height {
                let dy = (r as f32 + 0.5 - cy_f) / ry_safe;
                for c in 0..mapper.width {
                    let dx = (c as f32 + 0.5 - cx_f) / rx_safe;
                    if dx * dx + dy * dy <= 1.05 {
                        put_glyph(
                            buffer,
                            mapper.left + c as i64,
                            mapper.top + r as i64,
                            '●',
                            color,
                            modifiers,
                            clip,
                        );
                        drew_any = true;
                    }
                }
            }
            if !drew_any {
                put_glyph(buffer, center_col, center_row, '●', color, modifiers, clip);
            }
        }
    }

    if let Some(stroke_vc) = stroke {
        let color = stroke_vc.resolve(current_color);
        if color.a > 0 {
            let steps = 36;
            for i in 0..steps {
                let angle = (i as f32 / steps as f32) * std::f32::consts::TAU;
                put_glyph(
                    buffer,
                    mapper.map_x(cx + rx * angle.cos()),
                    mapper.map_y(cy + ry * angle.sin()),
                    '○',
                    color,
                    modifiers,
                    clip,
                );
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn draw_line_segment(
    buffer: &mut CellBuffer,
    x0: i64,
    y0: i64,
    x1: i64,
    y1: i64,
    color: Color,
    modifiers: TextModifiers,
    override_glyph: Option<char>,
    clip: CellRect,
) {
    let dx = (x1 - x0).abs();
    let dy = (y1 - y0).abs();
    let sx = if x0 < x1 { 1 } else { -1 };
    let sy = if y0 < y1 { 1 } else { -1 };
    let glyph = override_glyph.unwrap_or(if dy == 0 {
        '─'
    } else if dx == 0 {
        '│'
    } else if (sx > 0 && sy < 0) || (sx < 0 && sy > 0) {
        '╱'
    } else {
        '╲'
    });

    let mut err = dx - dy;
    let (mut cx, mut cy) = (x0, y0);
    loop {
        let ch = merge_axis_junction(buffer, cx, cy, glyph, clip);
        put_glyph(buffer, cx, cy, ch, color, modifiers, clip);
        if cx == x1 && cy == y1 {
            break;
        }
        let e2 = 2 * err;
        if e2 > -dy {
            err -= dy;
            cx += sx;
        }
        if e2 < dx {
            err += dx;
            cy += sy;
        }
    }
}

fn merge_axis_junction(
    buffer: &CellBuffer,
    x: i64,
    y: i64,
    incoming: char,
    clip: CellRect,
) -> char {
    let (Ok(col), Ok(row)) = (usize::try_from(x), usize::try_from(y)) else {
        return incoming;
    };
    if !clip.contains(col, row) {
        return incoming;
    }
    match (buffer.get(col, row).map(|c| c.ch), incoming) {
        (Some('│'), '─') | (Some('─'), '│') => '└',
        _ => incoming,
    }
}

pub(super) fn put_glyph(
    buffer: &mut CellBuffer,
    x: i64,
    y: i64,
    ch: char,
    fg: Color,
    modifiers: TextModifiers,
    clip: CellRect,
) {
    let (Ok(col), Ok(row)) = (usize::try_from(x), usize::try_from(y)) else {
        return;
    };
    if !clip.contains(col, row) {
        return;
    }
    buffer.set_cell_styled(col, row, ch, Some(fg), None, modifiers);
}
