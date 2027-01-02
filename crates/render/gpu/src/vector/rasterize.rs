use ironside_core::geometry::{Point, Rect};
use ironside_core::scene::PathOp;
use ironside_core::semantic::{VectorGraphicData, VectorPrimitive};
use ironside_core::style::Color;
use tiny_skia::{FillRule, Paint, PathBuilder, Pixmap, Stroke, Transform};

use super::path_parse::{parse_svg_path, path_ops_to_skia_path};
use super::shapes::{build_poly_path, build_rect_path, draw_path};

pub(crate) const MAX_RASTER_DIM: u32 = 4096;
const DEFAULT_VECTOR_FONT_SIZE: f32 = 14.0;

#[derive(Debug, Clone, Copy)]
pub(crate) struct ViewBoxMapping {
    pub(crate) view_box: [f32; 4],
    pub(crate) fit_scale: f32,
    pub(crate) fitted_logical_rect: Rect<f32>,
    pub(crate) phys_w: u32,
    pub(crate) phys_h: u32,
}

impl ViewBoxMapping {
    pub(crate) fn compute(view_box: [f32; 4], target_rect: Rect<f32>, scale: f32) -> Option<Self> {
        let [min_x, min_y, vb_w, vb_h] = view_box;
        if ![
            min_x,
            min_y,
            vb_w,
            vb_h,
            target_rect.x,
            target_rect.y,
            target_rect.width,
            target_rect.height,
            scale,
        ]
        .iter()
        .all(|v| v.is_finite())
        {
            return None;
        }
        if vb_w <= 0.0 || vb_h <= 0.0 || target_rect.width <= 0.0 || target_rect.height <= 0.0 {
            return None;
        }

        let fit_scale = (target_rect.width / vb_w).min(target_rect.height / vb_h);
        if !fit_scale.is_finite() || fit_scale <= 0.0 {
            return None;
        }

        let fitted_w = vb_w * fit_scale;
        let fitted_h = vb_h * fit_scale;
        let offset_x = target_rect.x + (target_rect.width - fitted_w) * 0.5;
        let offset_y = target_rect.y + (target_rect.height - fitted_h) * 0.5;

        let phys_w = (fitted_w * scale).round().clamp(1.0, MAX_RASTER_DIM as f32) as u32;
        let phys_h = (fitted_h * scale).round().clamp(1.0, MAX_RASTER_DIM as f32) as u32;

        Some(Self {
            view_box,
            fit_scale,
            fitted_logical_rect: Rect::new(offset_x, offset_y, fitted_w, fitted_h),
            phys_w,
            phys_h,
        })
    }

    pub(crate) fn skia_transform(&self) -> Transform {
        let [min_x, min_y, vb_w, vb_h] = self.view_box;
        let sx = self.phys_w as f32 / vb_w;
        let sy = self.phys_h as f32 / vb_h;
        Transform::from_scale(sx, sy).pre_translate(-min_x, -min_y)
    }

    pub(crate) fn map_text_position(&self, x: f32, y: f32) -> Option<Point<f32>> {
        if !x.is_finite() || !y.is_finite() {
            return None;
        }
        let lx = self.fitted_logical_rect.x + (x - self.view_box[0]) * self.fit_scale;
        let ly = self.fitted_logical_rect.y + (y - self.view_box[1]) * self.fit_scale;
        Some(Point::new(lx, ly))
    }

    pub(crate) fn map_font_size(&self, font_size: Option<f32>) -> f32 {
        let base = font_size
            .filter(|fs| fs.is_finite() && *fs > 0.0)
            .unwrap_or(DEFAULT_VECTOR_FONT_SIZE);
        (base * self.fit_scale).max(1.0)
    }
}

pub(crate) enum VectorSegment<'a> {
    Raster {
        primitives: &'a [VectorPrimitive],
    },
    Text {
        position: Point<f32>,
        content: &'a str,
        color: Color,
        font_size: f32,
    },
}

