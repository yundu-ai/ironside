//! Overlay-backed [`Select`] dropdown with keyboard navigation and type-ahead jump (issue 21).

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, OverlaySpec, PointerButton,
    PointerEventKind, WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::native_control::{
    NativeControlDescriptor, NativeControlEvent, NativeControlKind, NativeSelectOption,
};
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    Border, BorderStyle, CursorShape, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Style,
};
use ironside_reactivity::Signal;

use crate::controls::chevron::chevron_icon;
use crate::theme::current_theme_tokens;

type SelectCallback = Rc<dyn Fn(String)>;

/// Single option inside a [`Select`] dropdown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectOption {
    pub value: String,
    pub label: String,
}

impl SelectOption {
    pub fn new(value: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            label: label.into(),
        }
    }
}

/// Overlay-backed dropdown control mapped to `SemanticRole::Select`.
///
/// Supports opening/closing via pointer or keyboard, arrow-key navigation, Enter/Space selection,
/// `Event::Dismiss` closing, and single-character type-ahead jump.
pub struct Select {
    options: Vec<SelectOption>,
    selected: Signal<String>,
    open: Signal<bool>,
    highlighted: Signal<usize>,
    disabled: bool,
    on_change: Option<SelectCallback>,
    semantic_key: Option<SemanticKey>,
    placeholder: String,
    width: f32,
    use_native: bool,
}

