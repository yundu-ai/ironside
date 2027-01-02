//! David Eberly / Mapbox Earcut hole-bridging for compound multi-ring GPU vector fills.
//!
//! Classifies nested subpaths using non-zero winding semantics (matching `tiny-skia`'s
//! `FillRule::Winding`), bridges each hole from its rightmost vertex into its enclosing outer
//! ring, and delegates the merged single ring to [`super::earcut::triangulate_bridged_polygon`].

use super::earcut::{
    EPS, clean_ring, cross, dist_sq, has_self_intersection, point_in_polygon, point_in_triangle,
    segments_intersect, signed_area, triangulate_bridged_polygon, triangulate_polygon,
};
use super::flatten::Subpath;

struct CleanRing {
    points: Vec<[f32; 2]>,
    area: f32,
    abs_area: f32,
    bounds: [f32; 4],
}

/// Triangulates one or more subpaths (including compound outer rings with single or multiple
/// holes and nested islands) into `out` triangles.
///
/// Returns `false` (leaving `out` untouched) when any ring is self-intersecting, two rings have
/// crossing boundaries, or hole bridging / ear-clipping cannot guarantee an exact triangulation.
pub(crate) fn tessellate_fill_subpaths(subpaths: &[Subpath], out: &mut Vec<[f32; 2]>) -> bool {
    let mut rings: Vec<CleanRing> = Vec::with_capacity(subpaths.len());
    for sp in subpaths {
        let pts = clean_ring(&sp.points);
        if pts.len() < 3 {
            continue;
        }
        let area = signed_area(&pts);
        if area.abs() <= EPS {
            continue;
        }
        if has_self_intersection(&pts) {
            return false;
        }
        let bounds = ring_bounds(&pts);
        rings.push(CleanRing {
            points: pts,
            area,
            abs_area: area.abs(),
            bounds,
        });
    }

    if rings.is_empty() {
        return true;
    }
    if rings.len() == 1 {
        return triangulate_polygon(&rings[0].points, out);
    }

    // Reject rings whose boundaries strictly cross each other (needs boolean union / tiny-skia).
    for i in 0..rings.len() {
        for j in (i + 1)..rings.len() {
            if boxes_overlap(rings[i].bounds, rings[j].bounds)
                && rings_edges_intersect(&rings[i].points, &rings[j].points)
            {
                return false;
            }
        }
    }

    // Determine containment hierarchy and non-zero winding classification.
    let n = rings.len();
    let mut parents: Vec<Vec<usize>> = vec![Vec::new(); n];
    for i in 0..n {
        let probe = rings[i].points[0];
        for j in 0..n {
            if i == j || rings[j].abs_area <= rings[i].abs_area + EPS {
                continue;
            }
            if bounds_contain(rings[j].bounds, rings[i].bounds)
                && point_in_polygon(probe, &rings[j].points)
            {
                parents[i].push(j);
            }
        }
    }

    let mut is_outer = vec![false; n];
    let mut is_hole = vec![false; n];
    for i in 0..n {
        let parent_winding: i32 = parents[i]
            .iter()
            .map(|&p| if rings[p].area > 0.0 { 1 } else { -1 })
            .sum();
        let sign = if rings[i].area > 0.0 { 1 } else { -1 };
        let inner_winding = parent_winding + sign;
        if parent_winding == 0 && inner_winding != 0 {
            is_outer[i] = true;
        } else if parent_winding != 0 && inner_winding == 0 {
            is_hole[i] = true;
        }
        // Same-winding nested ring (`parent_winding != 0 && inner_winding != 0`) lies inside an
        // already-filled region under `FillRule::Winding` and adds no new cutout or geometry.
    }

    // Group each hole under its smallest enclosing outer ring.
    let mut hole_groups: Vec<Vec<usize>> = vec![Vec::new(); n];
    for i in 0..n {
        if !is_hole[i] {
            continue;
        }
        let direct_outer = parents[i]
            .iter()
            .copied()
            .filter(|&p| is_outer[p])
            .min_by(|&a, &b| rings[a].abs_area.total_cmp(&rings[b].abs_area));
        let Some(owner) = direct_outer else {
            return false;
        };
        hole_groups[owner].push(i);
    }

    let start_len = out.len();
    for i in 0..n {
        if !is_outer[i] {
            continue;
        }
        let mut outer = rings[i].points.clone();
        if rings[i].area < 0.0 {
            outer.reverse();
        }
        if hole_groups[i].is_empty() {
            if !triangulate_polygon(&outer, out) {
                out.truncate(start_len);
                return false;
            }
            continue;
        }

        let holes: Vec<Vec<[f32; 2]>> = hole_groups[i]
            .iter()
            .map(|&h| {
                let mut pts = rings[h].points.clone();
                // Holes must have opposite winding (negative signed area) relative to positive outer.
                if rings[h].area > 0.0 {
                    pts.reverse();
                }
                pts
            })
            .collect();

        let Some(merged) = bridge_holes(outer, holes) else {
            out.truncate(start_len);
            return false;
        };
        if !triangulate_bridged_polygon(&merged, out) {
            out.truncate(start_len);
            return false;
        }
    }

    true
}

