//! Pure-Rust GPU vector tessellation pipeline (zero extra crate dependencies).
//!
//! Converts `DrawCall::Path` and `VectorGraphic` primitives directly into solid-colored GPU
//! triangles (`VectorVertex`) for direct hardware MSAA rasterization, falling back seamlessly
//! to `tiny-skia` when a path requires complex hole winding or self-intersection handling.

mod curves;
mod earcut;
mod flatten;
mod holes;
mod stroke;
#[cfg(test)]
mod tests;

use ironside_core::geometry::{Point, Transform};
use ironside_core::scene::PathOp;
use ironside_core::semantic::{StrokeLineCap, StrokeLineJoin, VectorColor, VectorPrimitive};
use ironside_core::style::Color;

use crate::renderer::color::color_to_f32_with_opacity;
use crate::renderer::pipeline::VectorVertex;
use crate::vector::rasterize::ViewBoxMapping;

use self::flatten::{Subpath, flatten_ellipse, flatten_path_ops, flatten_rect, flatten_svg_path_d};
pub(crate) use self::holes::tessellate_fill_subpaths;
use self::stroke::stroke_polyline;

/// Flattening flatness tolerance in physical pixels (~0.25 px for crisp curves at any DPI).
const PHYSICAL_TOLERANCE_PX: f32 = 0.25;

/// Attempts to tessellate a `DrawCall::Path` directly into GPU [`VectorVertex`] triangles.
///
/// Returns `true` if the path was fully tessellated (including no-op transparent/empty paths),
/// or `false` when callers should fall back to CPU `tiny-skia` rasterization.
#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub(crate) fn tessellate_draw_call_path(
    ops: &[PathOp],
    fill_color: Option<Color>,
    stroke_color: Color,
    stroke_width: f32,
    transform: Option<Transform>,
    opacity: f32,
    is_srgb: bool,
    scale: f32,
    viewport: [f32; 2],
    out_vertices: &mut Vec<VectorVertex>,
) -> bool {
    tessellate_draw_call_path_ranges(
        ops,
        fill_color,
        stroke_color,
        stroke_width,
        transform,
        opacity,
        is_srgb,
        scale,
        viewport,
        out_vertices,
    )
    .is_some()
}

/// Tessellates a `DrawCall::Path` directly into GPU [`VectorVertex`] triangles, returning
/// `Some((fill_vertex_count, stroke_vertex_count))` so fill and stroke ranges can bind distinct
/// gradient slots (e.g. GPU linear/radial gradient fill + solid stroke).
#[allow(clippy::too_many_arguments)]
pub(crate) fn tessellate_draw_call_path_ranges(
    ops: &[PathOp],
    fill_color: Option<Color>,
    stroke_color: Color,
    stroke_width: f32,
    transform: Option<Transform>,
    opacity: f32,
    is_srgb: bool,
    scale: f32,
    viewport: [f32; 2],
    out_vertices: &mut Vec<VectorVertex>,
) -> Option<(u32, u32)> {
    let fill = fill_color.filter(|c| c.a > 0);
    let has_stroke = stroke_color.a > 0 && stroke_width.is_finite() && stroke_width > 0.0;
    if ops.is_empty() || (fill.is_none() && !has_stroke) || opacity <= 0.0 {
        return Some((0, 0));
    }
    if !scale.is_finite() || scale <= 0.0 || viewport[0] <= 0.0 || viewport[1] <= 0.0 {
        return None;
    }

    let eff_scale = effective_transform_scale(transform) * scale;
    let local_tol = (PHYSICAL_TOLERANCE_PX / eff_scale.max(0.25)).clamp(0.02, 2.0);
    let mut subpaths = flatten_path_ops(ops, local_tol)?;

    // Transform flattened vertices into physical framebuffer pixels before triangulation/stroking
    // so stroke widths and curve flatness are uniform in screen space.
    for sp in &mut subpaths {
        for p in &mut sp.points {
            *p = map_local_to_physical(*p, transform, scale);
        }
    }

    let start_len = out_vertices.len();
    let mut scratch = Vec::new();
    let mut fill_count = 0u32;

    if let Some(fc) = fill {
        if !tessellate_fill_subpaths(&subpaths, &mut scratch) {
            out_vertices.truncate(start_len);
            return None;
        }
        let rgba = color_to_f32_with_opacity(fc, opacity, is_srgb);
        push_physical_triangles(&scratch, rgba, viewport, out_vertices);
        fill_count = (out_vertices.len() - start_len) as u32;
    }

    let stroke_start = out_vertices.len();
    if has_stroke {
        scratch.clear();
        let phys_width = stroke_width * eff_scale;
        for sp in &subpaths {
            stroke_polyline(
                &sp.points,
                sp.closed,
                phys_width,
                StrokeLineCap::Butt,
                StrokeLineJoin::Miter,
                &mut scratch,
            );
        }
        let rgba = color_to_f32_with_opacity(stroke_color, opacity, is_srgb);
        push_physical_triangles(&scratch, rgba, viewport, out_vertices);
    }
    let stroke_count = (out_vertices.len() - stroke_start) as u32;

    Some((fill_count, stroke_count))
}

