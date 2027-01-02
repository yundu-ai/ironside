//! Basic form controls: [`Button`], [`Checkbox`], and [`RadioGroup`] (issue 21).

use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{
    SemanticKey, SemanticRole, SemanticState, StrokeLineCap, StrokeLineJoin, VectorColor,
    VectorGraphicData, VectorPrimitive,
};
use ironside_core::style::{
    Border, BorderStyle, CursorShape, FlexAlign, FlexDirection, FlexLayout, LayoutMode, StateStyle,
    Style, TextWrap,
};
use ironside_reactivity::Signal;

use crate::theme::{current_accessibility_preferences, current_theme_tokens};

type ClickCallback = Rc<dyn Fn()>;
type BoolCallback = Rc<dyn Fn(bool)>;

pub use super::radio::{RadioGroup, RadioOption};

fn is_activate_key(key: &Key) -> bool {
    matches!(key, Key::Enter | Key::Space) || matches!(key, Key::Character(c) if c == " ")
}

fn is_space_key(key: &Key) -> bool {
    matches!(key, Key::Space) || matches!(key, Key::Character(c) if c == " ")
}

fn checkmark_graphic(color: ironside_core::style::Color) -> Arc<VectorGraphicData> {
    Arc::new(VectorGraphicData {
        title: "[x]".into(),
        description: None,
        view_box: [0.0, 0.0, 12.0, 12.0],
        primitives: vec![VectorPrimitive::Path {
            d: "M 2 6.5 L 5 9.5 L 10 3".into(),
            fill: None,
            stroke: Some(VectorColor::fixed(color)),
            stroke_width: Some(2.0),
            stroke_linecap: Some(StrokeLineCap::Round),
            stroke_linejoin: Some(StrokeLineJoin::Round),
            label: Some("checked".into()),
        }],
    })
}

/// Visual emphasis variant for [`Button`] (WHATWG HTML §15.5.4 / W3C Widget Contract §6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ButtonVariant {
    /// Neutral control surface (`surface_control` + `border_normal` + `text_primary`).
    #[default]
    Default,
    /// Accent fill reserved for primary actions (`accent_primary` + `text_on_accent`).
    Primary,
    /// Danger fill reserved for destructive actions (`status_danger` + `text_on_accent`).
    Destructive,
}

/// Clickable button mapped to `SemanticRole::Button`.
pub struct Button {
    label: String,
    variant: ButtonVariant,
    disabled: bool,
    on_click: Option<ClickCallback>,
    style: Option<Style>,
    semantic_key: Option<SemanticKey>,
}