pub(crate) fn split_vector_segments<'a>(
    data: &'a VectorGraphicData,
    mapping: &ViewBoxMapping,
    current_color: Color,
) -> Vec<VectorSegment<'a>> {
    let mut segments = Vec::new();
    let mut run_start: Option<usize> = None;

    for (idx, prim) in data.primitives.iter().enumerate() {
        match prim {
            VectorPrimitive::Text {
                x,
                y,
                content,
                fill,
                font_size,
            } => {
                if let Some(start) = run_start.take() {
                    segments.push(VectorSegment::Raster {
                        primitives: &data.primitives[start..idx],
                    });
                }
                if !content.is_empty()
                    && let Some(position) = mapping.map_text_position(*x, *y)
                {
                    segments.push(VectorSegment::Text {
                        position,
                        content,
                        color: fill
                            .map(|c| c.resolve(current_color))
                            .unwrap_or(Color::black()),
                        font_size: mapping.map_font_size(*font_size),
                    });
                }
            }
            _ => {
                if run_start.is_none() {
                    run_start = Some(idx);
                }
            }
        }
    }

    if let Some(start) = run_start {
        segments.push(VectorSegment::Raster {
            primitives: &data.primitives[start..],
        });
    }

    segments
}

pub(crate) fn rasterize_primitives_segment(
    primitives: &[VectorPrimitive],
    mapping: &ViewBoxMapping,
    current_color: Color,
) -> Option<Pixmap> {
    let mut pixmap = Pixmap::new(mapping.phys_w, mapping.phys_h)?;
    let transform = mapping.skia_transform();
    let mut drew_any = false;

    for prim in primitives {
        match prim {
            VectorPrimitive::Rect {
                x,
                y,
                width,
                height,
                rx,
                ry,
                fill,
                stroke,
                stroke_width,
                stroke_linecap,
                stroke_linejoin,
                ..
            } => {
                if ![*x, *y, *width, *height].iter().all(|v| v.is_finite())
                    || *width <= 0.0
                    || *height <= 0.0
                {
                    continue;
                }
                let Some(path) = build_rect_path(*x, *y, *width, *height, *rx, *ry) else {
                    continue;
                };
                drew_any |= draw_path(
                    &mut pixmap,
                    &path,
                    *fill,
                    *stroke,
                    *stroke_width,
                    *stroke_linecap,
                    *stroke_linejoin,
                    current_color,
                    transform,
                );
            }
            VectorPrimitive::Circle {
                cx,
                cy,
                r,
                fill,
                stroke,
                stroke_width,
                stroke_linecap,
                stroke_linejoin,
                ..
            } => {
                if ![*cx, *cy, *r].iter().all(|v| v.is_finite()) || *r <= 0.0 {
                    continue;
                }
                let Some(path) = PathBuilder::from_circle(*cx, *cy, *r) else {
                    continue;
                };
                drew_any |= draw_path(
                    &mut pixmap,
                    &path,
                    *fill,
                    *stroke,
                    *stroke_width,
                    *stroke_linecap,
                    *stroke_linejoin,
                    current_color,
                    transform,
                );
            }
            VectorPrimitive::Ellipse {
                cx,
                cy,
                rx,
                ry,
                fill,
                stroke,
                stroke_width,
                stroke_linecap,
                stroke_linejoin,
                ..
            } => {
                if ![*cx, *cy, *rx, *ry].iter().all(|v| v.is_finite()) || *rx <= 0.0 || *ry <= 0.0 {
                    continue;
                }
                let Some(rect) =
                    tiny_skia::Rect::from_xywh(*cx - *rx, *cy - *ry, *rx * 2.0, *ry * 2.0)
                else {
                    continue;
                };
                let Some(path) = PathBuilder::from_oval(rect) else {
                    continue;
                };
                drew_any |= draw_path(
                    &mut pixmap,
                    &path,
                    *fill,
                    *stroke,
                    *stroke_width,
                    *stroke_linecap,
                    *stroke_linejoin,
                    current_color,
                    transform,
                );
            }
            VectorPrimitive::Line {
                x1,
                y1,
                x2,
                y2,
                stroke,
                stroke_width,
                stroke_linecap,
                stroke_linejoin,
                ..
            } => {
                if ![*x1, *y1, *x2, *y2].iter().all(|v| v.is_finite()) {
                    continue;
                }
                let mut pb = PathBuilder::new();
                pb.move_to(*x1, *y1);
                pb.line_to(*x2, *y2);
                let Some(path) = pb.finish() else {
                    continue;
                };
                drew_any |= draw_path(
                    &mut pixmap,
                    &path,
                    None,
                    *stroke,
                    *stroke_width,
                    *stroke_linecap,
                    *stroke_linejoin,
                    current_color,
                    transform,
                );
            }
            VectorPrimitive::Polyline {
                points,
                fill,
                stroke,
                stroke_width,
                stroke_linecap,
                stroke_linejoin,
                ..
            }
            | VectorPrimitive::Polygon {
                points,
                fill,
                stroke,
                stroke_width,
                stroke_linecap,
                stroke_linejoin,
                ..
            } => {
                let closed = matches!(prim, VectorPrimitive::Polygon { .. });
                let Some(path) = build_poly_path(points, closed) else {
                    continue;
                };
                drew_any |= draw_path(
                    &mut pixmap,
                    &path,
                    *fill,
                    *stroke,
                    *stroke_width,
                    *stroke_linecap,
                    *stroke_linejoin,
                    current_color,
                    transform,
                );
            }
            VectorPrimitive::Path {
                d,
                fill,
                stroke,
                stroke_width,
                stroke_linecap,
                stroke_linejoin,
                ..
            } => {
                let Some(path) = parse_svg_path(d) else {
                    continue;
                };
                drew_any |= draw_path(
                    &mut pixmap,
                    &path,
                    *fill,
                    *stroke,
                    *stroke_width,
                    *stroke_linecap,
                    *stroke_linejoin,
                    current_color,
                    transform,
                );
            }
            VectorPrimitive::Text { .. } => {}
        }
    }

    drew_any.then_some(pixmap)
}