/// Bridges all negative-area `holes` into a positive-area `outer` ring using David Eberly's
/// rightmost-vertex horizontal-ray algorithm, returning a single combined polygon ring.
fn bridge_holes(mut poly: Vec<[f32; 2]>, holes: Vec<Vec<[f32; 2]>>) -> Option<Vec<[f32; 2]>> {
    // Pair each hole with its rightmost vertex index and sort descending by rightmost X so
    // earlier bridges never obstruct later holes to the left.
    let mut ordered: Vec<(usize, [f32; 2], Vec<[f32; 2]>)> = holes
        .into_iter()
        .map(|h| {
            let rm_idx = rightmost_vertex_index(&h);
            let rm_pt = h[rm_idx];
            (rm_idx, rm_pt, h)
        })
        .collect();
    ordered.sort_by(|a, b| {
        b.1[0]
            .total_cmp(&a.1[0])
            .then_with(|| a.1[1].total_cmp(&b.1[1]))
    });

    for (h_idx, m_pt, hole) in ordered {
        let bridge_idx = find_bridge_vertex(&poly, m_pt)?;
        let mut combined = Vec::with_capacity(poly.len() + hole.len() + 2);
        combined.extend_from_slice(&poly[..=bridge_idx]);
        combined.extend_from_slice(&hole[h_idx..]);
        combined.extend_from_slice(&hole[..=h_idx]);
        combined.extend_from_slice(&poly[bridge_idx..]);
        poly = combined;
    }

    Some(poly)
}

fn rightmost_vertex_index(pts: &[[f32; 2]]) -> usize {
    let mut best = 0usize;
    for i in 1..pts.len() {
        let p = pts[i];
        let b = pts[best];
        if p[0] > b[0] + EPS || ((p[0] - b[0]).abs() <= EPS && p[1] < b[1]) {
            best = i;
        }
    }
    best
}

/// Finds the mutually visible vertex index in `poly` for hole rightmost vertex `m` by casting a
/// `+x` horizontal ray from `m` and resolving any reflex vertices inside triangle `(m, I, P)`.
fn find_bridge_vertex(poly: &[[f32; 2]], m: [f32; 2]) -> Option<usize> {
    let n = poly.len();
    let mut best_ix = f32::INFINITY;
    let mut best_edge: Option<(usize, usize)> = None;

    for i in 0..n {
        let j = (i + 1) % n;
        let a = poly[i];
        let b = poly[j];

        // Skip edges completely to the left of `m`.
        if a[0].max(b[0]) < m[0] - EPS {
            continue;
        }

        // Handle horizontal edges lying on `y = m.y`.
        if (a[1] - m[1]).abs() <= EPS && (b[1] - m[1]).abs() <= EPS {
            let min_x = a[0].min(b[0]);
            if min_x >= m[0] - EPS && min_x < best_ix {
                best_ix = min_x;
                best_edge = Some((i, j));
            }
            continue;
        }

        // Ray intersection with non-horizontal edges straddling `m.y`.
        let crosses =
            (a[1] <= m[1] + EPS && b[1] > m[1] - EPS) || (b[1] <= m[1] + EPS && a[1] > m[1] - EPS);
        if !crosses || (b[1] - a[1]).abs() <= EPS {
            continue;
        }

        let t = ((m[1] - a[1]) / (b[1] - a[1])).clamp(0.0, 1.0);
        let ix = a[0] + t * (b[0] - a[0]);
        if ix >= m[0] - EPS && ix < best_ix - EPS {
            best_ix = ix;
            best_edge = Some((i, j));
        }
    }

    let (ei, ej) = best_edge?;
    let intersection = [best_ix, m[1]];
    let a = poly[ei];
    let b = poly[ej];

    // If the ray hits an existing vertex directly, that vertex is immediately visible.
    if dist_sq(intersection, a) <= EPS * EPS {
        return Some(select_visible_duplicate(poly, ei, m));
    }
    if dist_sq(intersection, b) <= EPS * EPS {
        return Some(select_visible_duplicate(poly, ej, m));
    }

    // Otherwise select the endpoint of the intersected edge with maximum X as candidate `P`.
    let mut candidate_idx = if a[0] >= b[0] { ei } else { ej };
    let p_pt = poly[candidate_idx];

    // Check all reflex vertices of `poly` that fall inside triangle `(m, intersection, p_pt)`.
    let (tri_a, tri_b, tri_c) = if cross(m, intersection, p_pt) >= 0.0 {
        (m, intersection, p_pt)
    } else {
        (m, p_pt, intersection)
    };

    let mut min_tan = f32::INFINITY;
    let mut best_dist = f32::INFINITY;
    let mut found_reflex = false;

    for i in 0..n {
        let r = poly[i];
        if dist_sq(r, p_pt) <= EPS * EPS || dist_sq(r, m) <= EPS * EPS {
            continue;
        }
        let prev_pt = poly[(i + n - 1) % n];
        let next_pt = poly[(i + 1) % n];
        // In a positive-area outer polygon, a reflex vertex has `cross(prev, r, next) < 0`.
        if cross(prev_pt, r, next_pt) >= -EPS {
            continue;
        }
        if !point_in_triangle(r, tri_a, tri_b, tri_c) {
            continue;
        }
        let dx = (r[0] - m[0]).abs();
        let dy = (r[1] - m[1]).abs();
        let tan = if dx <= EPS { f32::INFINITY } else { dy / dx };
        let d2 = dist_sq(m, r);
        if !found_reflex || tan < min_tan - EPS || ((tan - min_tan).abs() <= EPS && d2 < best_dist)
        {
            found_reflex = true;
            min_tan = tan;
            best_dist = d2;
            candidate_idx = i;
        }
    }

    Some(select_visible_duplicate(poly, candidate_idx, m))
}

