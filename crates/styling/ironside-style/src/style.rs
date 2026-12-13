use ironside_geometry::{Insets, Transform};

use crate::color::Color;
use crate::layout::{LayoutMode, Overflow};

/// Typed layout and visual style properties attached to a `Widget`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Style {
    // Layout properties
    pub layout: Option<LayoutMode>,
    pub width: Option<f32>,
    pub height: Option<f32>,
    pub min_width: Option<f32>,
    pub min_height: Option<f32>,
    pub max_width: Option<f32>,
    pub max_height: Option<f32>,
    pub flex_grow: Option<f32>,
    pub flex_shrink: Option<f32>,
    pub padding: Option<Insets<f32>>,
    pub margin: Option<Insets<f32>>,
    pub overflow: Option<Overflow>,

    // Visual properties
    pub background_color: Option<Color>,
    pub color: Option<Color>,
    pub font_size: Option<f32>,
    pub font_weight: Option<FontWeight>,
    pub border: Option<Border>,
    pub corner_radius: Option<f32>,
    pub opacity: Option<f32>,
    pub transform: Option<Transform>,
}

impl Style {
    /// Creates an empty style with all fields set to `None`.
    pub fn empty() -> Self {
        Self::default()
    }

    /// Merges two styles where `source` overrides any field set on `self`.
    pub fn merge(&self, source: &Self) -> Self {
        Self {
            layout: source.layout.clone().or_else(|| self.layout.clone()),
            width: source.width.or(self.width),
            height: source.height.or(self.height),
            min_width: source.min_width.or(self.min_width),
            min_height: source.min_height.or(self.min_height),
            max_width: source.max_width.or(self.max_width),
            max_height: source.max_height.or(self.max_height),
            flex_grow: source.flex_grow.or(self.flex_grow),
            flex_shrink: source.flex_shrink.or(self.flex_shrink),
            padding: source.padding.or(self.padding),
            margin: source.margin.or(self.margin),
            overflow: source.overflow.or(self.overflow),
            background_color: source.background_color.or(self.background_color),
            color: source.color.or(self.color),
            font_size: source.font_size.or(self.font_size),
            font_weight: source.font_weight.or(self.font_weight),
            border: source.border.or(self.border),
            corner_radius: source.corner_radius.or(self.corner_radius),
            opacity: source.opacity.or(self.opacity),
            transform: source.transform.or(self.transform),
        }
    }
}

/// Font weight.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FontWeight {
    Thin,
    ExtraLight,
    Light,
    Normal,
    Medium,
    SemiBold,
    Bold,
    ExtraBold,
    Black,
}

/// Border specification.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Border {
    pub width: f32,
    pub color: Color,
    pub style: BorderStyle,
}

/// Border line style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BorderStyle {
    Solid,
    Dashed,
    Dotted,
}

/// Interaction-state style overrides.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct StateStyle {
    pub hovered: Style,
    pub pressed: Style,
    pub disabled: Style,
    pub focused: Style,
}
