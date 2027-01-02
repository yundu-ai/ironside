//! Zero-macro fluent declarative style and theme-token modifiers directly on [`WidgetNode`]
//! (ADR-0038 §1).
//!
//! Compiles with zero wrapper overhead into the exact same [`WidgetNode`] and [`Style`] types
//! produced by manual builders or the `ui!` macro.

use ironside_core::component::{Event, EventPropagation, WidgetNode, WidgetSemantics};
use ironside_core::geometry::{Insets, Transform};
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{
    Border, BorderSides, BorderStyle, BoxShadow, Color, CornerRadii, CursorShape, FlexAlign,
    FlexDirection, FlexWrap, FontWeight, GridTrack, LayoutDirection, LinearGradient, MarginAuto,
    Overflow, Position, RadialGradient, StackAlign, Style, StyleTransition, TextModifiers,
    TextOverflow, TextWrap, TransitionEasing,
};
use ironside_core::text::TextAlign;
use ironside_reactivity::unscoped;

use crate::controls::Button;
use crate::ergonomics::{Interactive, on_click, on_event};
use crate::theme::current_theme_tokens;

use super::{semantics_ops, style_ops};

fn theme_tokens() -> crate::theme::ThemeTokens {
    // Detach lazy initialization of the thread-local theme signal from any transient build Scope
    // while keeping reactive observer dependency tracking fully active.
    unscoped(current_theme_tokens)
}

/// Builds a styled plain-text [`WidgetNode`] ready for fluent chaining.
pub fn text(content: impl Into<String>) -> WidgetNode {
    WidgetNode::text(content)
}

/// Builds a primary theme-tokenized clickable button [`WidgetNode`].
pub fn primary_button(label: impl Into<String>, handler: impl Fn() + 'static) -> WidgetNode {
    let tokens = theme_tokens();
    WidgetNode::component(Button::primary(label).on_click(handler))
        .bg(tokens.accent_primary)
        .text_color(tokens.text_on_accent)
        .px(14.0)
        .py(8.0)
        .rounded(8.0)
        .cursor_pointer()
}

macro_rules! style_field_methods {
    ($( $name:ident ($arg:ident : $ty:ty) => $field:ident ; )*) => {
        $(
            fn $name(self, $arg: $ty) -> Self {
                self.mutate_style(|s| s.$field = Some($arg))
            }
        )*
    };
}

macro_rules! style_const_methods {
    ($( $name:ident => $field:ident = $val:expr ; )*) => {
        $(
            fn $name(self) -> Self {
                self.mutate_style(|s| s.$field = Some($val))
            }
        )*
    };
}

macro_rules! style_op_methods {
    ($( $name:ident ($arg:ident : $ty:ty) => $op:path ; )*) => {
        $(
            fn $name(self, $arg: $ty) -> Self {
                self.mutate_style(|s| $op(s, $arg))
            }
        )*
    };
}

/// Zero-macro fluent style, layout, spacing, typography, visual, theme-token, interaction, and
/// semantic extension trait implemented directly on [`WidgetNode`].
pub trait StyledNode: Sized {
    /// Merges a complete [`Style`] patch on top of this node's existing inline style.
    fn style_with(self, patch: Style) -> Self;

    /// Mutates this node's inline [`Style`] in place so sibling fields in composite structs
    /// (`FlexLayout`, `GridLayout`, `Insets`, `Border`, `StateStyle`) are preserved across chains.
    fn mutate_style(self, f: impl FnOnce(&mut Style)) -> Self;

    // ---- Layout & alignment ----

    fn flex_row(self) -> Self {
        self.mutate_style(|s| style_ops::set_flex_direction(s, FlexDirection::Row))
    }

    fn flex_col(self) -> Self {
        self.mutate_style(|s| style_ops::set_flex_direction(s, FlexDirection::Column))
    }

    fn justify_start(self) -> Self {
        self.justify(FlexAlign::Start)
    }

    fn justify_between(self) -> Self {
        self.justify(FlexAlign::SpaceBetween)
    }

    fn justify_around(self) -> Self {
        self.justify(FlexAlign::SpaceAround)
    }

    fn justify_evenly(self) -> Self {
        self.justify(FlexAlign::SpaceEvenly)
    }