impl Button {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            variant: ButtonVariant::Default,
            disabled: false,
            on_click: None,
            style: None,
            semantic_key: None,
        }
    }

    pub fn primary(label: impl Into<String>) -> Self {
        Self::new(label).variant(ButtonVariant::Primary)
    }

    pub fn destructive(label: impl Into<String>) -> Self {
        Self::new(label).variant(ButtonVariant::Destructive)
    }

    pub fn variant(mut self, variant: ButtonVariant) -> Self {
        self.variant = variant;
        self
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_click(mut self, f: impl Fn() + 'static) -> Self {
        self.on_click = Some(Rc::new(f));
        self
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

impl Component for Button {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(!self.disabled);
        let disabled = self.disabled;
        let on_click = self.on_click.clone();
        let pressed = ctx.use_state("pressed", || Rc::new(Cell::new(false)));
        ctx.on_event(move |event| {
            if disabled {
                pressed.set(false);
                return EventPropagation::Continue;
            }
            match event {
                Event::Pointer(p) => match p.kind {
                    PointerEventKind::Down if p.button == PointerButton::Left => {
                        pressed.set(true);
                        EventPropagation::Stop
                    }
                    PointerEventKind::Leave | PointerEventKind::Cancel => {
                        pressed.set(false);
                        EventPropagation::Continue
                    }
                    PointerEventKind::Up if p.button == PointerButton::Left => {
                        if pressed.replace(false) {
                            if let Some(cb) = &on_click {
                                cb();
                            }
                            EventPropagation::Stop
                        } else {
                            EventPropagation::Continue
                        }
                    }
                    _ => EventPropagation::Continue,
                },
                Event::Keyboard(k) if is_activate_key(&k.key) => {
                    if let Some(cb) = &on_click {
                        cb();
                    }
                    EventPropagation::Stop
                }
                _ => EventPropagation::Continue,
            }
        });

        let tokens = current_theme_tokens();
        let a11y = current_accessibility_preferences();
        let font_size = a11y.scale_font_size(14.0, Some(28.0));
        let pad_v = (6.0 * a11y.clamped_font_scale()).clamp(6.0, 14.0);
        let pad_h = (12.0 * a11y.clamped_font_scale()).clamp(10.0, 24.0);
        let high_contrast = a11y.high_contrast || a11y.forced_colors.is_some();
        let border_width = if high_contrast {
            a11y.focus_ring_width()
        } else {
            1.0
        };
        let (default_bg, default_border_color, default_text, hover_bg, active_bg) =
            match self.variant {
                ButtonVariant::Default => (
                    tokens.surface_control,
                    tokens.border_normal,
                    tokens.text_primary,
                    tokens.surface_panel,
                    tokens.surface_canvas,
                ),
                ButtonVariant::Primary => (
                    tokens.accent_primary,
                    tokens.accent_primary,
                    tokens.text_on_accent,
                    tokens.accent_hover,
                    tokens.accent_active,
                ),
                ButtonVariant::Destructive => (
                    tokens.status_danger,
                    tokens.status_danger,
                    tokens.text_on_accent,
                    tokens.status_danger,
                    tokens.status_danger,
                ),
            };
        let explicit_height = self.style.as_ref().is_some_and(|s| s.height.is_some());
        let elastic_min_h = (!explicit_height && a11y.clamped_font_scale() > 1.01)
            .then_some((font_size * 1.4 + pad_v * 2.0).ceil());
        let custom_bg = self
            .style
            .as_ref()
            .is_some_and(|s| s.background_color.is_some());
        let effective_border_width = self
            .style
            .as_ref()
            .and_then(|s| s.border)
            .map_or(border_width, |b| b.width);
        let mut base = Style {
            padding_logical: Some(ironside_core::geometry::LogicalInsets::new(
                Some(pad_v),
                Some(pad_h),
                Some(pad_v),
                Some(pad_h),
            )),
            min_height: elastic_min_h,
            flex_shrink: Some(0.0),
            border: Some(Border {
                width: border_width,
                color: if high_contrast {
                    tokens.border_focus
                } else {
                    default_border_color
                },
                style: BorderStyle::Solid,
            }),
            background_color: Some(if self.disabled {
                tokens.disabled_bg
            } else {
                default_bg
            }),
            color: Some(default_text),
            corner_radius: Some(6.0),
            cursor: Some(if self.disabled {
                CursorShape::NotAllowed
            } else {
                CursorShape::Pointer
            }),
            states: Some(Box::new(StateStyle {
                hovered: Style {
                    background_color: (!custom_bg).then_some(hover_bg),
                    ..Style::empty()
                },
                pressed: Style {
                    background_color: (!custom_bg).then_some(active_bg),
                    ..Style::empty()
                },
                focused: Style {
                    border: Some(Border {
                        width: effective_border_width,
                        color: tokens.border_focus,
                        style: BorderStyle::Solid,
                    }),
                    ..Style::empty()
                },
                ..StateStyle::default()
            })),
            ..Style::default()
        };
        if let Some(override_style) = &self.style {
            base = base.merge(override_style);
        }

        let label_color = base.color.unwrap_or(default_text);
        let label_font = base.font_size.unwrap_or(font_size);
        let mut node =
            WidgetNode::container(vec![WidgetNode::text(self.label.clone()).with_style(
                Style {
                    color: Some(label_color),
                    font_size: Some(label_font),
                    text_wrap: Some(TextWrap::NoWrap),
                    ..Style::empty()
                },
            )])
            .with_style(base);
        if let Some(key) = &self.semantic_key {
            let state = SemanticState {
                disabled: self.disabled,
                ..SemanticState::default()
            };
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Button)
                    .with_label(self.label.clone())
                    .with_state(state),
            );
        }
        node
    }
}

