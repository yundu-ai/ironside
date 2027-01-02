//! Software rasterization of vector `DrawCall::Path` and `DrawCall::VectorGraphic` via `tiny-skia`.

use ironside_core::geometry::Rect;
use ironside_core::scene::PathOp;
use ironside_core::semantic::{VectorColor, VectorGraphicData, VectorPrimitive};
use ironside_core::style::{Color, CornerRadii};
use svgtypes::{PathParser, PathSegment};
use tiny_skia::{
    FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Stroke,
    Transform as SkTransform,
};

use crate::clip_layer::{build_rounded_rect_path, to_skia_color};

/// Rasterizes a `DrawCall::Path` (optional fill and/or stroke).
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_path_ops(
    pixmap: &mut Pixmap,
    ops: &[PathOp],
    fill: Option<Color>,
    stroke_color: Option<Color>,
    stroke_width: f32,
    opacity: f32,
    transform: SkTransform,
    mask: Option<&Mask>,
) {
    let mut pb = PathBuilder::new();
    for op in ops {
        match *op {
            PathOp::MoveTo(p) => pb.move_to(p.x, p.y),
            PathOp::LineTo(p) => pb.line_to(p.x, p.y),
            PathOp::QuadraticCurveTo { control, end } => {
                pb.quad_to(control.x, control.y, end.x, end.y)
            }
            PathOp::CubicCurveTo {
                control1,
                control2,
                end,
            } => pb.cubic_to(control1.x, control1.y, control2.x, control2.y, end.x, end.y),
            PathOp::ClosePath => pb.close(),
        }
    }
    let Some(path) = pb.finish() else { return };
    if let Some(c) = fill
        && c.a > 0
    {
        let mut paint = Paint::default();
        paint.set_color(to_skia_color(c, opacity));
        paint.anti_alias = true;
        pixmap.fill_path(&path, &paint, FillRule::Winding, transform, mask);
    }
    if let Some(c) = stroke_color
        && c.a > 0
        && stroke_width > 0.0
    {
        let mut paint = Paint::default();
        paint.set_color(to_skia_color(c, opacity));
        paint.anti_alias = true;
        let stroke = Stroke {
            width: stroke_width,
            line_cap: LineCap::Round,
            line_join: LineJoin::Round,
            ..Stroke::default()
        };
        pixmap.stroke_path(&path, &paint, &stroke, transform, mask);
    }
}

