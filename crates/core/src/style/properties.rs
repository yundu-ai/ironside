use crate::geometry::{Insets, LogicalInsets, Transform};
use crate::text::TextAlign;

use super::color::Color;
use super::layout::{
    FlexAlign, FlexWrap, LayoutDirection, LayoutMode, MarginAuto, Overflow, Position,
};
use super::logical::{
    LogicalBorderSides, LogicalTextAlign, merge_logical_borders, merge_logical_insets,
    merge_text_align,
};
pub use super::visual::{
    Border, BorderSides, BorderStyle, BoxShadow, CornerRadii, LinearGradient, RadialGradient,
    StyleTransition, TransitionEasing,
};

#[derive(Debug, Clone, PartialEq, Default)]
pub struct Style {
    pub layout: Option<LayoutMode>,
    pub direction: Option<LayoutDirection>,
    pub position: Option<Position>,
    pub inset: Option<Insets<Option<f32>>>,
    pub inset_logical: Option<LogicalInsets<Option<f32>>>,
    pub width: Option<f32>,
    pub height: Option<f32>,
    /// Width as a CSS percentage (`0.0..=100.0`), mapped to `taffy::Dimension::percent(pct / 100.0)`.
    pub width_percent: Option<f32>,
    /// Height as a CSS percentage (`0.0..=100.0`), mapped to `taffy::Dimension::percent(pct / 100.0)`.
    pub height_percent: Option<f32>,
    pub min_width: Option<f32>,
    pub min_height: Option<f32>,
    pub min_width_percent: Option<f32>,
    pub min_height_percent: Option<f32>,
    pub max_width: Option<f32>,
    pub max_height: Option<f32>,
    pub max_width_percent: Option<f32>,
    pub max_height_percent: Option<f32>,
    pub aspect_ratio: Option<f32>,
    pub flex_wrap: Option<FlexWrap>,
    pub flex_grow: Option<f32>,
    pub flex_shrink: Option<f32>,
    pub flex_basis: Option<f32>,
    pub align_self: Option<FlexAlign>,
    pub z_index: Option<i32>,
    pub grid_column_span: Option<u16>,
    pub grid_row_span: Option<u16>,
    pub padding: Option<Insets<f32>>,
    pub padding_logical: Option<LogicalInsets<Option<f32>>>,
    pub padding_percent: Option<Insets<f32>>,
    pub margin: Option<Insets<f32>>,
    pub margin_logical: Option<LogicalInsets<Option<f32>>>,
    pub margin_percent: Option<Insets<f32>>,
    pub margin_auto: Option<MarginAuto>,
    pub overflow: Option<Overflow>,
    pub overflow_x: Option<Overflow>,
    pub overflow_y: Option<Overflow>,
    pub background_color: Option<Color>,
    pub background_gradient: Option<LinearGradient>,
    pub background_radial_gradient: Option<RadialGradient>,
    pub color: Option<Color>,
    pub font_family: Option<String>,
    pub font_size: Option<f32>,
    pub font_weight: Option<FontWeight>,
    pub text_modifiers: Option<TextModifiers>,
    pub line_height: Option<f32>,
    pub letter_spacing: Option<f32>,
    pub text_wrap: Option<TextWrap>,
    pub text_overflow: Option<TextOverflow>,
    pub text_align: Option<TextAlign>,
    pub text_align_logical: Option<LogicalTextAlign>,
    pub cursor: Option<CursorShape>,
    pub caret_shape: Option<CaretShape>,
    pub border: Option<Border>,
    pub border_sides: Option<BorderSides>,
    pub border_logical: Option<LogicalBorderSides>,
    pub corner_radius: Option<f32>,
    pub corner_radii: Option<CornerRadii>,
    pub box_shadow: Option<BoxShadow>,
    pub inset_shadow: Option<BoxShadow>,
    pub backdrop_blur: Option<f32>,
    pub opacity: Option<f32>,
    pub opacity_group: Option<bool>,
    pub transform: Option<Transform>,
    pub auto_flip_rtl: Option<bool>,
    pub transition: Option<StyleTransition>,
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
        let (text_align, text_align_logical) = merge_text_align(
            self.text_align,
            self.text_align_logical,
            source.text_align,
            source.text_align_logical,
        );
        Self {
            layout: source.layout.clone().or_else(|| self.layout.clone()),
            direction: source.direction.or(self.direction),
            position: source.position.or(self.position),
            inset: source.inset.or(self.inset),
            inset_logical: merge_logical_insets(
                self.inset.is_some(),
                source.inset.is_some(),
                self.inset_logical,
                source.inset_logical,
            ),
            width: source.width.or(self.width),
            height: source.height.or(self.height),
            width_percent: source.width_percent.or(self.width_percent),
            height_percent: source.height_percent.or(self.height_percent),
            min_width: source.min_width.or(self.min_width),
            min_height: source.min_height.or(self.min_height),
            min_width_percent: source.min_width_percent.or(self.min_width_percent),
            min_height_percent: source.min_height_percent.or(self.min_height_percent),
            max_width: source.max_width.or(self.max_width),
            max_height: source.max_height.or(self.max_height),
            max_width_percent: source.max_width_percent.or(self.max_width_percent),
            max_height_percent: source.max_height_percent.or(self.max_height_percent),
            aspect_ratio: source.aspect_ratio.or(self.aspect_ratio),
            flex_wrap: source.flex_wrap.or(self.flex_wrap),
            flex_grow: source.flex_grow.or(self.flex_grow),
            flex_shrink: source.flex_shrink.or(self.flex_shrink),
            flex_basis: source.flex_basis.or(self.flex_basis),
            align_self: source.align_self.or(self.align_self),
            z_index: source.z_index.or(self.z_index),
            grid_column_span: source.grid_column_span.or(self.grid_column_span),
            grid_row_span: source.grid_row_span.or(self.grid_row_span),
            padding: source.padding.or(self.padding),
            padding_logical: merge_logical_insets(
                self.padding.is_some(),
                source.padding.is_some(),
                self.padding_logical,
                source.padding_logical,
            ),
            padding_percent: source.padding_percent.or(self.padding_percent),
            margin: source.margin.or(self.margin),
            margin_logical: merge_logical_insets(
                self.margin.is_some(),
                source.margin.is_some(),
                self.margin_logical,
                source.margin_logical,
            ),
            margin_percent: source.margin_percent.or(self.margin_percent),
            margin_auto: source.margin_auto.or(self.margin_auto),
            overflow: source.overflow.or(self.overflow),
            overflow_x: source.overflow_x.or(self.overflow_x),
            overflow_y: source.overflow_y.or(self.overflow_y),
            background_color: source.background_color.or(self.background_color),
            background_gradient: source.background_gradient.or(self.background_gradient),
            background_radial_gradient: source
                .background_radial_gradient
                .or(self.background_radial_gradient),
            color: source.color.or(self.color),
            font_family: source
                .font_family
                .clone()
                .or_else(|| self.font_family.clone()),
            font_size: source.font_size.or(self.font_size),
            font_weight: source.font_weight.or(self.font_weight),
            text_modifiers: match (self.text_modifiers, source.text_modifiers) {
                (Some(a), Some(b)) => Some(a.union(b)),
                (None, Some(b)) => Some(b),
                (Some(a), None) => Some(a),
                (None, None) => None,
            },
            line_height: source.line_height.or(self.line_height),
            letter_spacing: source.letter_spacing.or(self.letter_spacing),
            text_wrap: source.text_wrap.or(self.text_wrap),
            text_overflow: source.text_overflow.or(self.text_overflow),
            text_align,
            text_align_logical,
            cursor: source.cursor.or(self.cursor),
            caret_shape: source.caret_shape.or(self.caret_shape),
            border: source.border.or(self.border),
            border_sides: source.border_sides.or(self.border_sides),
            border_logical: merge_logical_borders(
                source.border_sides.is_some(),
                self.border_logical,
                source.border_logical,
            ),
            corner_radius: source.corner_radius.or(self.corner_radius),
            corner_radii: source.corner_radii.or(self.corner_radii),
            box_shadow: source.box_shadow.or(self.box_shadow),
            inset_shadow: source.inset_shadow.or(self.inset_shadow),
            backdrop_blur: source.backdrop_blur.or(self.backdrop_blur),
            opacity: source.opacity.or(self.opacity),
            opacity_group: source.opacity_group.or(self.opacity_group),
            transform: source.transform.or(self.transform),
            auto_flip_rtl: source.auto_flip_rtl.or(self.auto_flip_rtl),
            transition: source.transition.or(self.transition),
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

    /// Resolves effective horizontal overflow, falling back to `overflow` and then `Visible`.
    pub fn effective_overflow_x(&self) -> Overflow {
        self.overflow_x.or(self.overflow).unwrap_or_default()
    }

    /// Resolves effective vertical overflow, falling back to `overflow` and then `Visible`.
    pub fn effective_overflow_y(&self) -> Overflow {
        self.overflow_y.or(self.overflow).unwrap_or_default()
    }

    /// Returns `true` when soft line-wrapping is explicitly disabled (`white-space: nowrap`).
    pub fn is_nowrap(&self) -> bool {
        self.text_wrap == Some(TextWrap::NoWrap)
    }

    /// Returns `true` when text must measure and paint as a single unwrapped line (`nowrap` or `ellipsis`).
    pub fn is_single_line_text(&self) -> bool {
        self.is_nowrap() || self.text_overflow == Some(TextOverflow::Ellipsis)
    }
}

/// Controls soft line-wrapping behavior for text nodes (W3C CSS Text 4 `text-wrap` / `white-space: nowrap`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextWrap {
    /// Allows soft wrapping when constrained by available width.
    #[default]
    Wrap,
    /// Disables soft wrapping; text measures at its intrinsic single-line width.
    NoWrap,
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

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
pub enum CaretShape {
    #[default]
    Bar,
    Block,
    Underline,
}

/// Typographic style modifiers rendered as SGR attributes in terminal backends and font styles in GPU backends.
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, Default, serde::Serialize, serde::Deserialize,
)]
pub struct TextModifiers {
    pub bold: bool,
    pub dim: bool,
    pub italic: bool,
    pub underline: bool,
    pub strikethrough: bool,
    pub reverse: bool,
}

