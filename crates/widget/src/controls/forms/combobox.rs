//! Filterable searchable [`ComboBox`] control.

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, OverlaySpec, PointerButton,
    PointerEventKind, WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    Border, BorderStyle, CursorShape, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow,
    Style,
};
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

use super::select::SelectOption;
use crate::controls::text_input::TextInput;

type ComboCallback = Rc<dyn Fn(String)>;

/// Filterable searchable [`ComboBox`] combining [`TextInput`] filtering with an overlay option list.
pub struct ComboBox {
    options: Vec<SelectOption>,
    selected: Signal<String>,
    query: Option<Signal<TextEditor>>,
    open: Option<Signal<bool>>,
    placeholder: String,
    empty_text: String,
    width: f32,
    max_height: f32,
    disabled: bool,
    on_change: Option<ComboCallback>,
    semantic_key: Option<SemanticKey>,
}

impl ComboBox {
    pub fn new(options: Vec<SelectOption>, selected: Signal<String>) -> Self {
        Self {
            options,
            selected,
            query: None,
            open: None,
            placeholder: "Search...".into(),
            empty_text: "No matches".into(),
            width: 220.0,
            max_height: 220.0,
            disabled: false,
            on_change: None,
            semantic_key: None,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn query_signal(mut self, query: Signal<TextEditor>) -> Self {
        self.query = Some(query);
        self
    }

    pub fn open_signal(mut self, open: Signal<bool>) -> Self {
        self.open = Some(open);
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn empty_text(mut self, text: impl Into<String>) -> Self {
        self.empty_text = text.into();
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width.max(80.0);
        self
    }

    pub fn max_height(mut self, max_height: f32) -> Self {
        self.max_height = max_height.max(48.0);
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

struct ComboOptionRow {
    option: SelectOption,
    highlighted: bool,
    selected: Signal<String>,
    query: Signal<TextEditor>,
    open: Signal<bool>,
    on_change: Option<ComboCallback>,
}

impl Component for ComboOptionRow {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let opt = self.option.clone();
        let selected = self.selected;
        let query = self.query;
        let open = self.open;
        let on_change = self.on_change.clone();
        ctx.on_event(move |event| {
            if let Event::Pointer(p) = event
                && p.kind == PointerEventKind::Down
                && p.button == PointerButton::Left
            {
                selected.set(opt.value.clone());
                query.set(TextEditor::with_text(opt.label.clone()));
                open.set(false);
                if let Some(cb) = &on_change {
                    cb(opt.value.clone());
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });
        let tokens = current_theme_tokens();
        WidgetNode::container(vec![
            WidgetNode::text(self.option.label.clone()).with_style(Style {
                color: Some(if self.highlighted {
                    tokens.text_on_accent
                } else {
                    tokens.text_primary
                }),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            padding: Some(Insets::new(4.0, 8.0, 4.0, 8.0)),
            background_color: Some(if self.highlighted {
                tokens.accent_primary
            } else {
                tokens.surface_popup
            }),
            cursor: Some(CursorShape::Pointer),
            ..Style::default()
        })
    }
}

impl Component for ComboBox {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let query_state = self
            .query
            .unwrap_or_else(|| ctx.use_state("query", || Signal::new(TextEditor::new())));
        let open_state = self
            .open
            .unwrap_or_else(|| ctx.use_state("open", || Signal::new(false)));
        let highlighted_state = ctx.use_state("highlighted", || Signal::new(0usize));

        let needle = query_state.with(|ed| ed.text.to_lowercase());
        let filtered: Vec<SelectOption> = self
            .options
            .iter()
            .filter(|o| needle.is_empty() || o.label.to_lowercase().contains(&needle))
            .cloned()
            .collect();

        let filtered_ev = filtered.clone();
        let selected = self.selected;
        let query = query_state;
        let open = open_state;
        let highlighted = highlighted_state;
        let disabled = self.disabled;
        let on_change = self.on_change.clone();

        ctx.on_event(move |event| {
            if disabled {
                return EventPropagation::Continue;
            }
            match event {
                Event::Dismiss(_) => {
                    if open.get() {
                        open.set(false);
                        EventPropagation::Stop
                    } else {
                        EventPropagation::Continue
                    }
                }
                Event::Keyboard(k) if !filtered_ev.is_empty() => match k.key {
                    Key::ArrowDown => {
                        open.set(true);
                        highlighted.set((highlighted.get() + 1) % filtered_ev.len());
                        EventPropagation::Stop
                    }
                    Key::ArrowUp => {
                        open.set(true);
                        let cur = highlighted.get();
                        highlighted.set(if cur == 0 {
                            filtered_ev.len() - 1
                        } else {
                            cur - 1
                        });
                        EventPropagation::Stop
                    }
                    Key::Enter if open.get() => {
                        let idx = highlighted.get().min(filtered_ev.len() - 1);
                        let picked = &filtered_ev[idx];
                        selected.set(picked.value.clone());
                        query.set(TextEditor::with_text(picked.label.clone()));
                        open.set(false);
                        if let Some(cb) = &on_change {
                            cb(picked.value.clone());
                        }
                        EventPropagation::Stop
                    }
                    Key::Escape if open.get() => {
                        open.set(false);
                        EventPropagation::Stop
                    }
                    _ => EventPropagation::Continue,
                },
                _ => EventPropagation::Continue,
            }
        });

        let open_on_change = open_state;
        let hi_reset = highlighted_state;
        let filtered_submit = filtered.clone();
        let selected_submit = self.selected;
        let query_submit = query_state;
        let open_submit = open_state;
        let hi_submit = highlighted_state;
        let on_change_submit = self.on_change.clone();
        let input = TextInput::new(query_state)
            .placeholder(self.placeholder.clone())
            .width(self.width)
            .disabled(self.disabled)
            .on_change(move |_| {
                open_on_change.set(true);
                hi_reset.set(0);
            })
            .on_submit(move |_| {
                if open_submit.get() && !filtered_submit.is_empty() {
                    let idx = hi_submit.get().min(filtered_submit.len() - 1);
                    let picked = &filtered_submit[idx];
                    selected_submit.set(picked.value.clone());
                    query_submit.set(TextEditor::with_text(picked.label.clone()));
                    open_submit.set(false);
                    if let Some(cb) = &on_change_submit {
                        cb(picked.value.clone());
                    }
                }
            });

        let tokens = current_theme_tokens();
        let is_open = !self.disabled && open_state.get();
        let mut children = vec![WidgetNode::component(input)];
        if is_open {
            let rows: Vec<WidgetNode> = if filtered.is_empty() {
                vec![
                    WidgetNode::container(vec![
                        WidgetNode::text(self.empty_text.clone()).with_style(Style {
                            color: Some(tokens.text_muted),
                            ..Style::empty()
                        }),
                    ])
                    .with_style(Style {
                        padding: Some(Insets::new(6.0, 8.0, 6.0, 8.0)),
                        ..Style::default()
                    }),
                ]
            } else {
                let hi = highlighted_state.get().min(filtered.len() - 1);
                filtered
                    .into_iter()
                    .enumerate()
                    .map(|(idx, opt)| {
                        WidgetNode::keyed_component(
                            format!("combo-opt-{}", opt.value),
                            ComboOptionRow {
                                option: opt,
                                highlighted: idx == hi,
                                selected: self.selected,
                                query: query_state,
                                open: open_state,
                                on_change: self.on_change.clone(),
                            },
                        )
                    })
                    .collect()
            };
            let popup = WidgetNode::container(rows).with_style(Style {
                width: Some(self.width),
                max_height: Some(self.max_height),
                overflow_y: Some(Overflow::Auto),
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    main_align: FlexAlign::Start,
                    cross_align: FlexAlign::Stretch,
                    gap: 2.0,
                })),
                background_color: Some(tokens.surface_popup),
                border: Some(Border {
                    width: 1.0,
                    color: tokens.border_normal,
                    style: BorderStyle::Solid,
                }),
                corner_radius: Some(6.0),
                ..Style::default()
            });
            children.push(WidgetNode::overlay(OverlaySpec::popover(), popup));
        }

        let mut node = WidgetNode::container(children);
        if let Some(key) = &self.semantic_key {
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Select)
                    .with_value(self.selected.get())
                    .with_state(SemanticState {
                        expanded: Some(is_open),
                        disabled: self.disabled,
                        ..SemanticState::default()
                    }),
            );
        }
        node
    }
}
