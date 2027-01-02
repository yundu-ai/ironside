//! Mutually exclusive [`RadioGroup`] control mapped to `SemanticRole::Radio`.

use std::cell::Cell;
use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    Border, BorderStyle, CursorShape, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Style,
};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

type StringCallback = Rc<dyn Fn(String)>;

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

/// Mutually exclusive radio group mapped to `SemanticRole::Region` / `Radio`.
pub struct RadioGroup {
    options: Vec<RadioOption>,
    selected: Signal<String>,
    disabled: bool,
    on_change: Option<StringCallback>,
    semantic_key: Option<SemanticKey>,
}

impl RadioGroup {
    pub fn new(options: Vec<RadioOption>, selected: Signal<String>) -> Self {
        Self {
            options,
            selected,
            disabled: false,
            on_change: None,
            semantic_key: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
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
    disabled: bool,
    tab_stop: bool,
    on_change: Option<StringCallback>,
    semantic_key: Option<SemanticKey>,
}

impl Component for RadioItem {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(!self.disabled);
        ctx.set_tab_index((!self.disabled).then_some(if self.tab_stop { 0 } else { -1 }));
        let value = self.option.value.clone();
        let selected = self.selected;
        let disabled = self.disabled;
        let on_change = self.on_change.clone();
        let pressed = ctx.use_state("pressed", || Rc::new(Cell::new(false)));
        ctx.on_event(move |event| {
            if disabled {
                pressed.set(false);
                return EventPropagation::Continue;
            }
            let picked = match event {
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
                    matches!(k.key, Key::Space) || matches!(&k.key, Key::Character(c) if c == " ")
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
        let inner_dot = if is_selected {
            vec![WidgetNode::container(Vec::new()).with_style(Style {
                width: Some(8.0),
                height: Some(8.0),
                background_color: Some(tokens.text_on_accent),
                corner_radius: Some(4.0),
                ..Style::empty()
            })]
        } else {
            Vec::new()
        };
        let radio_ring = WidgetNode::container(inner_dot).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Center,
                cross_align: FlexAlign::Center,
                gap: 0.0,
            })),
            width: Some(16.0),
            height: Some(16.0),
            background_color: Some(if is_selected {
                tokens.accent_primary
            } else {
                tokens.surface_control
            }),
            border: Some(Border {
                width: 1.5,
                color: if is_selected {
                    tokens.text_on_accent
                } else {
                    tokens.border_normal
                },
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(8.0),
            ..Style::default()
        });

        let mut node = WidgetNode::container(vec![
            radio_ring,
            WidgetNode::text(self.option.label.clone()).with_style(Style {
                color: Some(if self.disabled {
                    tokens.text_muted
                } else if is_selected {
                    tokens.text_on_accent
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
            background_color: Some(if self.disabled {
                tokens.disabled_bg
            } else if is_selected {
                tokens.accent_primary
            } else {
                tokens.surface_control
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
                selected: is_selected,
                disabled: self.disabled,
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
        let selected = self.selected;
        let disabled = self.disabled;
        let on_change = self.on_change.clone();
        ctx.on_event(move |event| {
            if disabled {
                return EventPropagation::Continue;
            }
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

        let cur = self.selected.get();
        let active_idx = self
            .options
            .iter()
            .position(|o| o.value == cur)
            .unwrap_or(0);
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
                    selected: self.selected,
                    disabled: self.disabled,
                    tab_stop: !self.disabled && idx == active_idx,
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
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Region).with_state(SemanticState {
                    disabled: self.disabled,
                    ..SemanticState::default()
                }),
            );
        }
        node
    }
}