    fn justify_center(self) -> Self {
        self.justify(FlexAlign::Center)
    }

    fn justify_end(self) -> Self {
        self.justify(FlexAlign::End)
    }

    fn items_center(self) -> Self {
        self.items(FlexAlign::Center)
    }

    fn items_start(self) -> Self {
        self.items(FlexAlign::Start)
    }

    fn items_end(self) -> Self {
        self.items(FlexAlign::End)
    }

    fn items_stretch(self) -> Self {
        self.items(FlexAlign::Stretch)
    }

    fn grid_cols(self, cols: usize) -> Self {
        self.mutate_style(|s| style_ops::set_grid_columns(s, vec![GridTrack::Fr(1.0); cols]))
    }

    fn grid_tracks(self, columns: impl IntoIterator<Item = GridTrack>) -> Self {
        let cols: Vec<GridTrack> = columns.into_iter().collect();
        self.mutate_style(|s| style_ops::set_grid_columns(s, cols))
    }

    fn stack(self) -> Self {
        self.mutate_style(|s| style_ops::set_stack(s, None))
    }

    fn stack_align(self, align: StackAlign) -> Self {
        self.mutate_style(|s| style_ops::set_stack(s, Some(align)))
    }

    // ---- Sizing, spacing, positioning, visuals & typography ----

    style_field_methods! {
        flex_wrap_mode(wrap: FlexWrap) => flex_wrap;
        self_align(align: FlexAlign) => align_self;
        grow(factor: f32) => flex_grow;
        shrink(factor: f32) => flex_shrink;
        basis(basis: f32) => flex_basis;
        grid_col_span(span: u16) => grid_column_span;
        grid_row_span(span: u16) => grid_row_span;
        direction(dir: LayoutDirection) => direction;
        w(width: f32) => width;
        h(height: f32) => height;
        w_pct(pct: f32) => width_percent;
        h_pct(pct: f32) => height_percent;
        min_w(min_width: f32) => min_width;
        min_h(min_height: f32) => min_height;
        max_w(max_width: f32) => max_width;
        max_h(max_height: f32) => max_height;
        aspect_ratio(ratio: f32) => aspect_ratio;
        m_auto(auto: MarginAuto) => margin_auto;
        z(z_index: i32) => z_index;
        overflow(overflow: Overflow) => overflow;
        overflow_x(overflow: Overflow) => overflow_x;
        overflow_y(overflow: Overflow) => overflow_y;
        bg(color: Color) => background_color;
        gradient(gradient: LinearGradient) => background_gradient;
        radial_gradient(gradient: RadialGradient) => background_radial_gradient;
        color(color: Color) => color;
        text_color(color: Color) => color;
        rounded(radius: f32) => corner_radius;
        rounded_corners(radii: CornerRadii) => corner_radii;
        shadow(shadow: BoxShadow) => box_shadow;
        inset_shadow(shadow: BoxShadow) => inset_shadow;
        opacity(opacity: f32) => opacity;
        transform(transform: Transform) => transform;
        backdrop_blur(radius: f32) => backdrop_blur;
        cursor(cursor: CursorShape) => cursor;
        text_size(size: f32) => font_size;
        font_size(size: f32) => font_size;
        font_weight(weight: FontWeight) => font_weight;
        line_height(line_height: f32) => line_height;
        letter_spacing(spacing: f32) => letter_spacing;
        text_wrap(wrap: TextWrap) => text_wrap;
        text_overflow(overflow: TextOverflow) => text_overflow;
        transition_spec(transition: StyleTransition) => transition;
    }

    style_const_methods! {
        flex_wrap => flex_wrap = FlexWrap::Wrap;
        w_full => width_percent = 100.0;
        h_full => height_percent = 100.0;
        mx_auto => margin_auto = MarginAuto::horizontal();
        relative => position = Position::Relative;
        absolute => position = Position::Absolute;
        overflow_hidden => overflow = Overflow::Clip;
        scroll_y => overflow_y = Overflow::Scroll;
        scroll_x => overflow_x = Overflow::Scroll;
        cursor_pointer => cursor = CursorShape::Pointer;
        bold => font_weight = FontWeight::Bold;
        semibold => font_weight = FontWeight::SemiBold;
        medium => font_weight = FontWeight::Medium;
    }

