//! True vector PDF emission for [`DrawCall::VectorGraphic`] primitives scaled into target `rect`.

use std::fmt::Write as _;

use ironside_core::geometry::{Point, Rect};
use ironside_core::scene::PathOp;
use ironside_core::semantic::{
    StrokeLineCap, StrokeLineJoin, VectorColor, VectorGraphicData, VectorPrimitive,
};
use ironside_core::style::{Color, CornerRadii};

use super::font::write_text_draw;
use super::geometry::{
    pdf_y_rect, write_ellipse_pdf_path, write_fill_rgb, write_path_ops, write_rounded_rect_path,
    write_stroke_rgb,
};
use super::svg_path::parse_svg_path_d;

#[allow(clippy::too_many_arguments)]
pub(super) fn encode_vector_graphic<F>(
    out: &mut String,
    page_h: f32,
    bounds: Rect<f32>,
    graphic: &VectorGraphicData,
    current_color: Color,
    opacity: f32,
    flip_rtl: bool,
    used_cjk: &mut bool,
    register_gs: &mut F,
) where
    F: FnMut(f32, f32) -> Option<String>,
{
    if bounds.width <= 0.0 || bounds.height <= 0.0 {
        return;
    }
    let [vx, vy, vw, vh] = graphic.view_box;
    if vw <= 0.0 || vh <= 0.0 {
        return;
    }
    let scale = (bounds.width / vw).min(bounds.height / vh);
    let ox = bounds.x + (bounds.width - vw * scale) * 0.5;
    let oy = bounds.y + (bounds.height - vh * scale) * 0.5;
    let clip_rect = Rect::new(ox, oy, vw * scale, vh * scale);

    let map_x = |sx: f32| -> f32 {
        let local = (sx - vx) * scale;
        if flip_rtl {
            ox + vw * scale - local
        } else {
            ox + local
        }
    };
    let map_y_ui = |sy: f32| -> f32 { oy + (sy - vy) * scale };
    let map_pt_ui = |sx: f32, sy: f32| -> Point<f32> { Point::new(map_x(sx), map_y_ui(sy)) };

    let _ = writeln!(
        out,
        "q {:.2} {:.2} {:.2} {:.2} re W n",
        clip_rect.x,
        pdf_y_rect(page_h, clip_rect),
        clip_rect.width,
        clip_rect.height
    );

    for prim in &graphic.primitives {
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
                let (xa, xb) = (map_x(*x), map_x(*x + *width));
                let mapped = Rect::new(
                    xa.min(xb),
                    map_y_ui(*y),
                    (xb - xa).abs(),
                    (*height * scale).max(0.0),
                );
                let r = rx.or(*ry).unwrap_or(0.0) * scale;
                paint_vector_shape(
                    out,
                    *fill,
                    *stroke,
                    stroke_width.unwrap_or(1.0) * scale,
                    *stroke_linecap,
                    *stroke_linejoin,
                    current_color,
                    opacity,
                    register_gs,
                    |buf| write_rounded_rect_path(buf, page_h, mapped, CornerRadii::uniform(r)),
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
                let (pdf_cx, pdf_cy, rad) =
                    (map_x(*cx), page_h - map_y_ui(*cy), (*r * scale).max(0.0));
                paint_vector_shape(
                    out,
                    *fill,
                    *stroke,
                    stroke_width.unwrap_or(1.0) * scale,
                    *stroke_linecap,
                    *stroke_linejoin,
                    current_color,
                    opacity,
                    register_gs,
                    |buf| write_ellipse_pdf_path(buf, pdf_cx, pdf_cy, rad, rad),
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
                let (pdf_cx, pdf_cy) = (map_x(*cx), page_h - map_y_ui(*cy));
                let (srx, sry) = ((*rx * scale).max(0.0), (*ry * scale).max(0.0));
                paint_vector_shape(
                    out,
                    *fill,
                    *stroke,
                    stroke_width.unwrap_or(1.0) * scale,
                    *stroke_linecap,
                    *stroke_linejoin,
                    current_color,
                    opacity,
                    register_gs,
                    |buf| write_ellipse_pdf_path(buf, pdf_cx, pdf_cy, srx, sry),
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
                let ops = [
                    PathOp::MoveTo(map_pt_ui(*x1, *y1)),
                    PathOp::LineTo(map_pt_ui(*x2, *y2)),
                ];
                paint_vector_shape(
                    out,
                    None,
                    *stroke,
                    stroke_width.unwrap_or(1.0) * scale,
                    *stroke_linecap,
                    *stroke_linejoin,
                    current_color,
                    opacity,
                    register_gs,
                    |buf| write_path_ops(buf, page_h, &ops),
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
                let Some(&[x0, y0]) = points.first() else {
                    continue;
                };
                let mut ops = Vec::with_capacity(points.len() + 1);
                ops.push(PathOp::MoveTo(map_pt_ui(x0, y0)));
                for &[px, py] in &points[1..] {
                    ops.push(PathOp::LineTo(map_pt_ui(px, py)));
                }
                if matches!(prim, VectorPrimitive::Polygon { .. }) {
                    ops.push(PathOp::ClosePath);
                }
                paint_vector_shape(
                    out,
                    *fill,
                    *stroke,
                    stroke_width.unwrap_or(1.0) * scale,
                    *stroke_linecap,
                    *stroke_linejoin,
                    current_color,
                    opacity,
                    register_gs,
                    |buf| write_path_ops(buf, page_h, &ops),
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
                let ops = parse_svg_path_d(d, &map_pt_ui);
                if !ops.is_empty() {
                    paint_vector_shape(
                        out,
                        *fill,
                        *stroke,
                        stroke_width.unwrap_or(1.0) * scale,
                        *stroke_linecap,
                        *stroke_linejoin,
                        current_color,
                        opacity,
                        register_gs,
                        |buf| write_path_ops(buf, page_h, &ops),
                    );
                }
            }
            VectorPrimitive::Text {
                x,
                y,
                content,
                fill,
                font_size,
            } if !content.is_empty() => {
                let color = fill
                    .map(|vc| vc.resolve(current_color))
                    .unwrap_or(current_color);
                let alpha = (f32::from(color.a) / 255.0) * opacity;
                if alpha <= 0.0 {
                    continue;
                }
                let size = (font_size.unwrap_or(12.0) * scale).max(1.0);
                let gs = register_gs(alpha, 1.0);
                if let Some(gs_name) = &gs {
                    let _ = writeln!(out, "q {gs_name} gs");
                }
                write_fill_rgb(out, color);
                write_text_draw(
                    out,
                    content,
                    map_x(*x),
                    page_h - map_y_ui(*y),
                    size,
                    false,
                    used_cjk,
                );
                if gs.is_some() {
                    let _ = writeln!(out, "Q");
                }
            }
            VectorPrimitive::Text { .. } => {}
        }
    }

    let _ = writeln!(out, "Q");
}

#[allow(clippy::too_many_arguments)]
fn paint_vector_shape<F, G>(
    out: &mut String,
    fill: Option<VectorColor>,
    stroke: Option<VectorColor>,
    stroke_width: f32,
    linecap: Option<StrokeLineCap>,
    linejoin: Option<StrokeLineJoin>,
    current_color: Color,
    opacity: f32,
    register_gs: &mut F,
    emit_path: G,
) where
    F: FnMut(f32, f32) -> Option<String>,
    G: FnOnce(&mut String),
{
    let fill_col = fill.map(|v| v.resolve(current_color)).filter(|c| c.a > 0);
    let stroke_col = if stroke_width > 0.0 {
        stroke.map(|v| v.resolve(current_color)).filter(|c| c.a > 0)
    } else {
        None
    };
    if fill_col.is_none() && stroke_col.is_none() {
        return;
    }

    let fill_a = fill_col.map_or(1.0, |c| (f32::from(c.a) / 255.0) * opacity);
    let stroke_a = stroke_col.map_or(1.0, |c| (f32::from(c.a) / 255.0) * opacity);
    let gs = register_gs(fill_a, stroke_a);

    let _ = writeln!(out, "q");
    if let Some(gs_name) = gs {
        let _ = writeln!(out, "{gs_name} gs");
    }
    if let Some(fc) = fill_col {
        write_fill_rgb(out, fc);
    }
    if let Some(sc) = stroke_col {
        write_stroke_rgb(out, sc);
        let _ = writeln!(out, "{:.2} w", stroke_width.max(0.25));
        let cap = match linecap.unwrap_or(StrokeLineCap::Butt) {
            StrokeLineCap::Butt => 0,
            StrokeLineCap::Round => 1,
            StrokeLineCap::Square => 2,
        };
        let join = match linejoin.unwrap_or(StrokeLineJoin::Miter) {
            StrokeLineJoin::Miter => 0,
            StrokeLineJoin::Round => 1,
            StrokeLineJoin::Bevel => 2,
        };
        let _ = writeln!(out, "{cap} J {join} j");
    }
    emit_path(out);
    match (fill_col.is_some(), stroke_col.is_some()) {
        (true, true) => {
            let _ = writeln!(out, "B");
        }
        (true, false) => {
            let _ = writeln!(out, "f");
        }
        (false, true) => {
            let _ = writeln!(out, "S");
        }
        (false, false) => {}
    }
    let _ = writeln!(out, "Q");
}