pub(crate) fn rasterize_draw_call_path(
    ops: &[PathOp],
    fill_color: Option<Color>,
    stroke_color: Color,
    stroke_width: f32,
    scale: f32,
) -> Option<(Rect<f32>, Pixmap)> {
    let fill = fill_color.filter(|c| c.a > 0);
    let has_stroke = stroke_color.a > 0 && stroke_width.is_finite() && stroke_width > 0.0;
    if ops.is_empty() || (fill.is_none() && !has_stroke) || !scale.is_finite() || scale <= 0.0 {
        return None;
    }

    let path = path_ops_to_skia_path(ops)?;
    let bounds = path.bounds();
    if ![bounds.left(), bounds.top(), bounds.right(), bounds.bottom()]
        .iter()
        .all(|v| v.is_finite())
    {
        return None;
    }

    let pad = if has_stroke {
        stroke_width.ceil() + 2.0
    } else {
        2.0
    };
    let min_x = (bounds.left() - pad).floor();
    let min_y = (bounds.top() - pad).floor();
    let max_x = (bounds.right() + pad).ceil();
    let max_y = (bounds.bottom() + pad).ceil();

    let logical_w = max_x - min_x;
    let logical_h = max_y - min_y;
    if !logical_w.is_finite() || !logical_h.is_finite() || logical_w <= 0.0 || logical_h <= 0.0 {
        return None;
    }

    let phys_w = (logical_w * scale).ceil().clamp(1.0, MAX_RASTER_DIM as f32) as u32;
    let phys_h = (logical_h * scale).ceil().clamp(1.0, MAX_RASTER_DIM as f32) as u32;
    let mut pixmap = Pixmap::new(phys_w, phys_h)?;

    let sx = phys_w as f32 / logical_w;
    let sy = phys_h as f32 / logical_h;
    let transform = Transform::from_scale(sx, sy).pre_translate(-min_x, -min_y);

    if let Some(fc) = fill {
        let mut paint = Paint::default();
        paint.set_color_rgba8(fc.r, fc.g, fc.b, fc.a);
        paint.anti_alias = true;
        pixmap.fill_path(&path, &paint, FillRule::Winding, transform, None);
    }

    if has_stroke {
        let mut paint = Paint::default();
        paint.set_color_rgba8(
            stroke_color.r,
            stroke_color.g,
            stroke_color.b,
            stroke_color.a,
        );
        paint.anti_alias = true;
        let stroke = Stroke {
            width: stroke_width,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, transform, None);
    }

    Some((Rect::new(min_x, min_y, logical_w, logical_h), pixmap))
}