/// Rasterizes a [`VectorGraphicData`] clipped strictly to its `view_box` mapped inside `bounds`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_vector_graphic(
    pixmap: &mut Pixmap,
    graphic: &VectorGraphicData,
    bounds: Rect<f32>,
    current_color: Color,
    opacity: f32,
    transform: SkTransform,
    mask: Option<&Mask>,
) {
    if bounds.width <= 0.0 || bounds.height <= 0.0 {
        return;
    }
    let [vx, vy, vw, vh] = graphic.view_box;
    if vw <= 0.0 || vh <= 0.0 {
        return;
    }
    let scale = (bounds.width / vw).min(bounds.height / vh);
    let dx = bounds.x + (bounds.width - vw * scale) * 0.5 - vx * scale;
    let dy = bounds.y + (bounds.height - vh * scale) * 0.5 - vy * scale;
    let vg_xform = transform.pre_concat(SkTransform::from_row(scale, 0.0, 0.0, scale, dx, dy));

    let clip_rect = Rect::new(
        bounds.x + (bounds.width - vw * scale) * 0.5,
        bounds.y + (bounds.height - vh * scale) * 0.5,
        vw * scale,
        vh * scale,
    );
    let Some(mut clip_mask) = Mask::new(pixmap.width(), pixmap.height()) else {
        return;
    };
    if let Some(p) = build_rounded_rect_path(clip_rect, CornerRadii::uniform(0.0)) {
        clip_mask.fill_path(&p, FillRule::Winding, true, transform);
    }
    if let Some(parent) = mask {
        for (d, &s) in clip_mask.data_mut().iter_mut().zip(parent.data().iter()) {
            *d = ((u16::from(*d) * u16::from(s) + 127) / 255) as u8;
        }
    }

    for prim in &graphic.primitives {
        match prim {
            VectorPrimitive::Rect {
                x,
                y,
                width,
                height,
                rx,
                fill,
                stroke,
                stroke_width,
                ..
            } => {
                let r = Rect::new(*x, *y, *width, *height);
                if let Some(path) =
                    build_rounded_rect_path(r, CornerRadii::uniform(rx.unwrap_or(0.0)))
                {
                    paint_svg_path(
                        pixmap,
                        &path,
                        *fill,
                        *stroke,
                        stroke_width.unwrap_or(1.0),
                        current_color,
                        opacity,
                        vg_xform,
                        Some(&clip_mask),
                    );
                }
            }
            VectorPrimitive::Circle {
                cx,
                cy,
                r,
                fill,
                stroke,
                stroke_width,
                ..
            } => {
                if let Some(path) = PathBuilder::from_circle(*cx, *cy, *r) {
                    paint_svg_path(
                        pixmap,
                        &path,
                        *fill,
                        *stroke,
                        stroke_width.unwrap_or(1.0),
                        current_color,
                        opacity,
                        vg_xform,
                        Some(&clip_mask),
                    );
                }
            }
            VectorPrimitive::Ellipse {
                cx,
                cy,
                rx,
                ry,
                fill,
                stroke,
                stroke_width,
                ..
            } => {
                if let Some(r) = tiny_skia::Rect::from_xywh(cx - rx, cy - ry, rx * 2.0, ry * 2.0)
                    && let Some(path) = Some(PathBuilder::from_oval(r)).flatten()
                {
                    paint_svg_path(
                        pixmap,
                        &path,
                        *fill,
                        *stroke,
                        stroke_width.unwrap_or(1.0),
                        current_color,
                        opacity,
                        vg_xform,
                        Some(&clip_mask),
                    );
                }
            }
            VectorPrimitive::Line {
                x1,
                y1,
                x2,
                y2,
                stroke,
                stroke_width,
                ..
            } => {
                let mut pb = PathBuilder::new();
                pb.move_to(*x1, *y1);
                pb.line_to(*x2, *y2);
                if let Some(path) = pb.finish() {
                    paint_svg_path(
                        pixmap,
                        &path,
                        None,
                        *stroke,
                        stroke_width.unwrap_or(1.0),
                        current_color,
                        opacity,
                        vg_xform,
                        Some(&clip_mask),
                    );
                }
            }
            VectorPrimitive::Polyline {
                points,
                fill,
                stroke,
                stroke_width,
                ..
            }
            | VectorPrimitive::Polygon {
                points,
                fill,
                stroke,
                stroke_width,
                ..
            } => {
                let mut pb = PathBuilder::new();
                if let Some(&[x0, y0]) = points.first() {
                    pb.move_to(x0, y0);
                    for &[x, y] in &points[1..] {
                        pb.line_to(x, y);
                    }
                    if matches!(prim, VectorPrimitive::Polygon { .. }) {
                        pb.close();
                    }
                }
                if let Some(path) = pb.finish() {
                    paint_svg_path(
                        pixmap,
                        &path,
                        *fill,
                        *stroke,
                        stroke_width.unwrap_or(1.0),
                        current_color,
                        opacity,
                        vg_xform,
                        Some(&clip_mask),
                    );
                }
            }
            VectorPrimitive::Path {
                d,
                fill,
                stroke,
                stroke_width,
                ..
            } => {
                if let Some(path) = parse_svg_path(d) {
                    paint_svg_path(
                        pixmap,
                        &path,
                        *fill,
                        *stroke,
                        stroke_width.unwrap_or(1.0),
                        current_color,
                        opacity,
                        vg_xform,
                        Some(&clip_mask),
                    );
                }
            }
            VectorPrimitive::Text { .. } => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_svg_path(
    pixmap: &mut Pixmap,
    path: &Path,
    fill: Option<VectorColor>,
    stroke: Option<VectorColor>,
    stroke_width: f32,
    current_color: Color,
    opacity: f32,
    transform: SkTransform,
    mask: Option<&Mask>,
) {
    if let Some(vc) = fill {
        let c = vc.resolve(current_color);
        if c.a > 0 {
            let mut paint = Paint::default();
            paint.set_color(to_skia_color(c, opacity));
            paint.anti_alias = true;
            pixmap.fill_path(path, &paint, FillRule::Winding, transform, mask);
        }
    }
    if stroke_width > 0.0
        && let Some(vc) = stroke
    {
        let c = vc.resolve(current_color);
        if c.a > 0 {
            let mut paint = Paint::default();
            paint.set_color(to_skia_color(c, opacity));
            paint.anti_alias = true;
            let sk_stroke = Stroke {
                width: stroke_width,
                line_cap: LineCap::Round,
                line_join: LineJoin::Round,
                ..Stroke::default()
            };
            pixmap.stroke_path(path, &paint, &sk_stroke, transform, mask);
        }
    }
}

fn parse_svg_path(d: &str) -> Option<Path> {
    let mut pb = PathBuilder::new();
    let (mut cx, mut cy) = (0.0_f32, 0.0_f32);
    let (mut sx, mut sy) = (0.0_f32, 0.0_f32);
    for seg in PathParser::from(d) {
        let Ok(seg) = seg else { continue };
        match seg {
            PathSegment::MoveTo { abs, x, y } => {
                cx = if abs { x as f32 } else { cx + x as f32 };
                cy = if abs { y as f32 } else { cy + y as f32 };
                sx = cx;
                sy = cy;
                pb.move_to(cx, cy);
            }
            PathSegment::LineTo { abs, x, y } => {
                cx = if abs { x as f32 } else { cx + x as f32 };
                cy = if abs { y as f32 } else { cy + y as f32 };
                pb.line_to(cx, cy);
            }
            PathSegment::HorizontalLineTo { abs, x } => {
                cx = if abs { x as f32 } else { cx + x as f32 };
                pb.line_to(cx, cy);
            }
            PathSegment::VerticalLineTo { abs, y } => {
                cy = if abs { y as f32 } else { cy + y as f32 };
                pb.line_to(cx, cy);
            }
            PathSegment::CurveTo {
                abs,
                x1,
                y1,
                x2,
                y2,
                x,
                y,
            } => {
                let (x1, y1) = if abs {
                    (x1 as f32, y1 as f32)
                } else {
                    (cx + x1 as f32, cy + y1 as f32)
                };
                let (x2, y2) = if abs {
                    (x2 as f32, y2 as f32)
                } else {
                    (cx + x2 as f32, cy + y2 as f32)
                };
                cx = if abs { x as f32 } else { cx + x as f32 };
                cy = if abs { y as f32 } else { cy + y as f32 };
                pb.cubic_to(x1, y1, x2, y2, cx, cy);
            }
            PathSegment::Quadratic { abs, x1, y1, x, y } => {
                let (x1, y1) = if abs {
                    (x1 as f32, y1 as f32)
                } else {
                    (cx + x1 as f32, cy + y1 as f32)
                };
                cx = if abs { x as f32 } else { cx + x as f32 };
                cy = if abs { y as f32 } else { cy + y as f32 };
                pb.quad_to(x1, y1, cx, cy);
            }
            PathSegment::ClosePath { .. } => {
                pb.close();
                cx = sx;
                cy = sy;
            }
            _ => {}
        }
    }
    pb.finish()
}
