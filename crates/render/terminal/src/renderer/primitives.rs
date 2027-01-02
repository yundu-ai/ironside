use ironside_core::geometry::{Point, Rect, Transform};
use ironside_core::style::{Border, BorderStyle, Color, LinearGradient};

use crate::cell::CellRect;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct LogicalRect {
    pub(super) left: i64,
    pub(super) top: i64,
    pub(super) right: i64,
    pub(super) bottom: i64,
}

impl LogicalRect {
    pub(super) fn from_rect(rect: Rect<f32>) -> Option<Self> {
        let right_f = rect.x + rect.width;
        let bottom_f = rect.y + rect.height;
        if !rect.x.is_finite()
            || !rect.y.is_finite()
            || !rect.width.is_finite()
            || !rect.height.is_finite()
            || !right_f.is_finite()
            || !bottom_f.is_finite()
            || rect.width <= 0.0
            || rect.height <= 0.0
        {
            return None;
        }
        let left = rect.x.floor() as i64;
        let top = rect.y.floor() as i64;
        let right = right_f.floor() as i64;
        let bottom = bottom_f.floor() as i64;
        if left < right && top < bottom {
            Some(Self {
                left,
                top,
                right,
                bottom,
            })
        } else {
            None
        }
    }

    pub(super) fn intersect_cell_rect(self, clip: CellRect) -> Option<CellRect> {
        let clip_left = i64::try_from(clip.x).ok()?;
        let clip_top = i64::try_from(clip.y).ok()?;
        let clip_right = i64::try_from(clip.right()).ok()?;
        let clip_bottom = i64::try_from(clip.bottom()).ok()?;

        let left = self.left.max(clip_left);
        let top = self.top.max(clip_top);
        let right = self.right.min(clip_right);
        let bottom = self.bottom.min(clip_bottom);

        if left < right && top < bottom {
            Some(CellRect::new(
                left as usize,
                top as usize,
                (right - left) as usize,
                (bottom - top) as usize,
            ))
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct BorderGlyphs {
    pub(super) top_left: char,
    pub(super) top_right: char,
    pub(super) bottom_left: char,
    pub(super) bottom_right: char,
    pub(super) horizontal: char,
    pub(super) vertical: char,
}

impl BorderGlyphs {
    pub(super) fn for_border(border: Border, corner_radius: f32) -> Self {
        let rounded = corner_radius.is_finite() && corner_radius > 0.0;
        let thick = border.width.is_finite() && border.width >= 2.0;

        match border.style {
            BorderStyle::Rounded => Self {
                top_left: '╭',
                top_right: '╮',
                bottom_left: '╰',
                bottom_right: '╯',
                horizontal: '─',
                vertical: '│',
            },
            BorderStyle::Double => Self {
                top_left: '╔',
                top_right: '╗',
                bottom_left: '╚',
                bottom_right: '╝',
                horizontal: '═',
                vertical: '║',
            },
            BorderStyle::Thick => Self {
                top_left: '┏',
                top_right: '┓',
                bottom_left: '┗',
                bottom_right: '┛',
                horizontal: '━',
                vertical: '┃',
            },
            BorderStyle::Solid if rounded => Self {
                top_left: '╭',
                top_right: '╮',
                bottom_left: '╰',
                bottom_right: '╯',
                horizontal: '─',
                vertical: '│',
            },
            BorderStyle::Solid if thick => Self {
                top_left: '┏',
                top_right: '┓',
                bottom_left: '┗',
                bottom_right: '┛',
                horizontal: '━',
                vertical: '┃',
            },
            BorderStyle::Solid => Self {
                top_left: '┌',
                top_right: '┐',
                bottom_left: '└',
                bottom_right: '┘',
                horizontal: '─',
                vertical: '│',
            },
            BorderStyle::Dashed => Self {
                top_left: if rounded { '╭' } else { '┌' },
                top_right: if rounded { '╮' } else { '┐' },
                bottom_left: if rounded { '╰' } else { '└' },
                bottom_right: if rounded { '╯' } else { '┘' },
                horizontal: '┄',
                vertical: '┆',
            },
            BorderStyle::Dotted => Self {
                top_left: if rounded { '╭' } else { '┌' },
                top_right: if rounded { '╮' } else { '┐' },
                bottom_left: if rounded { '╰' } else { '└' },
                bottom_right: if rounded { '╯' } else { '┘' },
                horizontal: '┈',
                vertical: '┊',
            },
        }
    }
}

/// Samples a two-stop linear gradient at normalized cell coordinates `u, v in [0.0, 1.0]`.
///
/// Follows the CSS/Ironside `angle_deg` convention: `0°` bottom-to-top, `90°` left-to-right,
/// `180°` top-to-bottom.
pub(super) fn sample_linear_gradient(gradient: LinearGradient, u: f32, v: f32) -> Color {
    let angle = if gradient.angle_deg.is_finite() {
        gradient.angle_deg.to_radians()
    } else {
        std::f32::consts::FRAC_PI_2
    };
    let dx = angle.sin();
    let dy = -angle.cos();
    let t = (0.5 + (u - 0.5) * dx + (v - 0.5) * dy).clamp(0.0, 1.0);
    lerp_color(gradient.start, gradient.end, t)
}

fn lerp_color(a: Color, b: Color, t: f32) -> Color {
    let lerp_u8 = |x: u8, y: u8| -> u8 {
        let xf = f32::from(x);
        let yf = f32::from(y);
        (xf + (yf - xf) * t).round().clamp(0.0, 255.0) as u8
    };
    Color::rgba(
        lerp_u8(a.r, b.r),
        lerp_u8(a.g, b.g),
        lerp_u8(a.b, b.b),
        lerp_u8(a.a, b.a),
    )
}

pub(super) fn translate_rect(rect: Rect<f32>, transform: Option<Transform>) -> Rect<f32> {
    let Some(t) = transform else {
        return rect;
    };
    if !t.e.is_finite() || !t.f.is_finite() {
        return rect;
    }
    Rect::new(rect.x + t.e, rect.y + t.f, rect.width, rect.height)
}

pub(super) fn translate_point(point: Point<f32>, transform: Option<Transform>) -> Point<f32> {
    let Some(t) = transform else {
        return point;
    };
    if !t.e.is_finite() || !t.f.is_finite() {
        return point;
    }
    Point::new(point.x + t.e, point.y + t.f)
}

pub(super) fn apply_opacity(color: Color, opacity: f32) -> Color {
    if (opacity - 1.0).abs() <= f32::EPSILON {
        return color;
    }
    let scaled_a = (f32::from(color.a) * opacity.clamp(0.0, 1.0))
        .round()
        .clamp(0.0, 255.0) as u8;
    Color::rgba(color.r, color.g, color.b, scaled_a)
}

pub(super) fn sanitize_opacity(value: f32) -> f32 {
    if value.is_finite() {
        value.clamp(0.0, 1.0)
    } else {
        1.0
    }
}
