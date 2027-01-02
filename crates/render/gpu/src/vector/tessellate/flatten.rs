//! SVG path and primitive conversion into flattened polylines.

use ironside_core::scene::PathOp;
use svgtypes::{PathParser, PathSegment};

use super::curves::{flatten_arc, flatten_cubic, flatten_quad};

/// Flattened polyline subpath in local coordinate space.
#[derive(Debug, Clone)]
pub(crate) struct Subpath {
    pub(crate) points: Vec<[f32; 2]>,
    pub(crate) closed: bool,
}

/// Flattens `ironside_core::scene::PathOp` commands into polyline subpaths.
pub(crate) fn flatten_path_ops(ops: &[PathOp], tolerance: f32) -> Option<Vec<Subpath>> {
    if ops.is_empty() || !tolerance.is_finite() || tolerance <= 0.0 {
        return None;
    }
    let mut subpaths: Vec<Subpath> = Vec::new();
    let mut cur_pts: Vec<[f32; 2]> = Vec::new();
    let mut cur = [0.0f32, 0.0f32];
    let mut start = [0.0f32, 0.0f32];

    for op in ops {
        match *op {
            PathOp::MoveTo(p) => {
                if !p.x.is_finite() || !p.y.is_finite() {
                    return None;
                }
                flush_subpath(&mut subpaths, &mut cur_pts, false);
                cur = [p.x, p.y];
                start = cur;
                cur_pts.push(cur);
            }
            PathOp::LineTo(p) => {
                if !p.x.is_finite() || !p.y.is_finite() {
                    return None;
                }
                if cur_pts.is_empty() {
                    cur_pts.push(cur);
                }
                cur = [p.x, p.y];
                cur_pts.push(cur);
            }
            PathOp::QuadraticCurveTo { control, end } => {
                if ![control.x, control.y, end.x, end.y]
                    .iter()
                    .all(|v| v.is_finite())
                {
                    return None;
                }
                if cur_pts.is_empty() {
                    cur_pts.push(cur);
                }
                let c = [control.x, control.y];
                let e = [end.x, end.y];
                flatten_quad(cur, c, e, tolerance, 0, &mut cur_pts);
                cur = e;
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
                if cur_pts.is_empty() {
                    cur_pts.push(cur);
                }
                let c1 = [control1.x, control1.y];
                let c2 = [control2.x, control2.y];
                let e = [end.x, end.y];
                flatten_cubic(cur, c1, c2, e, tolerance, 0, &mut cur_pts);
                cur = e;
            }
            PathOp::ClosePath => {
                flush_subpath(&mut subpaths, &mut cur_pts, true);
                cur = start;
            }
        }
    }
    flush_subpath(&mut subpaths, &mut cur_pts, false);
    (!subpaths.is_empty()).then_some(subpaths)
}