/// When earlier hole bridges created duplicate coordinates at `poly[idx]`, pick the copy whose
/// local interior sector contains the direction toward `m` so the new bridge does not cross edges.
fn select_visible_duplicate(poly: &[[f32; 2]], idx: usize, m: [f32; 2]) -> usize {
    let target = poly[idx];
    let n = poly.len();
    for i in 0..n {
        if dist_sq(poly[i], target) > EPS * EPS {
            continue;
        }
        let prev = poly[(i + n - 1) % n];
        let next = poly[(i + 1) % n];
        if locally_inside(prev, target, next, m) {
            return i;
        }
    }
    idx
}

/// Returns `true` if segment `cur -> target` enters the local interior of positive-area corner
/// `(prev, cur, next)`.
fn locally_inside(prev: [f32; 2], cur: [f32; 2], next: [f32; 2], target: [f32; 2]) -> bool {
    if cross(prev, cur, next) >= 0.0 {
        // Convex corner: `target` must lie on the interior (left) side of both incident edges.
        cross(cur, next, target) >= -EPS && cross(prev, cur, target) >= -EPS
    } else {
        // Reflex corner: `target` is inside unless it lies strictly in the exterior wedge.
        cross(cur, next, target) >= -EPS || cross(prev, cur, target) >= -EPS
    }
}

fn ring_bounds(pts: &[[f32; 2]]) -> [f32; 4] {
    let mut b = [pts[0][0], pts[0][1], pts[0][0], pts[0][1]];
    for &p in &pts[1..] {
        b[0] = b[0].min(p[0]);
        b[1] = b[1].min(p[1]);
        b[2] = b[2].max(p[0]);
        b[3] = b[3].max(p[1]);
    }
    b
}

fn boxes_overlap(a: [f32; 4], b: [f32; 4]) -> bool {
    a[0] <= b[2] + EPS && a[2] >= b[0] - EPS && a[1] <= b[3] + EPS && a[3] >= b[1] - EPS
}

fn bounds_contain(outer: [f32; 4], inner: [f32; 4]) -> bool {
    outer[0] <= inner[0] + EPS
        && outer[1] <= inner[1] + EPS
        && outer[2] >= inner[2] - EPS
        && outer[3] >= inner[3] - EPS
}

fn rings_edges_intersect(a: &[[f32; 2]], b: &[[f32; 2]]) -> bool {
    let na = a.len();
    let nb = b.len();
    for i in 0..na {
        let a1 = a[i];
        let a2 = a[(i + 1) % na];
        for j in 0..nb {
            let b1 = b[j];
            let b2 = b[(j + 1) % nb];
            if segments_intersect(a1, a2, b1, b2) {
                return true;
            }
        }
    }
    false
}