impl TextModifiers {
    pub const NONE: Self = Self {
        bold: false,
        dim: false,
        italic: false,
        underline: false,
        strikethrough: false,
        reverse: false,
    };
    pub const BOLD: Self = Self {
        bold: true,
        ..Self::NONE
    };
    pub const DIM: Self = Self {
        dim: true,
        ..Self::NONE
    };
    pub const ITALIC: Self = Self {
        italic: true,
        ..Self::NONE
    };
    pub const UNDERLINE: Self = Self {
        underline: true,
        ..Self::NONE
    };
    pub const STRIKETHROUGH: Self = Self {
        strikethrough: true,
        ..Self::NONE
    };
    pub const REVERSE: Self = Self {
        reverse: true,
        ..Self::NONE
    };

    pub const fn is_empty(self) -> bool {
        !self.bold
            && !self.dim
            && !self.italic
            && !self.underline
            && !self.strikethrough
            && !self.reverse
    }

    pub const fn union(self, other: Self) -> Self {
        Self {
            bold: self.bold || other.bold,
            dim: self.dim || other.dim,
            italic: self.italic || other.italic,
            underline: self.underline || other.underline,
            strikethrough: self.strikethrough || other.strikethrough,
            reverse: self.reverse || other.reverse,
        }
    }

    pub const fn from_font_weight(weight: FontWeight) -> Self {
        match weight {
            FontWeight::Thin | FontWeight::ExtraLight | FontWeight::Light => Self::DIM,
            FontWeight::Normal | FontWeight::Medium => Self::NONE,
            FontWeight::SemiBold | FontWeight::Bold | FontWeight::ExtraBold | FontWeight::Black => {
                Self::BOLD
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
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