/// Flattens an SVG `d` path string into polyline subpaths.
pub(crate) fn flatten_svg_path_d(d: &str, tolerance: f32) -> Option<Vec<Subpath>> {
    let trimmed = d.trim();
    if trimmed.is_empty() || !tolerance.is_finite() || tolerance <= 0.0 {
        return None;
    }

    let mut subpaths: Vec<Subpath> = Vec::new();
    let mut cur_pts: Vec<[f32; 2]> = Vec::new();
    let mut cur = (0.0f64, 0.0f64);
    let mut start = (0.0f64, 0.0f64);
    let mut last_cubic_ctrl: Option<(f64, f64)> = None;
    let mut last_quad_ctrl: Option<(f64, f64)> = None;

    for segment in PathParser::from(trimmed) {
        let seg = segment.ok()?;
        match seg {
            PathSegment::MoveTo { abs, x, y } => {
                let (nx, ny) = resolve_pt(abs, cur, x, y);
                if !nx.is_finite() || !ny.is_finite() {
                    return None;
                }
                flush_subpath(&mut subpaths, &mut cur_pts, false);
                cur = (nx, ny);
                start = cur;
                cur_pts.push([nx as f32, ny as f32]);
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            PathSegment::LineTo { abs, x, y } => {
                let (nx, ny) = resolve_pt(abs, cur, x, y);
                if !nx.is_finite() || !ny.is_finite() {
                    return None;
                }
                ensure_started(&mut cur_pts, cur);
                cur = (nx, ny);
                cur_pts.push([nx as f32, ny as f32]);
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            PathSegment::HorizontalLineTo { abs, x } => {
                let nx = if abs { x } else { cur.0 + x };
                if !nx.is_finite() {
                    return None;
                }
                ensure_started(&mut cur_pts, cur);
                cur.0 = nx;
                cur_pts.push([cur.0 as f32, cur.1 as f32]);
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            PathSegment::VerticalLineTo { abs, y } => {
                let ny = if abs { y } else { cur.1 + y };
                if !ny.is_finite() {
                    return None;
                }
                ensure_started(&mut cur_pts, cur);
                cur.1 = ny;
                cur_pts.push([cur.0 as f32, cur.1 as f32]);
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
                let (c1x, c1y) = resolve_pt(abs, cur, x1, y1);
                let (c2x, c2y) = resolve_pt(abs, cur, x2, y2);
                let (nx, ny) = resolve_pt(abs, cur, x, y);
                if ![c1x, c1y, c2x, c2y, nx, ny].iter().all(|v| v.is_finite()) {
                    return None;
                }
                ensure_started(&mut cur_pts, cur);
                flatten_cubic(
                    [cur.0 as f32, cur.1 as f32],
                    [c1x as f32, c1y as f32],
                    [c2x as f32, c2y as f32],
                    [nx as f32, ny as f32],
                    tolerance,
                    0,
                    &mut cur_pts,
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
                let (c2x, c2y) = resolve_pt(abs, cur, x2, y2);
                let (nx, ny) = resolve_pt(abs, cur, x, y);
                if ![c1x, c1y, c2x, c2y, nx, ny].iter().all(|v| v.is_finite()) {
                    return None;
                }
                ensure_started(&mut cur_pts, cur);
                flatten_cubic(
                    [cur.0 as f32, cur.1 as f32],
                    [c1x as f32, c1y as f32],
                    [c2x as f32, c2y as f32],
                    [nx as f32, ny as f32],
                    tolerance,
                    0,
                    &mut cur_pts,
                );
                cur = (nx, ny);
                last_cubic_ctrl = Some((c2x, c2y));
                last_quad_ctrl = None;
            }
            PathSegment::Quadratic { abs, x1, y1, x, y } => {
                let (cx, cy) = resolve_pt(abs, cur, x1, y1);
                let (nx, ny) = resolve_pt(abs, cur, x, y);
                if ![cx, cy, nx, ny].iter().all(|v| v.is_finite()) {
                    return None;
                }
                ensure_started(&mut cur_pts, cur);
                flatten_quad(
                    [cur.0 as f32, cur.1 as f32],
                    [cx as f32, cy as f32],
                    [nx as f32, ny as f32],
                    tolerance,
                    0,
                    &mut cur_pts,
                );
                cur = (nx, ny);
                last_quad_ctrl = Some((cx, cy));
                last_cubic_ctrl = None;
            }
            PathSegment::SmoothQuadratic { abs, x, y } => {
                let (cx, cy) = match last_quad_ctrl {
                    Some((px, py)) => (2.0 * cur.0 - px, 2.0 * cur.1 - py),
                    None => cur,
                };
                let (nx, ny) = resolve_pt(abs, cur, x, y);
                if ![cx, cy, nx, ny].iter().all(|v| v.is_finite()) {
                    return None;
                }
                ensure_started(&mut cur_pts, cur);
                flatten_quad(
                    [cur.0 as f32, cur.1 as f32],
                    [cx as f32, cy as f32],
                    [nx as f32, ny as f32],
                    tolerance,
                    0,
                    &mut cur_pts,
                );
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
                let (nx, ny) = resolve_pt(abs, cur, x, y);
                if ![rx, ry, x_axis_rotation, nx, ny]
                    .iter()
                    .all(|v| v.is_finite())
                {
                    return None;
                }
                ensure_started(&mut cur_pts, cur);
                flatten_arc(
                    cur,
                    (nx, ny),
                    rx,
                    ry,
                    x_axis_rotation,
                    large_arc,
                    sweep,
                    tolerance,
                    &mut cur_pts,
                );
                cur = (nx, ny);
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
            PathSegment::ClosePath { .. } => {
                flush_subpath(&mut subpaths, &mut cur_pts, true);
                cur = start;
                last_cubic_ctrl = None;
                last_quad_ctrl = None;
            }
        }
    }
    flush_subpath(&mut subpaths, &mut cur_pts, false);
    (!subpaths.is_empty()).then_some(subpaths)
}

/// Builds a closed flattened subpath for a rectangle (optionally rounded).
pub(crate) fn flatten_rect(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    rx: Option<f32>,
    ry: Option<f32>,
    tolerance: f32,
) -> Option<Subpath> {
    if ![x, y, w, h].iter().all(|v| v.is_finite()) || w <= 0.0 || h <= 0.0 {
        return None;
    }
    let (rx, ry) = match (rx, ry) {
        (Some(a), Some(b)) => (a, b),
        (Some(a), None) => (a, a),
        (None, Some(b)) => (b, b),
        (None, None) => (0.0, 0.0),
    };
    let rx = if rx.is_finite() {
        rx.clamp(0.0, w * 0.5)
    } else {
        0.0
    };
    let ry = if ry.is_finite() {
        ry.clamp(0.0, h * 0.5)
    } else {
        0.0
    };
    if rx <= 1e-4 || ry <= 1e-4 {
        return Some(Subpath {
            points: vec![[x, y], [x + w, y], [x + w, y + h], [x, y + h]],
            closed: true,
        });
    }
    const K: f32 = 0.552_284_8;
    let (kx, ky, x1, y1) = (rx * K, ry * K, x + w, y + h);
    let mut pts = Vec::with_capacity(32);
    pts.push([x + rx, y]);
    pts.push([x1 - rx, y]);
    flatten_cubic(
        [x1 - rx, y],
        [x1 - rx + kx, y],
        [x1, y + ry - ky],
        [x1, y + ry],
        tolerance,
        0,
        &mut pts,
    );
    pts.push([x1, y1 - ry]);
    flatten_cubic(
        [x1, y1 - ry],
        [x1, y1 - ry + ky],
        [x1 - rx + kx, y1],
        [x1 - rx, y1],
        tolerance,
        0,
        &mut pts,
    );
    pts.push([x + rx, y1]);
    flatten_cubic(
        [x + rx, y1],
        [x + rx - kx, y1],
        [x, y1 - ry + ky],
        [x, y1 - ry],
        tolerance,
        0,
        &mut pts,
    );
    pts.push([x, y + ry]);
    flatten_cubic(
        [x, y + ry],
        [x, y + ry - ky],
        [x + rx - kx, y],
        [x + rx, y],
        tolerance,
        0,
        &mut pts,
    );
    Some(Subpath {
        points: pts,
        closed: true,
    })
}

/// Builds a closed flattened subpath for an ellipse or circle.
pub(crate) fn flatten_ellipse(
    cx: f32,
    cy: f32,
    rx: f32,
    ry: f32,
    tolerance: f32,
) -> Option<Subpath> {
    if ![cx, cy, rx, ry].iter().all(|v| v.is_finite()) || rx <= 0.0 || ry <= 0.0 {
        return None;
    }
    let max_r = rx.max(ry);
    let steps = ((max_r / tolerance.max(0.05)).sqrt() * 4.0)
        .ceil()
        .clamp(16.0, 96.0) as usize;
    let mut pts = Vec::with_capacity(steps);
    for i in 0..steps {
        let angle = (i as f32 / steps as f32) * std::f32::consts::TAU;
        pts.push([cx + rx * angle.cos(), cy + ry * angle.sin()]);
    }
    Some(Subpath {
        points: pts,
        closed: true,
    })
}

fn ensure_started(cur_pts: &mut Vec<[f32; 2]>, cur: (f64, f64)) {
    if cur_pts.is_empty() {
        cur_pts.push([cur.0 as f32, cur.1 as f32]);
    }
}

fn flush_subpath(subpaths: &mut Vec<Subpath>, cur_pts: &mut Vec<[f32; 2]>, closed: bool) {
    if cur_pts.len() >= 2 {
        subpaths.push(Subpath {
            points: std::mem::take(cur_pts),
            closed,
        });
    } else {
        cur_pts.clear();
    }
}

fn resolve_pt(abs: bool, cur: (f64, f64), x: f64, y: f64) -> (f64, f64) {
    if abs { (x, y) } else { (cur.0 + x, cur.1 + y) }
}
