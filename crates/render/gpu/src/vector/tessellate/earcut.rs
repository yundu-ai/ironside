//! Pure-Rust Earcut polygon triangulation for GPU vector fill tessellation.
//!
//! Supports both single simple rings ([`triangulate_polygon`]) and hole-bridged polygons
//! ([`triangulate_bridged_polygon`]) produced by [`super::holes`]. Emits triangle vertices in
//! `[x, y]` physical/local coordinates and returns `false` if ear-clipping cannot cleanly finish.

pub(super) const EPS: f32 = 1e-5;
const MAX_SELF_INTERSECT_VERTS: usize = 512;

/// Triangulates a single simple closed polygon into `out_triangles` (3 points per triangle).
///
/// Returns `true` if triangulation succeeded (including empty/degenerate zero-area shapes),
/// or `false` if the polygon is self-intersecting or failed ear-clipping and needs fallback.
pub(crate) fn triangulate_polygon(ring: &[[f32; 2]], out_triangles: &mut Vec<[f32; 2]>) -> bool {
    let mut pts = clean_ring(ring);
    if pts.len() < 3 {
        return true;
    }

    if has_self_intersection(&pts) {
        return false;
    }

    let area = signed_area(&pts);
    if area.abs() <= EPS {
        return true;
    }
    // Normalize to positive signed area (CCW in standard math coords, CW in Y-down screen coords).
    if area < 0.0 {
        pts.reverse();
    }

    earcut_positive_ring(&pts, out_triangles, false)
}

/// Triangulates a positive-area polygon whose inner holes have already been spliced in via
/// zero-width bridge edges.
///
/// Unlike [`triangulate_polygon`], this skips duplicate-vertex removal and self-intersection
/// rejection so coincident bridge vertices remain intact during ear clipping.
pub(super) fn triangulate_bridged_polygon(
    pts: &[[f32; 2]],
    out_triangles: &mut Vec<[f32; 2]>,
) -> bool {
    if pts.len() < 3 {
        return true;
    }
    earcut_positive_ring(pts, out_triangles, true)
}

fn earcut_positive_ring(
    pts: &[[f32; 2]],
    out_triangles: &mut Vec<[f32; 2]>,
    allow_bridges: bool,
) -> bool {
    let n = pts.len();
    if n == 3 {
        if cross(pts[0], pts[1], pts[2]).abs() > EPS * 0.1 {
            out_triangles.extend_from_slice(pts);
        }
        return true;
    }

    // Doubly-linked circular index list over `pts`.
    let mut prev: Vec<usize> = (0..n).map(|i| if i == 0 { n - 1 } else { i - 1 }).collect();
    let mut next: Vec<usize> = (0..n).map(|i| if i + 1 == n { 0 } else { i + 1 }).collect();
    let mut active = vec![true; n];
    let mut remaining = n;

    let start_len = out_triangles.len();
    out_triangles.reserve((n.saturating_sub(2)) * 3);

    let mut cur = 0usize;
    let mut guard = n.saturating_mul(n).max(64);
    let mut since_last_ear = 0usize;

    while remaining > 3 && guard > 0 {
        guard -= 1;
        let p = prev[cur];
        let q = next[cur];

        // Collapse coincident consecutive vertices created when a hole bridge closes.
        if allow_bridges
            && (dist_sq(pts[p], pts[cur]) <= EPS * EPS || dist_sq(pts[cur], pts[q]) <= EPS * EPS)
        {
            next[p] = q;
            prev[q] = p;
            active[cur] = false;
            remaining -= 1;
            cur = q;
            since_last_ear = 0;
            continue;
        }

        if is_ear(p, cur, q, pts, &next, &active, remaining, allow_bridges) {
            out_triangles.push(pts[p]);
            out_triangles.push(pts[cur]);
            out_triangles.push(pts[q]);

            // Unlink `cur`.
            next[p] = q;
            prev[q] = p;
            active[cur] = false;
            remaining -= 1;

            // If unlinking `cur` made `p` and `q` coincide (returning across a zero-width bridge),
            // collapse `q` immediately to keep the ring manifold.
            if allow_bridges && remaining > 3 && dist_sq(pts[p], pts[q]) <= EPS * EPS {
                let qn = next[q];
                next[p] = qn;
                prev[qn] = p;
                active[q] = false;
                remaining -= 1;
                cur = qn;
            } else {
                cur = q;
            }
            since_last_ear = 0;
        } else {
            cur = q;
            since_last_ear += 1;
            if since_last_ear > remaining {
                // One recovery pass: prune strictly collinear zero-area vertices that can appear
                // after clipping around bridge endpoints, then resume ear clipping.
                if let Some(next_cur) = prune_collinear_vertex(
                    cur,
                    pts,
                    &mut prev,
                    &mut next,
                    &mut active,
                    &mut remaining,
                ) {
                    cur = next_cur;
                    since_last_ear = 0;
                    continue;
                }
                out_triangles.truncate(start_len);
                return false;
            }
        }
    }

    if remaining != 3 {
        out_triangles.truncate(start_len);
        return false;
    }

    let p = prev[cur];
    let q = next[cur];
    if cross(pts[p], pts[cur], pts[q]).abs() > EPS * 0.1 {
        out_triangles.push(pts[p]);
        out_triangles.push(pts[cur]);
        out_triangles.push(pts[q]);
    }
    true
}

