//! Basic form controls: [`Button`], [`Checkbox`], and [`RadioGroup`] (issue 21).

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    Border, BorderStyle, CursorShape, FlexAlign, FlexDirection, FlexLayout, LayoutMode, StateStyle,
    Style,
};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

type ClickCallback = Rc<dyn Fn()>;
type BoolCallback = Rc<dyn Fn(bool)>;
type StringCallback = Rc<dyn Fn(String)>;

/// Clickable button mapped to `SemanticRole::Button`.
pub struct Button {
    label: String,
    disabled: bool,
    on_click: Option<ClickCallback>,
    style: Option<Style>,
    semantic_key: Option<SemanticKey>,
}

impl Button {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            disabled: false,
            on_click: None,
            style: None,
            semantic_key: None,
        }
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
        ctx.on_event(move |event| {
            if disabled {
                return EventPropagation::Continue;
            }
            let activated = match event {
                Event::Pointer(p) => {
                    p.kind == PointerEventKind::Down && p.button == PointerButton::Left
                }
                Event::Keyboard(k) => {
                    matches!(k.key, Key::Enter) || matches!(&k.key, Key::Character(c) if c == " ")
                }
                _ => false,
            };
            if activated {
                if let Some(cb) = &on_click {
                    cb();
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        let mut base = Style {
            padding: Some(Insets::new(6.0, 12.0, 6.0, 12.0)),
            background_color: Some(if self.disabled {
                tokens.disabled_bg
            } else {
                tokens.accent_primary
            }),
            color: Some(tokens.text_on_accent),
            corner_radius: Some(6.0),
            cursor: Some(if self.disabled {
                CursorShape::NotAllowed
            } else {
                CursorShape::Pointer
            }),
            states: Some(Box::new(StateStyle {
                hovered: Style {
                    background_color: Some(tokens.accent_hover),
                    ..Style::empty()
                },
                pressed: Style {
                    background_color: Some(tokens.accent_active),
                    ..Style::empty()
                },
                ..StateStyle::default()
            })),
            ..Style::default()
        };
        if let Some(override_style) = &self.style {
            base = base.merge(override_style);
        }

        let mut node =
            WidgetNode::container(vec![WidgetNode::text(self.label.clone()).with_style(
                Style {
                    color: Some(tokens.text_on_accent),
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

/// Binary checkbox mapped to `SemanticRole::Checkbox`, degrading to `[x]` / `[ ]` on terminals.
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
        let checked_sig = self.checked.clone();
        let disabled = self.disabled;
        let on_change = self.on_change.clone();
        ctx.on_event(move |event| {
            if disabled {
                return EventPropagation::Continue;
            }
            let toggled = match event {
                Event::Pointer(p) => {
                    p.kind == PointerEventKind::Down && p.button == PointerButton::Left
                }
                Event::Keyboard(k) => {
                    matches!(k.key, Key::Enter) || matches!(&k.key, Key::Character(c) if c == " ")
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
        let is_checked = self.checked.get();
        let indicator = if is_checked { "[x]" } else { "[ ]" };
        let mut node = WidgetNode::container(vec![
            WidgetNode::text(format!("{indicator} {}", self.label)).with_style(Style {
                color: Some(if is_checked {
                    tokens.text_on_accent
                } else {
                    tokens.text_primary
                }),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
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
            cursor: Some(CursorShape::Pointer),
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

/// Option item inside a [`RadioGroup`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RadioOption {
    pub value: String,
    pub label: String,
}

impl RadioOption {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

/// Mutually exclusive radio group mapped to `SemanticRole::RadioGroup` / `Radio`.
pub struct RadioGroup {
    options: Vec<RadioOption>,
    selected: Signal<String>,
    on_change: Option<StringCallback>,
    semantic_key: Option<SemanticKey>,
}

impl RadioGroup {
    pub fn new(options: Vec<RadioOption>, selected: Signal<String>) -> Self {
        Self {
            options,
            selected,
            on_change: None,
            semantic_key: None,
        }
    }

    pub fn on_change(mut self, f: impl Fn(String) + 'static) -> Self {
        self.on_change = Some(Rc::new(f));
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

struct RadioItem {
    option: RadioOption,
    selected: Signal<String>,
    on_change: Option<StringCallback>,
    semantic_key: Option<SemanticKey>,
}

impl Component for RadioItem {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);
        let value = self.option.value.clone();
        let selected = self.selected.clone();
        let on_change = self.on_change.clone();
        ctx.on_event(move |event| {
            let picked = match event {
                Event::Pointer(p) => {
                    p.kind == PointerEventKind::Down && p.button == PointerButton::Left
                }
                Event::Keyboard(k) => {
                    matches!(k.key, Key::Enter) || matches!(&k.key, Key::Character(c) if c == " ")
                }
                _ => false,
            };
            if picked {
                selected.set(value.clone());
                if let Some(cb) = &on_change {
                    cb(value.clone());
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        let is_selected = self.selected.get() == self.option.value;
        let mark = if is_selected { "(o)" } else { "( )" };
        let mut node = WidgetNode::container(vec![
            WidgetNode::text(format!("{mark} {}", self.option.label)).with_style(Style {
                color: Some(if is_selected {
                    tokens.text_on_accent
                } else {
                    tokens.text_primary
                }),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            padding: Some(Insets::new(4.0, 8.0, 4.0, 8.0)),
            background_color: Some(if is_selected {
                tokens.accent_primary
            } else {
                tokens.surface_control
            }),
            corner_radius: Some(4.0),
            cursor: Some(CursorShape::Pointer),
            ..Style::default()
        });
        if let Some(key) = &self.semantic_key {
            let state = SemanticState {
                selected: is_selected,
                ..SemanticState::default()
            };
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Radio)
                    .with_label(self.option.label.clone())
                    .with_state(state),
            );
        }
        node
    }
}

impl Component for RadioGroup {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let options = self.options.clone();
        let selected = self.selected.clone();
        let on_change = self.on_change.clone();
        ctx.on_event(move |event| {
            let Event::Keyboard(k) = event else {
                return EventPropagation::Continue;
            };
            if options.is_empty() {
                return EventPropagation::Continue;
            }
            let delta: isize = match k.key {
                Key::ArrowDown | Key::ArrowRight => 1,
                Key::ArrowUp | Key::ArrowLeft => -1,
                _ => return EventPropagation::Continue,
            };
            let cur = selected.get();
            let cur_idx = options.iter().position(|o| o.value == cur).unwrap_or(0);
            let next_idx = (cur_idx as isize + delta).rem_euclid(options.len() as isize) as usize;
            let next_val = options[next_idx].value.clone();
            selected.set(next_val.clone());
            if let Some(cb) = &on_change {
                cb(next_val);
            }
            EventPropagation::Stop
        });

        let mut children = Vec::with_capacity(self.options.len());
        for (idx, opt) in self.options.iter().enumerate() {
            let item_key = self
                .semantic_key
                .as_ref()
                .and_then(|base| SemanticKey::new(format!("{}/opt-{idx}", base.as_str())).ok());
            children.push(WidgetNode::keyed_component(
                format!("radio-{}", opt.value),
                RadioItem {
                    option: opt.clone(),
                    selected: self.selected.clone(),
                    on_change: self.on_change.clone(),
                    semantic_key: item_key,
                },
            ));
        }

        let mut node = WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 4.0,
            })),
            ..Style::default()
        });
        if let Some(key) = &self.semantic_key {
            node = node.semantics(WidgetSemantics::new(key.clone(), SemanticRole::Region));
        }
        node
    }
}