    style_op_methods! {
        justify(align: FlexAlign) => style_ops::set_flex_main_align;
        items(align: FlexAlign) => style_ops::set_flex_cross_align;
        gap(gap: f32) => style_ops::set_gap;
        row_gap(gap: f32) => style_ops::set_row_gap;
        col_gap(gap: f32) => style_ops::set_col_gap;
        p(all: f32) => style_ops::set_padding_all;
        px(x: f32) => style_ops::set_padding_x;
        py(y: f32) => style_ops::set_padding_y;
        pt(top: f32) => style_ops::set_padding_top;
        pr(right: f32) => style_ops::set_padding_right;
        pb(bottom: f32) => style_ops::set_padding_bottom;
        pl(left: f32) => style_ops::set_padding_left;
        p_start(start: f32) => style_ops::set_padding_start;
        p_end(end: f32) => style_ops::set_padding_end;
        p_insets(insets: Insets<f32>) => style_ops::set_padding_insets;
        m(all: f32) => style_ops::set_margin_all;
        mx(x: f32) => style_ops::set_margin_x;
        my(y: f32) => style_ops::set_margin_y;
        mt(top: f32) => style_ops::set_margin_top;
        mr(right: f32) => style_ops::set_margin_right;
        mb(bottom: f32) => style_ops::set_margin_bottom;
        ml(left: f32) => style_ops::set_margin_left;
        m_start(start: f32) => style_ops::set_margin_start;
        m_end(end: f32) => style_ops::set_margin_end;
        m_insets(insets: Insets<f32>) => style_ops::set_margin_insets;
        top(v: f32) => style_ops::set_inset_top;
        right(v: f32) => style_ops::set_inset_right;
        bottom(v: f32) => style_ops::set_inset_bottom;
        left(v: f32) => style_ops::set_inset_left;
        border_width(width: f32) => style_ops::set_border_width;
        border_color(color: Color) => style_ops::set_border_color;
    }

    fn size(self, width: f32, height: f32) -> Self {
        self.mutate_style(|s| {
            s.width = Some(width);
            s.height = Some(height);
        })
    }

    fn full(self) -> Self {
        self.w_full().h_full()
    }

    fn inset(self, inset: Insets<Option<f32>>) -> Self {
        self.mutate_style(|s| {
            s.inset = Some(inset);
            s.inset_logical = None;
        })
    }

    fn inset_all(self, v: f32) -> Self {
        self.inset(Insets::new(Some(v), Some(v), Some(v), Some(v)))
    }

    fn border(self, width: f32, color: Color) -> Self {
        self.mutate_style(|s| {
            s.border = Some(Border {
                width,
                color,
                style: BorderStyle::Solid,
            });
        })
    }

    fn border_sides(self, sides: BorderSides) -> Self {
        self.mutate_style(|s| {
            s.border_sides = Some(sides);
            s.border_logical = None;
        })
    }

    fn font_family(self, family: impl Into<String>) -> Self {
        let family = family.into();
        self.mutate_style(|s| s.font_family = Some(family))
    }

    fn italic(self) -> Self {
        self.mutate_style(|s| style_ops::add_text_modifier(s, TextModifiers::ITALIC))
    }

    fn underline(self) -> Self {
        self.mutate_style(|s| style_ops::add_text_modifier(s, TextModifiers::UNDERLINE))
    }

    fn strikethrough(self) -> Self {
        self.mutate_style(|s| style_ops::add_text_modifier(s, TextModifiers::STRIKETHROUGH))
    }

    fn mono(self) -> Self {
        self.font_family("monospace")
    }

    fn text_align(self, align: TextAlign) -> Self {
        self.mutate_style(|s| {
            s.text_align = Some(align);
            s.text_align_logical = None;
        })
    }

    fn nowrap(self) -> Self {
        self.mutate_style(|s| {
            s.text_wrap = Some(TextWrap::NoWrap);
        })
    }

    fn truncate(self) -> Self {
        self.mutate_style(|s| {
            s.text_overflow = Some(TextOverflow::Ellipsis);
            if s.overflow.is_none() {
                s.overflow = Some(Overflow::Clip);
            }
        })
    }