fn prune_collinear_vertex(
    start: usize,
    pts: &[[f32; 2]],
    prev: &mut [usize],
    next: &mut [usize],
    active: &mut [bool],
    remaining: &mut usize,
) -> Option<usize> {
    let mut idx = start;
    for _ in 0..*remaining {
        let p = prev[idx];
        let q = next[idx];
        if cross(pts[p], pts[idx], pts[q]).abs() <= EPS {
            next[p] = q;
            prev[q] = p;
            active[idx] = false;
            *remaining -= 1;
            return Some(q);
        }
        idx = q;
    }
    None
}

pub(super) fn clean_ring(ring: &[[f32; 2]]) -> Vec<[f32; 2]> {
    let mut pts: Vec<[f32; 2]> = Vec::with_capacity(ring.len());
    for &p in ring {
        if !p[0].is_finite() || !p[1].is_finite() {
            continue;
        }
        if let Some(&last) = pts.last()
            && dist_sq(last, p) <= EPS * EPS
        {
            continue;
        }
        pts.push(p);
    }
    while pts.len() >= 2 && dist_sq(pts[0], *pts.last().expect("non-empty")) <= EPS * EPS {
        pts.pop();
    }
    // Remove strictly collinear intermediate vertices to keep ear-clipping numerically stable.
    let mut changed = true;
    while changed && pts.len() >= 3 {
        changed = false;
        let len = pts.len();
        let mut filtered = Vec::with_capacity(len);
        for i in 0..len {
            let a = pts[(i + len - 1) % len];
            let b = pts[i];
            let c = pts[(i + 1) % len];
            if cross(a, b, c).abs() <= EPS && dot_dir(a, b, c) >= 0.0 {
                changed = true;
            } else {
                filtered.push(b);
            }
        }
        pts = filtered;
    }
    pts
}

pub(super) fn signed_area(pts: &[[f32; 2]]) -> f32 {
    let n = pts.len();
    let mut sum = 0.0f32;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        sum += a[0] * b[1] - b[0] * a[1];
    }
    sum * 0.5
}

