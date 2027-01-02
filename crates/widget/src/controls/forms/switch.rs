//! Toggle [`Switch`] control mapped to `SemanticRole::Switch` (issue 21).

use std::cell::Cell;
use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::native_control::{
    NativeControlDescriptor, NativeControlEvent, NativeControlKind,
};
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    Border, BorderStyle, CursorShape, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Style,
};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

type BoolCallback = Rc<dyn Fn(bool)>;

/// Toggle switch mapped to `SemanticRole::Switch` with graphical pill track and sliding thumb.
pub struct Switch {
    label: String,
    checked: Signal<bool>,
    disabled: bool,
    on_change: Option<BoolCallback>,
    semantic_key: Option<SemanticKey>,
    use_native: bool,
}

impl Switch {
    pub fn new(label: impl Into<String>, checked: Signal<bool>) -> Self {
        Self {
            label: label.into(),
            checked,
            disabled: false,
            on_change: None,
            semantic_key: None,
            use_native: false,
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

    /// Opts into OS-native switch rendering via Native View Island (ADR-0041).
    pub fn native(mut self) -> Self {
        self.use_native = true;
        self
    }
}

impl Component for Switch {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(!self.disabled);
        if self.use_native {
            let checked_sig = self.checked;
            let disabled = self.disabled;
            let on_change = self.on_change.clone();
            ctx.on_event(move |event| match event {
                Event::NativeControl(NativeControlEvent::SwitchToggled { checked, .. })
                    if !disabled =>
                {
                    checked_sig.set(*checked);
                    if let Some(cb) = &on_change {
                        cb(*checked);
                    }
                    EventPropagation::Stop
                }
                _ => EventPropagation::Continue,
            });
            let tokens = current_theme_tokens();
            let is_on = self.checked.get();
            let desc = NativeControlDescriptor::new(NativeControlKind::Switch {
                checked: is_on,
                label: self.label.clone(),
                disabled: self.disabled,
            })
            .with_corner_radius(16.0)
            .with_accent_color(tokens.accent_primary)
            .with_dark_mode(tokens.surface_canvas.r < 128);
            let key = self
                .semantic_key
                .clone()
                .unwrap_or_else(|| SemanticKey::new("native/switch").expect("valid fallback key"));
            let semantics = WidgetSemantics::new(key, SemanticRole::Switch)
                .with_label(self.label.clone())
                .with_state(SemanticState {
                    checked: Some(is_on),
                    disabled: self.disabled,
                    ..SemanticState::default()
                })
                .with_native_control(desc);
            return WidgetNode::placeholder("native_switch")
                .semantics(semantics)
                .with_style(Style {
                    width: Some(54.0),
                    height: Some(32.0),
                    flex_shrink: Some(0.0),
                    ..Style::empty()
                });
        }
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
                Event::Keyboard(k) => {
                    matches!(k.key, Key::Enter | Key::Space)
                        || matches!(&k.key, Key::Character(c) if c == " ")
                }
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
        let is_on = self.checked.get();
        let thumb = WidgetNode::container(Vec::new()).with_style(Style {
            width: Some(14.0),
            height: Some(14.0),
            background_color: Some(tokens.text_on_accent),
            corner_radius: Some(7.0),
            ..Style::empty()
        });
        let track = WidgetNode::container(vec![thumb]).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: if is_on {
                    FlexAlign::End
                } else {
                    FlexAlign::Start
                },
                cross_align: FlexAlign::Center,
                gap: 0.0,
            })),
            width: Some(34.0),
            height: Some(18.0),
            padding: Some(Insets::all(2.0)),
            background_color: Some(if is_on {
                tokens.status_success
            } else {
                tokens.border_normal
            }),
            corner_radius: Some(9.0),
            ..Style::default()
        });

        let mut node = WidgetNode::container(vec![
            track,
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
            padding: Some(Insets::new(4.0, 10.0, 4.0, 10.0)),
            background_color: Some(tokens.surface_control),
            border: Some(Border {
                width: 1.0,
                color: if is_on {
                    tokens.status_success
                } else {
                    tokens.border_normal
                },
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(12.0),
            cursor: Some(if self.disabled {
                CursorShape::NotAllowed
            } else {
                CursorShape::Pointer
            }),
            ..Style::default()
        });
        if let Some(key) = &self.semantic_key {
            let state = SemanticState {
                checked: Some(is_on),
                disabled: self.disabled,
                ..SemanticState::default()
            };
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Switch)
                    .with_label(self.label.clone())
                    .with_state(state),
            );
        }
        node
    }
}