impl Select {
    pub fn new(options: Vec<SelectOption>, selected: Signal<String>) -> Self {
        Self {
            options,
            selected,
            open: Signal::new(false),
            highlighted: Signal::new(0),
            disabled: false,
            on_change: None,
            semantic_key: None,
            placeholder: "Select...".to_string(),
            width: 180.0,
            use_native: false,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn open_signal(mut self, open: Signal<bool>) -> Self {
        self.open = open;
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width.max(60.0);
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

    /// Opts into OS-native popup/menu rendering via Native View Island (ADR-0041).
    pub fn native(mut self) -> Self {
        self.use_native = true;
        self
    }
}

struct SelectOptionRow {
    option: SelectOption,
    is_highlighted: bool,
    selected: Signal<String>,
    open: Signal<bool>,
    on_change: Option<SelectCallback>,
}

impl Component for SelectOptionRow {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let value = self.option.value.clone();
        let selected = self.selected;
        let open = self.open;
        let on_change = self.on_change.clone();
        ctx.on_event(move |event| {
            if let Event::Pointer(p) = event
                && p.kind == PointerEventKind::Down
                && p.button == PointerButton::Left
            {
                selected.set(value.clone());
                open.set(false);
                if let Some(cb) = &on_change {
                    cb(value.clone());
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let tokens = current_theme_tokens();
        WidgetNode::container(vec![
            WidgetNode::text(self.option.label.clone()).with_style(Style {
                color: Some(if self.is_highlighted {
                    tokens.text_on_accent
                } else {
                    tokens.text_primary
                }),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            padding: Some(Insets::new(4.0, 8.0, 4.0, 8.0)),
            background_color: Some(if self.is_highlighted {
                tokens.accent_primary
            } else {
                tokens.surface_popup
            }),
            cursor: Some(CursorShape::Pointer),
            ..Style::default()
        })
    }
}

impl Component for Select {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(!self.disabled);

        let options = self.options.clone();
        let selected = self.selected;
        let open = self.open;
        let highlighted = self.highlighted;
        let disabled = self.disabled;
        let on_change = self.on_change.clone();

        if self.use_native {
            let sel_sig = selected;
            let cb_sig = on_change.clone();
            ctx.on_event(move |event| match event {
                Event::NativeControl(NativeControlEvent::SelectionChanged { value, .. })
                    if !disabled =>
                {
                    sel_sig.set(value.clone());
                    if let Some(cb) = &cb_sig {
                        cb(value.clone());
                    }
                    EventPropagation::Stop
                }
                _ => EventPropagation::Continue,
            });
            let tokens = current_theme_tokens();
            let cur = self.selected.get();
            let native_opts = self
                .options
                .iter()
                .map(|o| NativeSelectOption::new(o.value.clone(), o.label.clone()))
                .collect();
            let desc = NativeControlDescriptor::new(NativeControlKind::Select {
                options: native_opts,
                selected_value: cur.clone(),
                placeholder: self.placeholder.clone(),
                disabled: self.disabled,
            })
            .with_corner_radius(10.0)
            .with_accent_color(tokens.accent_primary)
            .with_dark_mode(tokens.surface_canvas.r < 128);
            let key = self
                .semantic_key
                .clone()
                .unwrap_or_else(|| SemanticKey::new("native/select").expect("valid fallback key"));
            let semantics = WidgetSemantics::new(key, SemanticRole::Select)
                .with_value(cur)
                .with_state(SemanticState {
                    disabled: self.disabled,
                    ..SemanticState::default()
                })
                .with_native_control(desc);
            return WidgetNode::placeholder("native_select")
                .semantics(semantics)
                .with_style(Style {
                    width: Some(self.width),
                    height: Some(36.0),
                    flex_shrink: Some(0.0),
                    ..Style::empty()
                });
        }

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
                Event::Pointer(p)
                    if p.kind == PointerEventKind::Down && p.button == PointerButton::Left =>
                {
                    let next_open = !open.get();
                    if next_open {
                        let cur = selected.get();
                        let idx = options.iter().position(|o| o.value == cur).unwrap_or(0);
                        highlighted.set(idx);
                    }
                    open.set(next_open);
                    EventPropagation::Stop
                }
                Event::Keyboard(k) => {
                    if options.is_empty() {
                        return EventPropagation::Continue;
                    }
                    match &k.key {
                        Key::ArrowDown => {
                            if !open.get() {
                                open.set(true);
                            }
                            let next = (highlighted.get() + 1) % options.len();
                            highlighted.set(next);
                            EventPropagation::Stop
                        }
                        Key::ArrowUp => {
                            if !open.get() {
                                open.set(true);
                            }
                            let cur = highlighted.get();
                            let next = if cur == 0 { options.len() - 1 } else { cur - 1 };
                            highlighted.set(next);
                            EventPropagation::Stop
                        }
                        Key::Enter => {
                            if open.get() {
                                let idx = highlighted.get().min(options.len() - 1);
                                let val = options[idx].value.clone();
                                selected.set(val.clone());
                                open.set(false);
                                if let Some(cb) = &on_change {
                                    cb(val);
                                }
                            } else {
                                open.set(true);
                            }
                            EventPropagation::Stop
                        }
                        Key::Escape if open.get() => {
                            open.set(false);
                            EventPropagation::Stop
                        }
                        Key::Space => {
                            open.set(!open.get());
                            EventPropagation::Stop
                        }
                        Key::Character(ch) if ch == " " => {
                            open.set(!open.get());
                            EventPropagation::Stop
                        }
                        Key::Character(ch) if !ch.trim().is_empty() => {
                            let needle = ch.to_lowercase();
                            let start = (highlighted.get() + 1) % options.len();
                            for offset in 0..options.len() {
                                let idx = (start + offset) % options.len();
                                if options[idx].label.to_lowercase().starts_with(&needle) {
                                    highlighted.set(idx);
                                    if !open.get() {
                                        let val = options[idx].value.clone();
                                        selected.set(val.clone());
                                        if let Some(cb) = &on_change {
                                            cb(val);
                                        }
                                    }
                                    return EventPropagation::Stop;
                                }
                            }
                            EventPropagation::Continue
                        }
                        _ => EventPropagation::Continue,
                    }
                }
                _ => EventPropagation::Continue,
            }
        });

        let tokens = current_theme_tokens();
        let cur_val = self.selected.get();
        let display_label = self
            .options
            .iter()
            .find(|o| o.value == cur_val)
            .map(|o| o.label.clone())
            .unwrap_or_else(|| self.placeholder.clone());
        let is_open = !self.disabled && self.open.get();
        let hi_idx = self.highlighted.get();
        let chevron = chevron_icon(is_open, tokens.text_muted, 12.0);

        let trigger_row = WidgetNode::container(vec![
            WidgetNode::text(display_label.clone()).with_style(Style {
                color: Some(if self.disabled {
                    tokens.text_muted
                } else {
                    tokens.text_primary
                }),
                ..Style::empty()
            }),
            chevron,
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::SpaceBetween,
                cross_align: FlexAlign::Center,
                gap: 8.0,
            })),
            ..Style::default()
        });

        let mut children = vec![trigger_row];

        if is_open {
            let mut popup_rows = Vec::with_capacity(self.options.len());
            for (idx, opt) in self.options.iter().enumerate() {
                popup_rows.push(WidgetNode::keyed_component(
                    format!("select-opt-{}", opt.value),
                    SelectOptionRow {
                        option: opt.clone(),
                        is_highlighted: idx == hi_idx,
                        selected: self.selected,
                        open: self.open,
                        on_change: self.on_change.clone(),
                    },
                ));
            }
            let popup = WidgetNode::container(popup_rows).with_style(Style {
                width: Some(self.width),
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

        let mut node = WidgetNode::container(children).with_style(Style {
            width: Some(self.width),
            padding: Some(Insets::new(6.0, 10.0, 6.0, 10.0)),
            background_color: Some(if self.disabled {
                tokens.disabled_bg
            } else {
                tokens.surface_control
            }),
            border: Some(Border {
                width: 1.0,
                color: if is_open || ctx.is_focused() {
                    tokens.border_focus
                } else {
                    tokens.border_normal
                },
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(6.0),
            cursor: Some(if self.disabled {
                CursorShape::NotAllowed
            } else {
                CursorShape::Pointer
            }),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            let state = SemanticState {
                expanded: Some(is_open),
                disabled: self.disabled,
                ..SemanticState::default()
            };
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Select)
                    .with_label(display_label)
                    .with_value(cur_val)
                    .with_state(state),
            );
        }
        node
    }
}
