use crate::geometry::{Insets, Transform};

use super::color::Color;
use super::layout::{LayoutMode, Overflow, Position};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Style {
    pub layout: Option<LayoutMode>,
    pub position: Option<Position>,
    pub inset: Option<Insets<Option<f32>>>,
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
    pub background_color: Option<Color>,
    pub background_gradient: Option<LinearGradient>,
    pub color: Option<Color>,
    pub font_family: Option<String>,
    pub font_size: Option<f32>,
    pub font_weight: Option<FontWeight>,
    pub line_height: Option<f32>,
    pub letter_spacing: Option<f32>,
    pub text_overflow: Option<TextOverflow>,
    pub cursor: Option<CursorShape>,
    pub border: Option<Border>,
    pub border_sides: Option<BorderSides>,
    pub corner_radius: Option<f32>,
    pub corner_radii: Option<CornerRadii>,
    pub box_shadow: Option<BoxShadow>,
    pub opacity: Option<f32>,
    pub transform: Option<Transform>,
    pub states: Option<Box<StateStyle>>,
}

impl Style {
    pub fn empty() -> Self {
        Self::default()
    }

    /// Merges two styles where `source` overrides any field set on `self`.
    pub fn merge(&self, source: &Self) -> Self {
        let states = match (&self.states, &source.states) {
            (Some(base), Some(over)) => Some(Box::new(base.merge(over))),
            (None, Some(over)) => Some(over.clone()),
            (Some(base), None) => Some(base.clone()),
            (None, None) => None,
        };
        Self {
            layout: source.layout.clone().or_else(|| self.layout.clone()),
            position: source.position.or(self.position),
            inset: source.inset.or(self.inset),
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
            background_gradient: source.background_gradient.or(self.background_gradient),
            color: source.color.or(self.color),
            font_family: source
                .font_family
                .clone()
                .or_else(|| self.font_family.clone()),
            font_size: source.font_size.or(self.font_size),
            font_weight: source.font_weight.or(self.font_weight),
            line_height: source.line_height.or(self.line_height),
            letter_spacing: source.letter_spacing.or(self.letter_spacing),
            text_overflow: source.text_overflow.or(self.text_overflow),
            cursor: source.cursor.or(self.cursor),
            border: source.border.or(self.border),
            border_sides: source.border_sides.or(self.border_sides),
            corner_radius: source.corner_radius.or(self.corner_radius),
            corner_radii: source.corner_radii.or(self.corner_radii),
            box_shadow: source.box_shadow.or(self.box_shadow),
            opacity: source.opacity.or(self.opacity),
            transform: source.transform.or(self.transform),
            states,
        }
    }

    /// Resolves effective style by overlaying active `StateStyle` overrides in specificity order
    /// (`hovered` -> `focused` -> `pressed` -> `disabled`).
    pub fn resolve_for_state(&self, state: WidgetInteractionState) -> Self {
        let Some(states) = self.states.as_deref() else {
            return self.clone();
        };
        let mut resolved = self.clone();
        if state.hovered {
            resolved = resolved.merge(&states.hovered);
        }
        if state.focused {
            resolved = resolved.merge(&states.focused);
        }
        if state.pressed {
            resolved = resolved.merge(&states.pressed);
        }
        if state.disabled {
            resolved = resolved.merge(&states.disabled);
        }
        resolved
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextOverflow {
    #[default]
    Clip,
    Ellipsis,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CursorShape {
    #[default]
    Default,
    Pointer,
    Text,
    ColResize,
    RowResize,
    NotAllowed,
    Grab,
    Grabbing,
}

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

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Border {
    pub width: f32,
    pub color: Color,
    pub style: BorderStyle,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BorderStyle {
    Solid,
    Dashed,
    Dotted,
}

/// Independent per-side border definitions (`top`, `right`, `bottom`, `left`).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct BorderSides {
    pub top: Option<Border>,
    pub right: Option<Border>,
    pub bottom: Option<Border>,
    pub left: Option<Border>,
}

/// Independent per-corner radii in logical pixels.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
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
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BoxShadow {
    pub offset_x: f32,
    pub offset_y: f32,
    pub blur_radius: f32,
    pub spread_radius: f32,
    pub color: Color,
}

/// Two-stop linear background gradient (`angle_deg`: 0 = bottom-to-top, 90 = left-to-right, 180 = top-to-bottom).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LinearGradient {
    pub angle_deg: f32,
    pub start: Color,
    pub end: Color,
}

/// Runtime interaction flags driving [`StateStyle`] resolution during scene construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct WidgetInteractionState {
    pub hovered: bool,
    pub pressed: bool,
    pub focused: bool,
    pub disabled: bool,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct StateStyle {
    pub hovered: Style,
    pub pressed: Style,
    pub disabled: Style,
    pub focused: Style,
}

impl StateStyle {
    pub fn merge(&self, source: &Self) -> Self {
        Self {
            hovered: self.hovered.merge(&source.hovered),
            pressed: self.pressed.merge(&source.pressed),
            disabled: self.disabled.merge(&source.disabled),
            focused: self.focused.merge(&source.focused),
        }
    }
}
