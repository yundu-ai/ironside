//! Easing curves and scalar, color, and affine transform interpolation helpers.

use ironside_core::geometry::Transform;
use ironside_core::style::{Color, TransitionEasing};

use super::spring::evaluate_analytical;

/// Value types that support smooth interpolation across normalized progress `t`.
pub trait Interpolate: Copy {
    fn interpolate(self, other: Self, t: f32) -> Self;
}

impl Interpolate for f32 {
    #[inline]
    fn interpolate(self, other: Self, t: f32) -> Self {
        lerp_f32(self, other, t)
    }
}

impl Interpolate for Color {
    #[inline]
    fn interpolate(self, other: Self, t: f32) -> Self {
        lerp_color(self, other, t)
    }
}

impl Interpolate for Transform {
    #[inline]
    fn interpolate(self, other: Self, t: f32) -> Self {
        lerp_transform(self, other, t)
    }
}

/// Easing curve applied to normalized transition progress `t ∈ [0.0, 1.0]`.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Easing {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    EaseInOut,
    CubicBezier(f32, f32, f32, f32),
    Spring {
        stiffness: f32,
        damping: f32,
    },
}

impl From<TransitionEasing> for Easing {
    fn from(value: TransitionEasing) -> Self {
        match value {
            TransitionEasing::Linear => Self::Linear,
            TransitionEasing::EaseIn => Self::EaseIn,
            TransitionEasing::EaseOut => Self::EaseOut,
            TransitionEasing::EaseInOut => Self::EaseInOut,
            TransitionEasing::CubicBezier(x1, y1, x2, y2) => Self::CubicBezier(x1, y1, x2, y2),
            TransitionEasing::Spring { stiffness, damping } => Self::Spring { stiffness, damping },
        }
    }
}

impl Easing {
    /// Standard UI cubic-bezier curve (`cubic-bezier(0.2, 0.0, 0.0, 1.0)`).
    pub const fn standard() -> Self {
        Self::CubicBezier(0.2, 0.0, 0.0, 1.0)
    }

    /// Standard deceleration curve (`cubic-bezier(0.0, 0.0, 0.2, 1.0)`).
    pub const fn decelerate() -> Self {
        Self::CubicBezier(0.0, 0.0, 0.2, 1.0)
    }

    /// Standard acceleration curve (`cubic-bezier(0.4, 0.0, 1.0, 1.0)`).
    pub const fn accelerate() -> Self {
        Self::CubicBezier(0.4, 0.0, 1.0, 1.0)
    }

    /// Classic CSS `ease` curve (`cubic-bezier(0.25, 0.1, 0.25, 1.0)`).
    pub const fn ease() -> Self {
        Self::CubicBezier(0.25, 0.1, 0.25, 1.0)
    }

    pub fn sample(self, t: f32) -> f32 {
        let t = t.clamp(0.0, 1.0);
        match self {
            Self::Linear => t,
            Self::EaseIn => t * t,
            Self::EaseOut => 1.0 - (1.0 - t) * (1.0 - t),
            Self::EaseInOut => {
                if t < 0.5 {
                    2.0 * t * t
                } else {
                    1.0 - (-2.0 * t + 2.0).powi(2) * 0.5
                }
            }
            Self::CubicBezier(x1, y1, x2, y2) => sample_cubic_bezier(x1, y1, x2, y2, t),
            Self::Spring { stiffness, damping } => sample_spring(stiffness, damping, t),
        }
    }
}

#[inline]
fn cubic_bezier_coord(p1: f64, p2: f64, u: f64) -> f64 {
    let inv = 1.0 - u;
    3.0 * inv * inv * u * p1 + 3.0 * inv * u * u * p2 + u * u * u
}

#[inline]
fn cubic_bezier_deriv(p1: f64, p2: f64, u: f64) -> f64 {
    let inv = 1.0 - u;
    3.0 * inv * inv * p1 + 6.0 * inv * u * (p2 - p1) + 3.0 * u * u * (1.0 - p2)
}