#[allow(clippy::too_many_arguments)]
fn is_ear(
    p: usize,
    cur: usize,
    q: usize,
    pts: &[[f32; 2]],
    next: &[usize],
    active: &[bool],
    remaining: usize,
    allow_bridges: bool,
) -> bool {
    let a = pts[p];
    let b = pts[cur];
    let c = pts[q];
    // Vertex `b` must be strictly convex (positive cross product after positive-area normalization).
    if cross(a, b, c) <= EPS {
        return false;
    }

    let min_x = a[0].min(b[0]).min(c[0]) - EPS;
    let max_x = a[0].max(b[0]).max(c[0]) + EPS;
    let min_y = a[1].min(b[1]).min(c[1]) - EPS;
    let max_y = a[1].max(b[1]).max(c[1]) + EPS;

    let mut idx = next[q];
    let mut steps = 0usize;
    while idx != p && steps < remaining {
        steps += 1;
        if active[idx] {
            let pt = pts[idx];
            if pt[0] >= min_x
                && pt[0] <= max_x
                && pt[1] >= min_y
                && pt[1] <= max_y
                && !(allow_bridges
                    && (dist_sq(pt, a) <= EPS * EPS
                        || dist_sq(pt, b) <= EPS * EPS
                        || dist_sq(pt, c) <= EPS * EPS))
                && point_in_triangle(pt, a, b, c)
            {
                return false;
            }
        }
        idx = next[idx];
    }
    true
}

pub(super) fn point_in_triangle(p: [f32; 2], a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> bool {
    let c1 = cross(a, b, p);
    let c2 = cross(b, c, p);
    let c3 = cross(c, a, p);
    c1 >= -EPS && c2 >= -EPS && c3 >= -EPS
}

/// Ray-casting point-in-polygon test (returns `true` if `pt` lies strictly inside `ring`).
pub(super) fn point_in_polygon(pt: [f32; 2], ring: &[[f32; 2]]) -> bool {
    let n = ring.len();
    if n < 3 {
        return false;
    }
    let mut inside = false;
    let mut j = n - 1;
    for i in 0..n {
        let a = ring[i];
        let b = ring[j];
        if (a[1] > pt[1]) != (b[1] > pt[1]) {
            let x_int = a[0] + (pt[1] - a[1]) * (b[0] - a[0]) / (b[1] - a[1]);
            if pt[0] < x_int {
                inside = !inside;
            }
        }
        j = i;
    }
    inside
}

pub(super) fn has_self_intersection(pts: &[[f32; 2]]) -> bool {
    let n = pts.len();
    if !(4..=MAX_SELF_INTERSECT_VERTS).contains(&n) {
        return n > MAX_SELF_INTERSECT_VERTS;
    }
    for i in 0..n {
        let a1 = pts[i];
        let a2 = pts[(i + 1) % n];
        for j in (i + 2)..n {
            if i == 0 && j == n - 1 {
                continue;
            }
            let b1 = pts[j];
            let b2 = pts[(j + 1) % n];
            if segments_intersect(a1, a2, b1, b2) {
                return true;
            }
        }
    }
    false
}

pub(super) fn segments_intersect(a1: [f32; 2], a2: [f32; 2], b1: [f32; 2], b2: [f32; 2]) -> bool {
    if a1[0].max(a2[0]) < b1[0].min(b2[0]) - EPS
        || b1[0].max(b2[0]) < a1[0].min(a2[0]) - EPS
        || a1[1].max(a2[1]) < b1[1].min(b2[1]) - EPS
        || b1[1].max(b2[1]) < a1[1].min(a2[1]) - EPS
    {
        return false;
    }
    let d1 = cross(a1, a2, b1);
    let d2 = cross(a1, a2, b2);
    let d3 = cross(b1, b2, a1);
    let d4 = cross(b1, b2, a2);
    ((d1 > EPS && d2 < -EPS) || (d1 < -EPS && d2 > EPS))
        && ((d3 > EPS && d4 < -EPS) || (d3 < -EPS && d4 > EPS))
}

#[inline]
pub(super) fn cross(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])
}

#[inline]
fn dot_dir(a: [f32; 2], b: [f32; 2], c: [f32; 2]) -> f32 {
    (b[0] - a[0]) * (c[0] - b[0]) + (b[1] - a[1]) * (c[1] - b[1])
}

#[inline]
pub(super) fn dist_sq(a: [f32; 2], b: [f32; 2]) -> f32 {
    let dx = b[0] - a[0];
    let dy = b[1] - a[1];
    dx * dx + dy * dy
}