/// Attempts to tessellate a contiguous slice of `VectorPrimitive` items (from `VectorGraphic`)
/// directly into GPU [`VectorVertex`] triangles.
///
/// Returns `true` if every primitive in the segment was tessellated directly on GPU, or `false`
/// (leaving `out_vertices` unchanged) when any primitive requires `tiny-skia` fallback.
#[allow(clippy::too_many_arguments)]
pub(crate) fn tessellate_vector_primitives(
    primitives: &[VectorPrimitive],
    mapping: &ViewBoxMapping,
    flip_x: bool,
    flip_y: bool,
    current_color: Color,
    opacity: f32,
    is_srgb: bool,
    scale: f32,
    viewport: [f32; 2],
    out_vertices: &mut Vec<VectorVertex>,
) -> bool {
    if primitives.is_empty() || opacity <= 0.0 {
        return true;
    }
    let phys_scale = mapping.fit_scale * scale;
    if !phys_scale.is_finite() || phys_scale <= 0.0 || viewport[0] <= 0.0 || viewport[1] <= 0.0 {
        return false;
    }

    let vb_tol = (PHYSICAL_TOLERANCE_PX / phys_scale.max(0.25)).clamp(0.02, 2.0);
    let start_len = out_vertices.len();
    let ctx = PrimEmitCtx {
        mapping,
        flip_x,
        flip_y,
        current_color,
        opacity,
        is_srgb,
        scale,
        viewport,
    };
    let mut scratch = Vec::new();

    for prim in primitives {
        let (subpaths, style) = match prim {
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
            } => (
                flatten_rect(*x, *y, *width, *height, *rx, *ry, vb_tol).map(|sp| vec![sp]),
                PrimStyle {
                    fill: *fill,
                    stroke: *stroke,
                    stroke_width: *stroke_width,
                    cap: *stroke_linecap,
                    join: *stroke_linejoin,
                },
            ),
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
            } => (
                flatten_ellipse(*cx, *cy, *r, *r, vb_tol).map(|sp| vec![sp]),
                PrimStyle {
                    fill: *fill,
                    stroke: *stroke,
                    stroke_width: *stroke_width,
                    cap: *stroke_linecap,
                    join: *stroke_linejoin,
                },
            ),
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
            } => (
                flatten_ellipse(*cx, *cy, *rx, *ry, vb_tol).map(|sp| vec![sp]),
                PrimStyle {
                    fill: *fill,
                    stroke: *stroke,
                    stroke_width: *stroke_width,
                    cap: *stroke_linecap,
                    join: *stroke_linejoin,
                },
            ),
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
            } => (
                [*x1, *y1, *x2, *y2].iter().all(|v| v.is_finite()).then(|| {
                    vec![Subpath {
                        points: vec![[*x1, *y1], [*x2, *y2]],
                        closed: false,
                    }]
                }),
                PrimStyle {
                    fill: None,
                    stroke: *stroke,
                    stroke_width: *stroke_width,
                    cap: *stroke_linecap,
                    join: *stroke_linejoin,
                },
            ),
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
                let valid =
                    points.len() >= 2 && points.iter().all(|[x, y]| x.is_finite() && y.is_finite());
                (
                    valid.then(|| {
                        vec![Subpath {
                            points: points.clone(),
                            closed,
                        }]
                    }),
                    PrimStyle {
                        fill: *fill,
                        stroke: *stroke,
                        stroke_width: *stroke_width,
                        cap: *stroke_linecap,
                        join: *stroke_linejoin,
                    },
                )
            }
            VectorPrimitive::Path {
                d,
                fill,
                stroke,
                stroke_width,
                stroke_linecap,
                stroke_linejoin,
                ..
            } => (
                flatten_svg_path_d(d, vb_tol),
                PrimStyle {
                    fill: *fill,
                    stroke: *stroke,
                    stroke_width: *stroke_width,
                    cap: *stroke_linecap,
                    join: *stroke_linejoin,
                },
            ),
            VectorPrimitive::Text { .. } => continue,
        };

        if let Some(sps) = subpaths
            && !emit_prim_subpaths(sps, style, &ctx, &mut scratch, out_vertices)
        {
            out_vertices.truncate(start_len);
            return false;
        }
    }

    true
}

