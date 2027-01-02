//! Pure-Rust polyline/path stroke extrusion into GPU triangle lists.
//!
//! Expands open and closed polylines along segment normals with configurable stroke width,
//! line caps (`Butt`, `Round`, `Square`), and line joins (`Miter` with limit fallback, `Bevel`,
//! `Round`).

use std::f32::consts::PI;

use ironside_core::semantic::{StrokeLineCap, StrokeLineJoin};

const EPS: f32 = 1e-5;
const MITER_LIMIT: f32 = 4.0;

#[derive(Clone, Copy)]
struct Seg {
    p0: [f32; 2],
    p1: [f32; 2],
    dir: [f32; 2],
    left: [f32; 2],
}

/// Expands a single open or closed polyline into stroke triangles in `out`.
pub(crate) fn stroke_polyline(
    points: &[[f32; 2]],
    closed: bool,
    width: f32,
    cap: StrokeLineCap,
    join: StrokeLineJoin,
    out: &mut Vec<[f32; 2]>,
) {
    if !width.is_finite() || width <= 0.0 || points.len() < 2 {
        return;
    }
    let hw = width * 0.5;
    let segs = build_segments(points, closed);
    if segs.is_empty() {
        return;
    }

    // 1. Quad body for every segment.
    for seg in &segs {
        let l0 = offset(seg.p0, seg.left, hw);
        let r0 = offset(seg.p0, seg.left, -hw);
        let l1 = offset(seg.p1, seg.left, hw);
        let r1 = offset(seg.p1, seg.left, -hw);
        push_quad(out, l0, r0, r1, l1);
    }

    // 2. Joins between consecutive segments.
    let join_count = if closed {
        segs.len()
    } else {
        segs.len().saturating_sub(1)
    };
    for i in 0..join_count {
        let a = segs[i];
        let b = segs[(i + 1) % segs.len()];
        emit_join(a, b, hw, join, out);
    }

    // 3. Caps for open polylines.
    if !closed {
        let first = segs[0];
        let last = segs[segs.len() - 1];
        emit_cap(first.p0, [-first.dir[0], -first.dir[1]], hw, cap, out);
        emit_cap(last.p1, last.dir, hw, cap, out);
    }
}

fn build_segments(points: &[[f32; 2]], closed: bool) -> Vec<Seg> {
    let mut segs = Vec::with_capacity(points.len());
    let pair_count = if closed {
        points.len()
    } else {
        points.len().saturating_sub(1)
    };
    for i in 0..pair_count {
        let p0 = points[i];
        let p1 = points[(i + 1) % points.len()];
        if !p0[0].is_finite() || !p0[1].is_finite() || !p1[0].is_finite() || !p1[1].is_finite() {
            continue;
        }
        let dx = p1[0] - p0[0];
        let dy = p1[1] - p0[1];
        let len = (dx * dx + dy * dy).sqrt();
        if len <= EPS {
            continue;
        }
        let dir = [dx / len, dy / len];
        let left = [-dir[1], dir[0]];
        segs.push(Seg { p0, p1, dir, left });
    }
    segs
}

fn emit_join(a: Seg, b: Seg, hw: f32, join: StrokeLineJoin, out: &mut Vec<[f32; 2]>) {
    let pivot = a.p1;
    let turn = a.dir[0] * b.dir[1] - a.dir[1] * b.dir[0];
    if turn.abs() <= 1e-4 {
        return;
    }
    // Outer side is opposite to the turn direction.
    let sign = if turn > 0.0 { -1.0 } else { 1.0 };
    let n0 = [a.left[0] * sign, a.left[1] * sign];
    let n1 = [b.left[0] * sign, b.left[1] * sign];
    let p_a = offset(pivot, n0, hw);
    let p_b = offset(pivot, n1, hw);

    match join {
        StrokeLineJoin::Bevel => {
            out.extend_from_slice(&[pivot, p_a, p_b]);
        }
        StrokeLineJoin::Miter => {
            let denom = n0[0] * n1[0] + n0[1] * n1[1] + 1.0;
            if denom > 1e-4 {
                let miter_scale = 2.0 / denom;
                let half_bisector = [(n0[0] + n1[0]) * 0.5, (n0[1] + n1[1]) * 0.5];
                let miter_vec = [
                    half_bisector[0] * miter_scale,
                    half_bisector[1] * miter_scale,
                ];
                let miter_len = (miter_vec[0] * miter_vec[0] + miter_vec[1] * miter_vec[1]).sqrt();
                if miter_len <= MITER_LIMIT {
                    let tip = offset(pivot, miter_vec, hw);
                    out.extend_from_slice(&[pivot, p_a, tip, pivot, tip, p_b]);
                    return;
                }
            }
            out.extend_from_slice(&[pivot, p_a, p_b]);
        }
        StrokeLineJoin::Round => {
            emit_arc_fan(pivot, n0, n1, hw, out);
        }
    }
}

fn emit_cap(
    center: [f32; 2],
    outward_dir: [f32; 2],
    hw: f32,
    cap: StrokeLineCap,
    out: &mut Vec<[f32; 2]>,
) {
    match cap {
        StrokeLineCap::Butt => {}
        StrokeLineCap::Square => {
            let left = [-outward_dir[1], outward_dir[0]];
            let p0 = offset(center, left, hw);
            let p1 = offset(center, left, -hw);
            let tip = offset(center, outward_dir, hw);
            let p2 = offset(tip, left, -hw);
            let p3 = offset(tip, left, hw);
            push_quad(out, p0, p1, p2, p3);
        }
        StrokeLineCap::Round => {
            let start_angle = (-outward_dir[0]).atan2(outward_dir[1]);
            let steps = ((hw * 0.75).ceil() as usize).clamp(6, 20);
            let step = PI / steps as f32;
            let mut prev = [
                center[0] + start_angle.cos() * hw,
                center[1] + start_angle.sin() * hw,
            ];
            for i in 1..=steps {
                let a = start_angle - step * i as f32;
                let cur = [center[0] + a.cos() * hw, center[1] + a.sin() * hw];
                out.extend_from_slice(&[center, prev, cur]);
                prev = cur;
            }
        }
    }
}

fn emit_arc_fan(center: [f32; 2], n0: [f32; 2], n1: [f32; 2], hw: f32, out: &mut Vec<[f32; 2]>) {
    let a0 = n0[1].atan2(n0[0]);
    let mut delta = n1[1].atan2(n1[0]) - a0;
    while delta > PI {
        delta -= 2.0 * PI;
    }
    while delta < -PI {
        delta += 2.0 * PI;
    }
    let steps = ((delta.abs() * hw * 0.5).ceil() as usize).clamp(3, 16);
    let mut prev = offset(center, n0, hw);
    for i in 1..=steps {
        let t = i as f32 / steps as f32;
        let a = a0 + delta * t;
        let cur = [center[0] + a.cos() * hw, center[1] + a.sin() * hw];
        out.extend_from_slice(&[center, prev, cur]);
        prev = cur;
    }
}

#[inline]
fn offset(p: [f32; 2], dir: [f32; 2], dist: f32) -> [f32; 2] {
    [p[0] + dir[0] * dist, p[1] + dir[1] * dist]
}

#[inline]
fn push_quad(out: &mut Vec<[f32; 2]>, a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) {
    out.extend_from_slice(&[a, b, c, a, c, d]);
}