fn sample_cubic_bezier(x1: f32, y1: f32, x2: f32, y2: f32, target_x: f32) -> f32 {
    if target_x <= 0.0 {
        return 0.0;
    }
    if target_x >= 1.0 {
        return 1.0;
    }
    let x1 = f64::from(x1.clamp(0.0, 1.0));
    let x2 = f64::from(x2.clamp(0.0, 1.0));
    let y1 = f64::from(y1);
    let y2 = f64::from(y2);
    let target = f64::from(target_x);

    let mut u = target;
    for _ in 0..6 {
        let err = cubic_bezier_coord(x1, x2, u) - target;
        if err.abs() < 1e-7 {
            return cubic_bezier_coord(y1, y2, u) as f32;
        }
        let deriv = cubic_bezier_deriv(x1, x2, u);
        if deriv.abs() < 1e-7 {
            break;
        }
        let next = u - err / deriv;
        if !(0.0..=1.0).contains(&next) {
            break;
        }
        u = next;
    }

    let mut lo = 0.0_f64;
    let mut hi = 1.0_f64;
    u = target;
    for _ in 0..24 {
        let x = cubic_bezier_coord(x1, x2, u);
        if (x - target).abs() < 1e-7 {
            break;
        }
        if x < target {
            lo = u;
        } else {
            hi = u;
        }
        u = 0.5 * (lo + hi);
    }
    cubic_bezier_coord(y1, y2, u) as f32
}

fn sample_spring(stiffness: f32, damping: f32, t: f32) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let (disp, _) = evaluate_analytical(
        1.0,
        f64::from(stiffness.max(1.0)),
        f64::from(damping.max(0.1)),
        -1.0,
        0.0,
        f64::from(t),
    );
    (1.0 + disp) as f32
}

/// Interpolates two finite scalars linearly at `t ∈ [0.0, 1.0]` (overshoot allowed).
#[inline]
pub fn lerp_f32(from: f32, to: f32, t: f32) -> f32 {
    from + (to - from) * t
}

/// Interpolates two RGBA colors channel-by-channel at `t ∈ [0.0, 1.0]`.
pub fn lerp_color(from: Color, to: Color, t: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    let ch = |a: u8, b: u8| -> u8 {
        (f32::from(a) + (f32::from(b) - f32::from(a)) * t)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    Color::rgba(
        ch(from.r, to.r),
        ch(from.g, to.g),
        ch(from.b, to.b),
        ch(from.a, to.a),
    )
}

fn decompose_orthogonal(tr: Transform) -> Option<(f32, f32, f32)> {
    let det = tr.a * tr.d - tr.b * tr.c;
    if det <= 1e-6 || (tr.a * tr.c + tr.b * tr.d).abs() > 1e-4 {
        return None;
    }
    let sx = tr.a.hypot(tr.b);
    let sy = tr.c.hypot(tr.d);
    if sx <= 1e-6 || sy <= 1e-6 {
        return None;
    }
    let angle = tr.b.atan2(tr.a);
    Some((sx, sy, angle))
}

/// Interpolates two 2D affine transforms smoothly across `t`.
///
/// Orthogonal translate/scale/rotate transforms decompose cleanly into shortest-arc angle,
/// scale, and translation so rotations never collapse scale mid-flight.
pub fn lerp_transform(from: Transform, to: Transform, t: f32) -> Transform {
    let e = lerp_f32(from.e, to.e, t);
    let f = lerp_f32(from.f, to.f, t);
    if let (Some((sx0, sy0, a0)), Some((sx1, sy1, a1))) =
        (decompose_orthogonal(from), decompose_orthogonal(to))
    {
        let mut da = a1 - a0;
        if da > std::f32::consts::PI {
            da -= std::f32::consts::TAU;
        } else if da < -std::f32::consts::PI {
            da += std::f32::consts::TAU;
        }
        let sx = lerp_f32(sx0, sx1, t);
        let sy = lerp_f32(sy0, sy1, t);
        let (sin, cos) = (a0 + da * t).sin_cos();
        return Transform {
            a: cos * sx,
            b: sin * sx,
            c: -sin * sy,
            d: cos * sy,
            e,
            f,
        };
    }
    Transform {
        a: lerp_f32(from.a, to.a, t),
        b: lerp_f32(from.b, to.b, t),
        c: lerp_f32(from.c, to.c, t),
        d: lerp_f32(from.d, to.d, t),
        e,
        f,
    }
}