struct PrimEmitCtx<'a> {
    mapping: &'a ViewBoxMapping,
    flip_x: bool,
    flip_y: bool,
    current_color: Color,
    opacity: f32,
    is_srgb: bool,
    scale: f32,
    viewport: [f32; 2],
}

#[derive(Clone, Copy)]
struct PrimStyle {
    fill: Option<VectorColor>,
    stroke: Option<VectorColor>,
    stroke_width: Option<f32>,
    cap: Option<StrokeLineCap>,
    join: Option<StrokeLineJoin>,
}

fn emit_prim_subpaths(
    mut subpaths: Vec<Subpath>,
    style: PrimStyle,
    ctx: &PrimEmitCtx<'_>,
    scratch: &mut Vec<[f32; 2]>,
    out_vertices: &mut Vec<VectorVertex>,
) -> bool {
    for sp in &mut subpaths {
        for p in &mut sp.points {
            *p = map_viewbox_to_physical(*p, ctx.mapping, ctx.flip_x, ctx.flip_y, ctx.scale);
        }
    }

    if let Some(fc) = style
        .fill
        .map(|vc| vc.resolve(ctx.current_color))
        .filter(|c| c.a > 0)
    {
        scratch.clear();
        if !tessellate_fill_subpaths(&subpaths, scratch) {
            return false;
        }
        let rgba = color_to_f32_with_opacity(fc, ctx.opacity, ctx.is_srgb);
        push_physical_triangles(scratch, rgba, ctx.viewport, out_vertices);
    }

    if let Some(sc) = style
        .stroke
        .map(|vc| vc.resolve(ctx.current_color))
        .filter(|c| c.a > 0)
    {
        let width = style
            .stroke_width
            .filter(|w| w.is_finite() && *w > 0.0)
            .unwrap_or(1.0)
            * ctx.mapping.fit_scale
            * ctx.scale;
        scratch.clear();
        for sp in &subpaths {
            stroke_polyline(
                &sp.points,
                sp.closed,
                width,
                style.cap.unwrap_or_default(),
                style.join.unwrap_or_default(),
                scratch,
            );
        }
        let rgba = color_to_f32_with_opacity(sc, ctx.opacity, ctx.is_srgb);
        push_physical_triangles(scratch, rgba, ctx.viewport, out_vertices);
    }

    true
}

fn effective_transform_scale(transform: Option<Transform>) -> f32 {
    let Some(t) = transform else {
        return 1.0;
    };
    let sx = (t.a * t.a + t.b * t.b).sqrt();
    let sy = (t.c * t.c + t.d * t.d).sqrt();
    sx.max(sy).max(1e-3)
}

fn map_local_to_physical(p: [f32; 2], transform: Option<Transform>, scale: f32) -> [f32; 2] {
    let mapped = match transform {
        Some(t) => {
            let pt = t.transform_point(Point::new(p[0], p[1]));
            [pt.x, pt.y]
        }
        None => p,
    };
    [mapped[0] * scale, mapped[1] * scale]
}

fn map_viewbox_to_physical(
    p: [f32; 2],
    mapping: &ViewBoxMapping,
    flip_x: bool,
    flip_y: bool,
    scale: f32,
) -> [f32; 2] {
    let rect = mapping.fitted_logical_rect;
    let [min_x, min_y, _, _] = mapping.view_box;
    let mut lx = (p[0] - min_x) * mapping.fit_scale;
    let mut ly = (p[1] - min_y) * mapping.fit_scale;
    if flip_x {
        lx = rect.width - lx;
    }
    if flip_y {
        ly = rect.height - ly;
    }
    [(rect.x + lx) * scale, (rect.y + ly) * scale]
}

fn push_physical_triangles(
    tris: &[[f32; 2]],
    color: [f32; 4],
    viewport: [f32; 2],
    out: &mut Vec<VectorVertex>,
) {
    let inv_w = 2.0 / viewport[0];
    let inv_h = 2.0 / viewport[1];
    out.reserve(tris.len());
    for &[px, py] in tris {
        out.push(VectorVertex {
            ndc_pos: [px * inv_w - 1.0, 1.0 - py * inv_h],
            color,
            local_pos: [px, py],
        });
    }
}
