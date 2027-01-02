use std::f64::consts::{FRAC_PI_2, TAU};

use ironside_core::scene::PathOp;
use svgtypes::{PathParser, PathSegment};
use tiny_skia::{Path, PathBuilder};

pub(crate) fn parse_svg_path(d: &str) -> Option<Path> {
    let trimmed = d.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut pb = PathBuilder::new();
    let mut cur = (0.0f64, 0.0f64);
    let mut subpath_start = (0.0f64, 0.0f64);
    let mut last_cubic_ctrl: Option<(f64, f64)> = None;
    let mut last_quad_ctrl: Option<(f64, f64)> = None;
    let mut has_cmd = false;

    for segment in PathParser::from(trimmed) {
        let seg = segment.ok()?;
        has_cmd = true;
        match seg {
            PathSegment::MoveTo { abs, x, y } => {
                let (nx, ny) = resolve_point(abs, cur, x, y);
                if !nx.is_finite() || !ny.is_finite() {
                    return None;
                }
                pb.move_to(nx as f32, ny as f32);
                cur = (nx, ny);
                subpath_start = (nx, ny);
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            PathSegment::LineTo { abs, x, y } => {
                let (nx, ny) = resolve_point(abs, cur, x, y);
                if !nx.is_finite() || !ny.is_finite() {
                    return None;
                }
                pb.line_to(nx as f32, ny as f32);
                cur = (nx, ny);
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            PathSegment::HorizontalLineTo { abs, x } => {
                let nx = if abs { x } else { cur.0 + x };
                if !nx.is_finite() {
                    return None;
                }
                pb.line_to(nx as f32, cur.1 as f32);
                cur.0 = nx;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            PathSegment::VerticalLineTo { abs, y } => {
                let ny = if abs { y } else { cur.1 + y };
                if !ny.is_finite() {
                    return None;
                }
                pb.line_to(cur.0 as f32, ny as f32);
                cur.1 = ny;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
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
                let (c1x, c1y) = resolve_point(abs, cur, x1, y1);
                let (c2x, c2y) = resolve_point(abs, cur, x2, y2);
                let (nx, ny) = resolve_point(abs, cur, x, y);
                if ![c1x, c1y, c2x, c2y, nx, ny].iter().all(|v| v.is_finite()) {
                    return None;
                }
                pb.cubic_to(
                    c1x as f32, c1y as f32, c2x as f32, c2y as f32, nx as f32, ny as f32,
                );
                cur = (nx, ny);
                last_cubic_ctrl = Some((c2x, c2y));
                last_quad_ctrl = None;
            }
            PathSegment::SmoothCurveTo { abs, x2, y2, x, y } => {
                let (c1x, c1y) = match last_cubic_ctrl {
                    Some((px, py)) => (2.0 * cur.0 - px, 2.0 * cur.1 - py),
                    None => cur,
                };
                let (c2x, c2y) = resolve_point(abs, cur, x2, y2);
                let (nx, ny) = resolve_point(abs, cur, x, y);
                if ![c1x, c1y, c2x, c2y, nx, ny].iter().all(|v| v.is_finite()) {
                    return None;
                }
                pb.cubic_to(
                    c1x as f32, c1y as f32, c2x as f32, c2y as f32, nx as f32, ny as f32,
                );
                cur = (nx, ny);
                last_cubic_ctrl = Some((c2x, c2y));
                last_quad_ctrl = None;
            }
            PathSegment::Quadratic { abs, x1, y1, x, y } => {
                let (cx, cy) = resolve_point(abs, cur, x1, y1);
                let (nx, ny) = resolve_point(abs, cur, x, y);
                if ![cx, cy, nx, ny].iter().all(|v| v.is_finite()) {
                    return None;
                }
                pb.quad_to(cx as f32, cy as f32, nx as f32, ny as f32);
                cur = (nx, ny);
                last_quad_ctrl = Some((cx, cy));
                last_cubic_ctrl = None;
            }
            PathSegment::SmoothQuadratic { abs, x, y } => {
                let (cx, cy) = match last_quad_ctrl {
                    Some((px, py)) => (2.0 * cur.0 - px, 2.0 * cur.1 - py),
                    None => cur,
                };
                let (nx, ny) = resolve_point(abs, cur, x, y);
                if ![cx, cy, nx, ny].iter().all(|v| v.is_finite()) {
                    return None;
                }
                pb.quad_to(cx as f32, cy as f32, nx as f32, ny as f32);
                cur = (nx, ny);
                last_quad_ctrl = Some((cx, cy));
                last_cubic_ctrl = None;
            }
            PathSegment::EllipticalArc {
                abs,
                rx,
                ry,
                x_axis_rotation,
                large_arc,
                sweep,
                x,
                y,
            } => {
                let (nx, ny) = resolve_point(abs, cur, x, y);
                if ![rx, ry, x_axis_rotation, nx, ny]
                    .iter()
                    .all(|v| v.is_finite())
                {
                    return None;
                }
                append_elliptical_arc(
                    &mut pb,
                    cur,
                    (nx, ny),
                    rx,
                    ry,
                    x_axis_rotation,
                    large_arc,
                    sweep,
                );
                cur = (nx, ny);
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            PathSegment::ClosePath { .. } => {
                pb.close();
                cur = subpath_start;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
        }
    }

    if !has_cmd {
        return None;
    }
    pb.finish()
}

pub(crate) fn path_ops_to_skia_path(ops: &[PathOp]) -> Option<Path> {
    if ops.is_empty() {
        return None;
    }
    let mut pb = PathBuilder::new();
    for op in ops {
        match *op {
            PathOp::MoveTo(p) => {
                if !p.x.is_finite() || !p.y.is_finite() {
                    return None;
                }
                pb.move_to(p.x, p.y);
            }
            PathOp::LineTo(p) => {
                if !p.x.is_finite() || !p.y.is_finite() {
                    return None;
                }
                pb.line_to(p.x, p.y);
            }
            PathOp::QuadraticCurveTo { control, end } => {
                if ![control.x, control.y, end.x, end.y]
                    .iter()
                    .all(|v| v.is_finite())
                {
                    return None;
                }
                pb.quad_to(control.x, control.y, end.x, end.y);
            }
            PathOp::CubicCurveTo {
                control1,
                control2,
                end,
            } => {
                if ![control1.x, control1.y, control2.x, control2.y, end.x, end.y]
                    .iter()
                    .all(|v| v.is_finite())
                {
                    return None;
                }
                pb.cubic_to(control1.x, control1.y, control2.x, control2.y, end.x, end.y);
            }
            PathOp::ClosePath => pb.close(),
        }
    }
    pb.finish()
}

fn resolve_point(abs: bool, cur: (f64, f64), x: f64, y: f64) -> (f64, f64) {
    if abs { (x, y) } else { (cur.0 + x, cur.1 + y) }
}

// Converts an endpoint-parameterized elliptical arc to cubic Beziers per W3C SVG 1.1 Appendix F.6.5/F.6.6.
#[allow(clippy::too_many_arguments)]
fn append_elliptical_arc(
    pb: &mut PathBuilder,
    start: (f64, f64),
    end: (f64, f64),
    raw_rx: f64,
    raw_ry: f64,
    x_axis_rotation_deg: f64,
    large_arc: bool,
    sweep: bool,
) {
    let (x1, y1) = start;
    let (x2, y2) = end;
    if (x1 - x2).abs() < 1e-9 && (y1 - y2).abs() < 1e-9 {
        return;
    }

    let mut rx = raw_rx.abs();
    let mut ry = raw_ry.abs();
    if rx < 1e-9 || ry < 1e-9 {
        pb.line_to(x2 as f32, y2 as f32);
        return;
    }

    let phi = x_axis_rotation_deg.to_radians();
    let cos_phi = phi.cos();
    let sin_phi = phi.sin();

    let dx2 = (x1 - x2) * 0.5;
    let dy2 = (y1 - y2) * 0.5;
    let x1p = cos_phi * dx2 + sin_phi * dy2;
    let y1p = -sin_phi * dx2 + cos_phi * dy2;

    let x1p2 = x1p * x1p;
    let y1p2 = y1p * y1p;
    let lambda = x1p2 / (rx * rx) + y1p2 / (ry * ry);
    if lambda > 1.0 {
        let scale = lambda.sqrt();
        rx *= scale;
        ry *= scale;
    }

    let rx2 = rx * rx;
    let ry2 = ry * ry;
    let num = (rx2 * ry2 - rx2 * y1p2 - ry2 * x1p2).max(0.0);
    let den = rx2 * y1p2 + ry2 * x1p2;
    if den <= 1e-18 {
        pb.line_to(x2 as f32, y2 as f32);
        return;
    }
    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let coef = sign * (num / den).sqrt();
    let cxp = coef * (rx * y1p / ry);
    let cyp = coef * -(ry * x1p / rx);

    let cx = cos_phi * cxp - sin_phi * cyp + (x1 + x2) * 0.5;
    let cy = sin_phi * cxp + cos_phi * cyp + (y1 + y2) * 0.5;

    let ux = (x1p - cxp) / rx;
    let uy = (y1p - cyp) / ry;
    let vx = (-x1p - cxp) / rx;
    let vy = (-y1p - cyp) / ry;

    let theta1 = vector_angle(1.0, 0.0, ux, uy);
    let mut dtheta = vector_angle(ux, uy, vx, vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += TAU;
    }

    let segments = (dtheta.abs() / FRAC_PI_2).ceil().max(1.0) as usize;
    let delta = dtheta / segments as f64;
    let alpha = (4.0 / 3.0) * (delta * 0.25).tan();

    let map_point = |px: f64, py: f64| -> (f32, f32) {
        let ex = cx + cos_phi * rx * px - sin_phi * ry * py;
        let ey = cy + sin_phi * rx * px + cos_phi * ry * py;
        (ex as f32, ey as f32)
    };

    for i in 0..segments {
        let t1 = theta1 + (i as f64) * delta;
        let t2 = t1 + delta;
        let (cos1, sin1) = (t1.cos(), t1.sin());
        let (cos2, sin2) = (t2.cos(), t2.sin());

        let (c1x, c1y) = map_point(cos1 - alpha * sin1, sin1 + alpha * cos1);
        let (c2x, c2y) = map_point(cos2 + alpha * sin2, sin2 - alpha * cos2);
        let (ex, ey) = map_point(cos2, sin2);
        pb.cubic_to(c1x, c1y, c2x, c2y, ex, ey);
    }
}

fn vector_angle(ux: f64, uy: f64, vx: f64, vy: f64) -> f64 {
    let cross = ux * vy - uy * vx;
    let dot = ux * vx + uy * vy;
    cross.atan2(dot)
}
