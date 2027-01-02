//! Visual border, corner radii, shadow, gradient, and transition value types.

use serde::{Deserialize, Serialize};

use super::color::Color;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Border {
    pub width: f32,
    pub color: Color,
    pub style: BorderStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum BorderStyle {
    Solid,
    Dashed,
    Dotted,
    Rounded,
    Double,
    Thick,
}

/// Independent per-side border definitions (`top`, `right`, `bottom`, `left`).
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct BorderSides {
    pub top: Option<Border>,
    pub right: Option<Border>,
    pub bottom: Option<Border>,
    pub left: Option<Border>,
}

/// Independent per-corner radii in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct CornerRadii {
    pub top_left: f32,
    pub top_right: f32,
    pub bottom_right: f32,
    pub bottom_left: f32,
}

impl CornerRadii {
    pub const fn uniform(r: f32) -> Self {
        Self {
            top_left: r,
            top_right: r,
            bottom_right: r,
            bottom_left: r,
        }
    }

    pub fn max_radius(self) -> f32 {
        self.top_left
            .max(self.top_right)
            .max(self.bottom_right)
            .max(self.bottom_left)
    }
}

/// Drop shadow specification for elevated containers and overlays.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoxShadow {
    pub offset_x: f32,
    pub offset_y: f32,
    pub blur_radius: f32,
    pub spread_radius: f32,
    pub color: Color,
}

/// Two-stop linear background gradient (`angle_deg`: 0 = bottom-to-top, 90 = left-to-right, 180 = top-to-bottom).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LinearGradient {
    pub angle_deg: f32,
    pub start: Color,
    pub end: Color,
}

/// Two-stop radial background gradient with `center` in normalized `[0.0, 1.0]` UV coordinates.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RadialGradient {
    pub center: (f32, f32),
    pub start: Color,
    pub end: Color,
}

impl RadialGradient {
    pub const fn new(center: (f32, f32), start: Color, end: Color) -> Self {
        Self { center, start, end }
    }

    pub const fn centered(start: Color, end: Color) -> Self {
        Self {
            center: (0.5, 0.5),
            start,
            end,
        }
    }
}

impl Default for RadialGradient {
    fn default() -> Self {
        Self::centered(Color::white(), Color::black())
    }
}

/// Declarative easing function attached to [`StyleTransition`].
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum TransitionEasing {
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

/// Declarative style transition hint interpolated by the engine's `TransitionManager`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct StyleTransition {
    pub duration_ms: u32,
    pub easing: TransitionEasing,
}

impl StyleTransition {
    pub const fn new(duration_ms: u32, easing: TransitionEasing) -> Self {
        Self {
            duration_ms,
            easing,
        }
    }
}
