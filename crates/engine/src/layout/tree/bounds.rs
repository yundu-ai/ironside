use ironside_core::geometry::{Point, Rect, Transform};

const TRANSFORM_DET_EPSILON: f32 = 1e-12;
const TRANSFORM_AABB_EPSILON: f32 = 1e-3;

// Stores exact [min_x, max_x) × [min_y, max_y) endpoints rather than width/height to avoid
// IEEE-754 rounding drift in half-open hit-test bounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct SubtreeBounds {
    pub(crate) min_x: f32,
    pub(crate) min_y: f32,
    pub(crate) max_x: f32,
    pub(crate) max_y: f32,
}

impl SubtreeBounds {
    #[inline]
    pub(crate) fn from_rect(rect: Rect<f32>) -> Option<Self> {
        (rect.width > 0.0 && rect.height > 0.0).then_some(Self {
            min_x: rect.x,
            min_y: rect.y,
            max_x: rect.x + rect.width,
            max_y: rect.y + rect.height,
        })
    }

    #[inline]
    pub(crate) fn union(self, other: Self) -> Self {
        Self {
            min_x: self.min_x.min(other.min_x),
            min_y: self.min_y.min(other.min_y),
            max_x: self.max_x.max(other.max_x),
            max_y: self.max_y.max(other.max_y),
        }
    }

    #[inline]
    pub(crate) fn contains_half_open(self, x: f32, y: f32) -> bool {
        x >= self.min_x && x < self.max_x && y >= self.min_y && y < self.max_y
    }
}

/// Applies a 2D affine `transform` around the center of `rect`, matching GPU `apply_rect_transform`
/// and vertex rotation (`p' = center + (e, f) + [a c; b d] * (p - center)`).
#[inline]
pub(crate) fn forward_point_around_rect(
    rect: Rect<f32>,
    transform: Transform,
    point: Point<f32>,
) -> Point<f32> {
    let cx = rect.x + rect.width * 0.5;
    let cy = rect.y + rect.height * 0.5;
    let dx = point.x - cx;
    let dy = point.y - cy;
    Point::new(
        cx + transform.e + transform.a * dx + transform.c * dy,
        cy + transform.f + transform.b * dx + transform.d * dy,
    )
}

/// Inverts a 2D affine `transform` applied around the center of `rect`.
/// Returns `None` when the matrix is singular or produces non-finite coordinates.
#[inline]
pub(crate) fn inverse_point_around_rect(
    rect: Rect<f32>,
    transform: Transform,
    point: Point<f32>,
) -> Option<Point<f32>> {
    let det = transform.a * transform.d - transform.b * transform.c;
    if !det.is_finite() || det.abs() <= TRANSFORM_DET_EPSILON {
        return None;
    }
    let cx = rect.x + rect.width * 0.5;
    let cy = rect.y + rect.height * 0.5;
    let u = point.x - (cx + transform.e);
    let v = point.y - (cy + transform.f);
    let inv_det = 1.0 / det;
    let dx = (transform.d * u - transform.c * v) * inv_det;
    let dy = (-transform.b * u + transform.a * v) * inv_det;
    let out = Point::new(cx + dx, cy + dy);
    (out.x.is_finite() && out.y.is_finite()).then_some(out)
}

/// Transforms `bounds` through `transform` (around `rect`'s center) and returns its conservative
/// parent-space axis-aligned bounding box for `SubtreeBounds` pruning.
pub(crate) fn transform_bounds_around_rect(
    rect: Rect<f32>,
    transform: Transform,
    bounds: SubtreeBounds,
) -> Option<SubtreeBounds> {
    let det = transform.a * transform.d - transform.b * transform.c;
    if !det.is_finite() || det.abs() <= TRANSFORM_DET_EPSILON {
        return None;
    }
    let corners = [
        Point::new(bounds.min_x, bounds.min_y),
        Point::new(bounds.max_x, bounds.min_y),
        Point::new(bounds.max_x, bounds.max_y),
        Point::new(bounds.min_x, bounds.max_y),
    ];
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for corner in corners {
        let mapped = forward_point_around_rect(rect, transform, corner);
        if !mapped.x.is_finite() || !mapped.y.is_finite() {
            return None;
        }
        min_x = min_x.min(mapped.x);
        min_y = min_y.min(mapped.y);
        max_x = max_x.max(mapped.x);
        max_y = max_y.max(mapped.y);
    }
    let has_linear = (transform.a - 1.0).abs() > 1e-6
        || transform.b.abs() > 1e-6
        || transform.c.abs() > 1e-6
        || (transform.d - 1.0).abs() > 1e-6;
    let pad = if has_linear {
        TRANSFORM_AABB_EPSILON
    } else {
        0.0
    };
    Some(SubtreeBounds {
        min_x: min_x - pad,
        min_y: min_y - pad,
        max_x: max_x + pad,
        max_y: max_y + pad,
    })
}

/// Combines a node's own bounds with its children's bounds while honoring independent X/Y clipping.
pub(crate) fn combine_subtree_bounds(
    self_bounds: Option<SubtreeBounds>,
    children_bounds: Option<SubtreeBounds>,
    clip_x: bool,
    clip_y: bool,
) -> Option<SubtreeBounds> {
    match (clip_x, clip_y) {
        (true, true) => self_bounds,
        (false, false) => match (self_bounds, children_bounds) {
            (Some(s), Some(c)) => Some(s.union(c)),
            (Some(s), None) => Some(s),
            (None, Some(c)) => Some(c),
            (None, None) => None,
        },
        (true, false) => {
            let s = self_bounds?;
            match children_bounds {
                Some(c) => Some(SubtreeBounds {
                    min_x: s.min_x,
                    max_x: s.max_x,
                    min_y: s.min_y.min(c.min_y),
                    max_y: s.max_y.max(c.max_y),
                }),
                None => Some(s),
            }
        }
        (false, true) => {
            let s = self_bounds?;
            match children_bounds {
                Some(c) => Some(SubtreeBounds {
                    min_x: s.min_x.min(c.min_x),
                    max_x: s.max_x.max(c.max_x),
                    min_y: s.min_y,
                    max_y: s.max_y,
                }),
                None => Some(s),
            }
        }
    }
}
