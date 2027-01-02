//! Zero-overhead fluent builder methods for [`Style`].

use crate::geometry::{Insets, Transform};
use crate::text::TextAlign;

use super::color::Color;
use super::layout::{
    FlexAlign, FlexDirection, FlexLayout, FlexWrap, GridLayout, LayoutDirection, LayoutMode,
    MarginAuto, Overflow, Position, StackLayout,
};
use super::properties::{
    Border, BorderSides, BorderStyle, BoxShadow, CaretShape, CornerRadii, CursorShape, FontWeight,
    LinearGradient, RadialGradient, StateStyle, Style, StyleTransition, TextModifiers,
    TextOverflow, TextWrap, TransitionEasing,
};

impl Style {
    /// Creates a new empty [`Style`] builder (alias for [`Style::empty`]).
    pub fn new() -> Self {
        Self::default()
    }

    // ---- Layout ----

    pub fn layout(mut self, layout: LayoutMode) -> Self {
        self.layout = Some(layout);
        self
    }

    pub fn flex_row(self) -> Self {
        self.flex_direction(FlexDirection::Row)
    }

    pub fn flex_col(self) -> Self {
        self.flex_direction(FlexDirection::Column)
    }

    pub fn stack(mut self) -> Self {
        self.layout = Some(LayoutMode::Stack(StackLayout::default()));
        self
    }

    pub fn grid(mut self, grid: GridLayout) -> Self {
        self.layout = Some(LayoutMode::Grid(grid));
        self
    }

    pub fn flex_direction(mut self, direction: FlexDirection) -> Self {
        match &mut self.layout {
            Some(LayoutMode::Flex(flex)) => flex.direction = direction,
            _ => {
                self.layout = Some(LayoutMode::Flex(FlexLayout {
                    direction,
                    ..FlexLayout::default()
                }));
            }
        }
        self
    }

    pub fn main_align(mut self, align: FlexAlign) -> Self {
        match &mut self.layout {
            Some(LayoutMode::Flex(flex)) => flex.main_align = align,
            _ => {
                self.layout = Some(LayoutMode::Flex(FlexLayout {
                    main_align: align,
                    ..FlexLayout::default()
                }));
            }
        }
        self
    }

    pub fn cross_align(mut self, align: FlexAlign) -> Self {
        match &mut self.layout {
            Some(LayoutMode::Flex(flex)) => flex.cross_align = align,
            _ => {
                self.layout = Some(LayoutMode::Flex(FlexLayout {
                    cross_align: align,
                    ..FlexLayout::default()
                }));
            }
        }
        self
    }

    pub fn gap(mut self, gap: f32) -> Self {
        match &mut self.layout {
            Some(LayoutMode::Flex(flex)) => flex.gap = gap,
            Some(LayoutMode::Grid(grid)) => {
                grid.row_gap = gap;
                grid.column_gap = gap;
            }
            _ => {
                self.layout = Some(LayoutMode::Flex(FlexLayout {
                    gap,
                    ..FlexLayout::default()
                }));
            }
        }
        self
    }

    pub fn direction(mut self, direction: LayoutDirection) -> Self {
        self.direction = Some(direction);
        self
    }

    pub fn position(mut self, position: Position) -> Self {
        self.position = Some(position);
        self
    }

    pub fn inset(mut self, inset: Insets<Option<f32>>) -> Self {
        self.inset = Some(inset);
        self
    }

    // ---- Sizing ----