    // ---- Interaction states, transitions & theme presets ----

    fn on_hover_bg(self, color: Color) -> Self {
        self.hover_style(Style::empty().bg(color))
    }

    fn hover_style(self, hover: Style) -> Self {
        self.mutate_style(|s| {
            let states = s.states.get_or_insert_with(Default::default);
            states.hovered = states.hovered.merge(&hover);
        })
    }

    fn focus_style(self, focused: Style) -> Self {
        self.mutate_style(|s| {
            let states = s.states.get_or_insert_with(Default::default);
            states.focused = states.focused.merge(&focused);
        })
    }

    fn press_style(self, pressed: Style) -> Self {
        self.mutate_style(|s| {
            let states = s.states.get_or_insert_with(Default::default);
            states.pressed = states.pressed.merge(&pressed);
        })
    }

    fn disabled_style(self, disabled: Style) -> Self {
        self.mutate_style(|s| {
            let states = s.states.get_or_insert_with(Default::default);
            states.disabled = states.disabled.merge(&disabled);
        })
    }

    fn transition(self, duration_ms: u32, easing: TransitionEasing) -> Self {
        self.transition_spec(StyleTransition::new(duration_ms, easing))
    }

    /// Applies the active theme's canvas background and primary text color.
    fn surface(self) -> Self {
        let tokens = theme_tokens();
        self.bg(tokens.surface_canvas).color(tokens.text_primary)
    }

    /// Applies the active theme's elevated panel surface, subtle border, and rounded corners.
    fn panel(self) -> Self {
        let tokens = theme_tokens();
        self.bg(tokens.surface_panel)
            .rounded(10.0)
            .border(1.0, tokens.border_normal)
    }

    /// Applies theme-tokenized medium heading typography.
    fn title_md(self) -> Self {
        let tokens = theme_tokens();
        self.text_size(20.0).bold().color(tokens.text_title)
    }

    /// Applies theme-tokenized primary body text color and readable sizing.
    fn body(self) -> Self {
        let tokens = theme_tokens();
        self.text_size(14.0).color(tokens.text_primary)
    }

    /// Applies theme-tokenized secondary muted caption styling.
    fn muted(self) -> Self {
        let tokens = theme_tokens();
        self.text_size(13.0).color(tokens.text_muted)
    }

    // ---- Interaction & semantics ----

    fn on_click(self, handler: impl Fn() + 'static) -> Self;
    fn on_event(self, handler: impl Fn(&Event) -> EventPropagation + 'static) -> Self;
    fn focusable(self, focusable: bool) -> Self;
    fn semantic(self, key: SemanticKey, role: SemanticRole, label: impl Into<String>) -> Self;
    fn semantic_key(self, key: SemanticKey) -> Self;
    fn a11y_label(self, label: impl Into<String>) -> Self;
    fn id(self, id: impl Into<String>) -> Self;
}

impl StyledNode for WidgetNode {
    fn style_with(self, patch: Style) -> Self {
        self.merge_style(patch)
    }

    fn mutate_style(mut self, f: impl FnOnce(&mut Style)) -> Self {
        if let Some(slot) = style_ops::style_slot_mut(&mut self) {
            let style = slot.get_or_insert_with(Style::empty);
            f(style);
        }
        self
    }

    fn on_click(self, handler: impl Fn() + 'static) -> Self {
        on_click(self, handler)
    }

    fn on_event(self, handler: impl Fn(&Event) -> EventPropagation + 'static) -> Self {
        on_event(self, handler)
    }

    fn focusable(self, focusable: bool) -> Self {
        Interactive::new(self).focusable(focusable).into_node()
    }

    fn semantic(self, key: SemanticKey, role: SemanticRole, label: impl Into<String>) -> Self {
        self.semantics(WidgetSemantics::new(key, role).with_label(label.into()))
    }

    fn semantic_key(self, key: SemanticKey) -> Self {
        semantics_ops::apply_semantic_key(self, key)
    }

    fn a11y_label(self, label: impl Into<String>) -> Self {
        semantics_ops::apply_a11y_label(self, label.into())
    }

    fn id(self, id: impl Into<String>) -> Self {
        semantics_ops::apply_id(self, id.into())
    }
}