/// Binary checkbox mapped to `SemanticRole::Checkbox` with graphical checkmark box.
pub struct Checkbox {
    label: String,
    checked: Signal<bool>,
    disabled: bool,
    on_change: Option<BoolCallback>,
    semantic_key: Option<SemanticKey>,
}

impl Checkbox {
    pub fn new(label: impl Into<String>, checked: Signal<bool>) -> Self {
        Self {
            label: label.into(),
            checked,
            disabled: false,
            on_change: None,
            semantic_key: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn on_change(mut self, f: impl Fn(bool) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

impl Component for Checkbox {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(!self.disabled);
        let checked_sig = self.checked;
        let disabled = self.disabled;
        let on_change = self.on_change.clone();
        let pressed = ctx.use_state("pressed", || Rc::new(Cell::new(false)));
        ctx.on_event(move |event| {
            if disabled {
                pressed.set(false);
                return EventPropagation::Continue;
            }
            let toggled = match event {
                Event::Pointer(p) => match p.kind {
                    PointerEventKind::Down if p.button == PointerButton::Left => {
                        pressed.set(true);
                        return EventPropagation::Stop;
                    }
                    PointerEventKind::Leave | PointerEventKind::Cancel => {
                        pressed.set(false);
                        return EventPropagation::Continue;
                    }
                    PointerEventKind::Up if p.button == PointerButton::Left => {
                        pressed.replace(false)
                    }
                    _ => false,
                },
                Event::Keyboard(k) => is_space_key(&k.key),
                _ => false,
            };
            if toggled {
                let next = !checked_sig.get();
                checked_sig.set(next);
                if let Some(cb) = &on_change {
                    cb(next);
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        let is_checked = self.checked.get();
        let box_children = if is_checked {
            vec![
                WidgetNode::vector_graphic(checkmark_graphic(tokens.text_on_accent)).with_style(
                    Style {
                        width: Some(12.0),
                        height: Some(12.0),
                        ..Style::empty()
                    },
                ),
            ]
        } else {
            Vec::new()
        };
        let indicator_box = WidgetNode::container(box_children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Center,
                cross_align: FlexAlign::Center,
                gap: 0.0,
            })),
            width: Some(16.0),
            height: Some(16.0),
            background_color: Some(if is_checked {
                tokens.accent_primary
            } else {
                tokens.surface_control
            }),
            border: Some(Border {
                width: 1.5,
                color: if is_checked {
                    tokens.accent_primary
                } else {
                    tokens.border_normal
                },
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(4.0),
            ..Style::default()
        });

        let mut node = WidgetNode::container(vec![
            indicator_box,
            WidgetNode::text(self.label.clone()).with_style(Style {
                color: Some(if self.disabled {
                    tokens.text_muted
                } else {
                    tokens.text_primary
                }),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Center,
                gap: 8.0,
            })),
            padding: Some(Insets::new(4.0, 8.0, 4.0, 8.0)),
            background_color: Some(if is_checked {
                tokens.accent_primary
            } else {
                tokens.surface_control
            }),
            border: Some(Border {
                width: 1.0,
                color: tokens.border_normal,
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(4.0),
            cursor: Some(if self.disabled {
                CursorShape::NotAllowed
            } else {
                CursorShape::Pointer
            }),
            ..Style::default()
        });
        if let Some(key) = &self.semantic_key {
            let state = SemanticState {
                checked: Some(is_checked),
                disabled: self.disabled,
                ..SemanticState::default()
            };
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Checkbox)
                    .with_label(self.label.clone())
                    .with_state(state),
            );
        }
        node
    }
}