    pub fn width(mut self, width: f32) -> Self {
        self.width = Some(width);
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height);
        self
    }

    pub fn size(mut self, width: f32, height: f32) -> Self {
        self.width = Some(width);
        self.height = Some(height);
        self
    }

    pub fn width_percent(mut self, pct: f32) -> Self {
        self.width_percent = Some(pct);
        self
    }

    pub fn height_percent(mut self, pct: f32) -> Self {
        self.height_percent = Some(pct);
        self
    }

    pub fn min_width(mut self, v: f32) -> Self {
        self.min_width = Some(v);
        self
    }

    pub fn min_height(mut self, v: f32) -> Self {
        self.min_height = Some(v);
        self
    }

    pub fn max_width(mut self, v: f32) -> Self {
        self.max_width = Some(v);
        self
    }

    pub fn max_height(mut self, v: f32) -> Self {
        self.max_height = Some(v);
        self
    }

    pub fn aspect_ratio(mut self, ratio: f32) -> Self {
        self.aspect_ratio = Some(ratio);
        self
    }

    pub fn flex_wrap(mut self, wrap: FlexWrap) -> Self {
        self.flex_wrap = Some(wrap);
        self
    }

    pub fn flex_grow(mut self, grow: f32) -> Self {
        self.flex_grow = Some(grow);
        self
    }

    pub fn flex_shrink(mut self, shrink: f32) -> Self {
        self.flex_shrink = Some(shrink);
        self
    }

    pub fn flex_basis(mut self, basis: f32) -> Self {
        self.flex_basis = Some(basis);
        self
    }

    pub fn align_self(mut self, align: FlexAlign) -> Self {
        self.align_self = Some(align);
        self
    }

    pub fn z_index(mut self, z: i32) -> Self {
        self.z_index = Some(z);
        self
    }

    // ---- Spacing ----

    pub fn padding(mut self, insets: Insets<f32>) -> Self {
        self.padding = Some(insets);
        self
    }

    pub fn padding_all(mut self, v: f32) -> Self {
        self.padding = Some(Insets::all(v));
        self
    }

    pub fn padding_xy(mut self, x: f32, y: f32) -> Self {
        self.padding = Some(Insets::new(y, x, y, x));
        self
    }

    pub fn margin(mut self, insets: Insets<f32>) -> Self {
        self.margin = Some(insets);
        self
    }

    pub fn margin_all(mut self, v: f32) -> Self {
        self.margin = Some(Insets::all(v));
        self
    }

    pub fn margin_xy(mut self, x: f32, y: f32) -> Self {
        self.margin = Some(Insets::new(y, x, y, x));
        self
    }

    pub fn margin_auto(mut self, auto: MarginAuto) -> Self {
        self.margin_auto = Some(auto);
        self
    }

    // ---- Overflow ----

    pub fn overflow(mut self, overflow: Overflow) -> Self {
        self.overflow = Some(overflow);
        self
    }

    pub fn overflow_x(mut self, overflow: Overflow) -> Self {
        self.overflow_x = Some(overflow);
        self
    }

    pub fn overflow_y(mut self, overflow: Overflow) -> Self {
        self.overflow_y = Some(overflow);
        self
    }

    // ---- Colors & Visuals ----

    pub fn bg(mut self, color: Color) -> Self {
        self.background_color = Some(color);
        self
    }

    pub fn bg_gradient(mut self, gradient: LinearGradient) -> Self {
        self.background_gradient = Some(gradient);
        self
    }

    pub fn bg_radial_gradient(mut self, gradient: RadialGradient) -> Self {
        self.background_radial_gradient = Some(gradient);
        self
    }

    pub fn color(mut self, color: Color) -> Self {
        self.color = Some(color);
        self
    }

    pub fn border(mut self, width: f32, color: Color) -> Self {
        self.border = Some(Border {
            width,
            color,
            style: BorderStyle::Solid,
        });
        self
    }

    pub fn border_styled(mut self, border: Border) -> Self {
        self.border = Some(border);
        self
    }

    pub fn border_sides(mut self, sides: BorderSides) -> Self {
        self.border_sides = Some(sides);
        self
    }

    pub fn radius(mut self, radius: f32) -> Self {
        self.corner_radius = Some(radius);
        self
    }

    pub fn corner_radii(mut self, radii: CornerRadii) -> Self {
        self.corner_radii = Some(radii);
        self
    }

    pub fn shadow(mut self, shadow: BoxShadow) -> Self {
        self.box_shadow = Some(shadow);
        self
    }

    pub fn inset_shadow(mut self, shadow: BoxShadow) -> Self {
        self.inset_shadow = Some(shadow);
        self
    }

    pub fn backdrop_blur(mut self, radius: f32) -> Self {
        self.backdrop_blur = Some(radius);
        self
    }

    pub fn opacity(mut self, opacity: f32) -> Self {
        self.opacity = Some(opacity);
        self
    }

    pub fn opacity_group(mut self, isolated: bool) -> Self {
        self.opacity_group = Some(isolated);
        self
    }

    pub fn transform(mut self, transform: Transform) -> Self {
        self.transform = Some(transform);
        self
    }

    pub fn transition(mut self, duration_ms: u32, easing: TransitionEasing) -> Self {
        self.transition = Some(StyleTransition::new(duration_ms, easing));
        self
    }

    // ---- Typography & Cursor ----

    pub fn font_family(mut self, family: impl Into<String>) -> Self {
        self.font_family = Some(family.into());
        self
    }

    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = Some(size);
        self
    }

    pub fn font_weight(mut self, weight: FontWeight) -> Self {
        self.font_weight = Some(weight);
        self
    }

    pub fn bold(self) -> Self {
        self.font_weight(FontWeight::Bold)
    }

    pub fn text_modifiers(mut self, modifiers: TextModifiers) -> Self {
        self.text_modifiers = Some(modifiers);
        self
    }

    pub fn line_height(mut self, line_height: f32) -> Self {
        self.line_height = Some(line_height);
        self
    }

    pub fn letter_spacing(mut self, spacing: f32) -> Self {
        self.letter_spacing = Some(spacing);
        self
    }

    pub fn text_wrap(mut self, wrap: TextWrap) -> Self {
        self.text_wrap = Some(wrap);
        self
    }

    pub fn nowrap(self) -> Self {
        self.text_wrap(TextWrap::NoWrap)
    }

    pub fn text_overflow(mut self, overflow: TextOverflow) -> Self {
        self.text_overflow = Some(overflow);
        self
    }

    pub fn text_align(mut self, align: TextAlign) -> Self {
        self.text_align = Some(align);
        self.text_align_logical = None;
        self
    }

    pub fn cursor(mut self, cursor: CursorShape) -> Self {
        self.cursor = Some(cursor);
        self
    }

    pub fn caret_shape(mut self, shape: CaretShape) -> Self {
        self.caret_shape = Some(shape);
        self
    }

    // ---- Interaction State Styles ----

    pub fn states(mut self, states: StateStyle) -> Self {
        self.states = Some(Box::new(states));
        self
    }

    pub fn on_hover(mut self, hover: Style) -> Self {
        let states = self.states.get_or_insert_with(Default::default);
        states.hovered = states.hovered.merge(&hover);
        self
    }

    pub fn on_press(mut self, pressed: Style) -> Self {
        let states = self.states.get_or_insert_with(Default::default);
        states.pressed = states.pressed.merge(&pressed);
        self
    }

    pub fn on_focus(mut self, focused: Style) -> Self {
        let states = self.states.get_or_insert_with(Default::default);
        states.focused = states.focused.merge(&focused);
        self
    }

    pub fn on_disabled(mut self, disabled: Style) -> Self {
        let states = self.states.get_or_insert_with(Default::default);
        states.disabled = states.disabled.merge(&disabled);
        self
    }
}
