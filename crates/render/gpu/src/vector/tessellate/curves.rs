//! Adaptive quadratic/cubic Bezier and SVG elliptical arc flattening helpers.

use std::f64::consts::{FRAC_PI_2, TAU};

const MAX_SUBDIV_DEPTH: u32 = 10;

pub(super) fn flatten_quad(
    p0: [f32; 2],
    p1: [f32; 2],
    p2: [f32; 2],
    tol: f32,
    depth: u32,
    out: &mut Vec<[f32; 2]>,
) {
    let mid_x = (p0[0] + p2[0]) * 0.5;
    let mid_y = (p0[1] + p2[1]) * 0.5;
    let dx = p1[0] - mid_x;
    let dy = p1[1] - mid_y;
    if depth >= MAX_SUBDIV_DEPTH || (dx * dx + dy * dy) * 0.25 <= tol * tol {
        out.push(p2);
        return;
    }
    let p01 = mid(p0, p1);
    let p12 = mid(p1, p2);
    let p012 = mid(p01, p12);
    flatten_quad(p0, p01, p012, tol, depth + 1, out);
    flatten_quad(p012, p12, p2, tol, depth + 1, out);
}

pub(super) fn flatten_cubic(
    p0: [f32; 2],
    p1: [f32; 2],
    p2: [f32; 2],
    p3: [f32; 2],
    tol: f32,
    depth: u32,
    out: &mut Vec<[f32; 2]>,
) {
    let d1 = point_to_segment_dist_sq(p1, p0, p3);
    let d2 = point_to_segment_dist_sq(p2, p0, p3);
    if depth >= MAX_SUBDIV_DEPTH || d1.max(d2) <= tol * tol {
        out.push(p3);
        return;
    }
    let p01 = mid(p0, p1);
    let p12 = mid(p1, p2);
    let p23 = mid(p2, p3);
    let p012 = mid(p01, p12);
    let p123 = mid(p12, p23);
    let p0123 = mid(p012, p123);
    flatten_cubic(p0, p01, p012, p0123, tol, depth + 1, out);
    flatten_cubic(p0123, p123, p23, p3, tol, depth + 1, out);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn flatten_arc(
    start: (f64, f64),
    end: (f64, f64),
    raw_rx: f64,
    raw_ry: f64,
    rot_deg: f64,
    large_arc: bool,
    sweep: bool,
    tol: f32,
    out: &mut Vec<[f32; 2]>,
) {
    let (x1, y1) = start;
    let (x2, y2) = end;
    if (x1 - x2).abs() < 1e-9 && (y1 - y2).abs() < 1e-9 {
        return;
    }
    let (mut rx, mut ry) = (raw_rx.abs(), raw_ry.abs());
    if rx < 1e-9 || ry < 1e-9 {
        out.push([x2 as f32, y2 as f32]);
        return;
    }
    let phi = rot_deg.to_radians();
    let (cos_p, sin_p) = (phi.cos(), phi.sin());
    let (dx2, dy2) = ((x1 - x2) * 0.5, (y1 - y2) * 0.5);
    let x1p = cos_p * dx2 + sin_p * dy2;
    let y1p = -sin_p * dx2 + cos_p * dy2;
    let lambda = (x1p * x1p) / (rx * rx) + (y1p * y1p) / (ry * ry);
    if lambda > 1.0 {
        let s = lambda.sqrt();
        rx *= s;
        ry *= s;
    }
    let (rx2, ry2) = (rx * rx, ry * ry);
    let num = (rx2 * ry2 - rx2 * y1p * y1p - ry2 * x1p * x1p).max(0.0);
    let den = rx2 * y1p * y1p + ry2 * x1p * x1p;
    if den <= 1e-18 {
        out.push([x2 as f32, y2 as f32]);
        return;
    }
    let sign = if large_arc == sweep { -1.0 } else { 1.0 };
    let coef = sign * (num / den).sqrt();
    let (cxp, cyp) = (coef * (rx * y1p / ry), coef * -(ry * x1p / rx));
    let cx = cos_p * cxp - sin_p * cyp + (x1 + x2) * 0.5;
    let cy = sin_p * cxp + cos_p * cyp + (y1 + y2) * 0.5;
    let (ux, uy) = ((x1p - cxp) / rx, (y1p - cyp) / ry);
    let (vx, vy) = ((-x1p - cxp) / rx, (-y1p - cyp) / ry);
    let theta1 = uy.atan2(ux);
    let mut dtheta = (ux * vy - uy * vx).atan2(ux * vx + uy * vy);
    if !sweep && dtheta > 0.0 {
        dtheta -= TAU;
    } else if sweep && dtheta < 0.0 {
        dtheta += TAU;
    }
    let segments = (dtheta.abs() / FRAC_PI_2).ceil().max(1.0) as usize;
    let delta = dtheta / segments as f64;
    let alpha = (4.0 / 3.0) * (delta * 0.25).tan();
    let map = |px: f64, py: f64| -> [f32; 2] {
        [
            (cx + cos_p * rx * px - sin_p * ry * py) as f32,
            (cy + sin_p * rx * px + cos_p * ry * py) as f32,
        ]
    };
    let mut prev = [x1 as f32, y1 as f32];
    for i in 0..segments {
        let t1 = theta1 + (i as f64) * delta;
        let t2 = t1 + delta;
        let (c1, s1) = (t1.cos(), t1.sin());
        let (c2, s2) = (t2.cos(), t2.sin());
        let cp1 = map(c1 - alpha * s1, s1 + alpha * c1);
        let cp2 = map(c2 + alpha * s2, s2 - alpha * c2);
        let ep = map(c2, s2);
        flatten_cubic(prev, cp1, cp2, ep, tol, 0, out);
        prev = ep;
    }
}

#[inline]
fn mid(a: [f32; 2], b: [f32; 2]) -> [f32; 2] {
    [(a[0] + b[0]) * 0.5, (a[1] + b[1]) * 0.5]
}

fn point_to_segment_dist_sq(p: [f32; 2], a: [f32; 2], b: [f32; 2]) -> f32 {
    let abx = b[0] - a[0];
    let aby = b[1] - a[1];
    let len_sq = abx * abx + aby * aby;
    if len_sq <= 1e-10 {
        let dx = p[0] - a[0];
        let dy = p[1] - a[1];
        return dx * dx + dy * dy;
    }
    let t = (((p[0] - a[0]) * abx + (p[1] - a[1]) * aby) / len_sq).clamp(0.0, 1.0);
    let px = a[0] + t * abx;
    let py = a[1] + t * aby;
    let dx = p[0] - px;
    let dy = p[1] - py;
    dx * dx + dy * dy
}
