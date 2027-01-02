#![cfg(not(target_arch = "wasm32"))]

use crossterm::event::{
    Event as CrosstermEvent, KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers,
    MouseButton, MouseEvent, MouseEventKind,
};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Size;
use ironside_core::style::{Border, BorderStyle, Color, Overflow, Style};
use ironside_engine::layout::{FlexAlign, FlexLayout, LayoutMode};
use ironside_engine::runtime::{
    Event, EventPropagation, FocusEvent, Key, KeyboardEvent, Modifiers, PointerButton, PointerEvent,
};
use ironside_reactivity::{Signal, signal};
use ironside_render_terminal::{
    TerminalApp, TerminalColorMode, TerminalInput, map_crossterm_event,
};

mod part_1;
mod part_2;

fn key_event(code: KeyCode, modifiers: KeyModifiers, kind: KeyEventKind) -> CrosstermEvent {
    CrosstermEvent::Key(KeyEvent {
        code,
        modifiers,
        kind,
        state: KeyEventState::NONE,
    })
}

fn mouse_event(kind: MouseEventKind, column: u16, row: u16) -> CrosstermEvent {
    CrosstermEvent::Mouse(MouseEvent {
        kind,
        column,
        row,
        modifiers: KeyModifiers::NONE,
    })
}

struct TextInputField {
    prefix: &'static str,
    value: Signal<String>,
    focused: Signal<bool>,
}

impl Component for TextInputField {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);

        let value = self.value;
        let focused = self.focused;
        ctx.on_event(move |event| match event {
            Event::Focus(FocusEvent {
                focused: is_focused,
                ..
            }) => {
                focused.set(*is_focused);
                EventPropagation::Stop
            }
            Event::Keyboard(KeyboardEvent { key, .. }) => match key {
                Key::Character(ch) => {
                    let mut current = value.get();
                    current.push_str(ch);
                    value.set(current);
                    EventPropagation::Stop
                }
                Key::Backspace => {
                    let mut current = value.get();
                    current.pop();
                    value.set(current);
                    EventPropagation::Stop
                }
                _ => EventPropagation::Continue,
            },
            _ => EventPropagation::Continue,
        });

        let marker = if self.focused.get() { ">" } else { " " };
        let border_color = if self.focused.get() {
            Color::rgb(80, 200, 255)
        } else {
            Color::rgb(140, 140, 140)
        };

        WidgetNode::container(vec![
            WidgetNode::text(format!("{marker}{}:{}", self.prefix, self.value.get())).with_style(
                Style {
                    color: Some(Color::white()),
                    ..Style::empty()
                },
            ),
        ])
        .with_style(Style {
            height: Some(3.0),
            flex_shrink: Some(0.0),
            border: Some(Border {
                width: 1.0,
                color: border_color,
                style: BorderStyle::Solid,
            }),
            overflow: Some(Overflow::Clip),
            ..Style::empty()
        })
    }
}

struct ClickableActionButton {
    clicks: Signal<u32>,
    focused: Signal<bool>,
}

impl Component for ClickableActionButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);

        let clicks = self.clicks;
        let focused = self.focused;
        ctx.on_event(move |event| match event {
            Event::Focus(FocusEvent {
                focused: is_focused,
                ..
            }) => {
                focused.set(*is_focused);
                EventPropagation::Stop
            }
            Event::Pointer(PointerEvent {
                button: PointerButton::Left,
                ..
            }) => {
                clicks.set(clicks.get() + 1);
                EventPropagation::Stop
            }
            Event::Keyboard(KeyboardEvent {
                key: Key::Enter, ..
            }) => {
                clicks.set(clicks.get() + 1);
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let tag = if self.focused.get() { "*" } else { " " };
        WidgetNode::container(vec![
            WidgetNode::text(format!("{tag}Btn:{}", self.clicks.get())).with_style(Style {
                color: Some(Color::white()),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            height: Some(3.0),
            flex_shrink: Some(0.0),
            border: Some(Border {
                width: 1.0,
                color: Color::rgb(120, 220, 120),
                style: BorderStyle::Solid,
            }),
            overflow: Some(Overflow::Clip),
            ..Style::empty()
        })
    }
}

struct OfflineFormApp {
    first_val: Signal<String>,
    first_focused: Signal<bool>,
    second_val: Signal<String>,
    second_focused: Signal<bool>,
    clicks: Signal<u32>,
    btn_focused: Signal<bool>,
}

impl Component for OfflineFormApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::text("表单").with_style(Style {
                height: Some(1.0),
                flex_shrink: Some(0.0),
                color: Some(Color::white()),
                ..Style::empty()
            }),
            WidgetNode::component(TextInputField {
                prefix: "A",
                value: self.first_val,
                focused: self.first_focused,
            }),
            WidgetNode::component(TextInputField {
                prefix: "B",
                value: self.second_val,
                focused: self.second_focused,
            }),
            WidgetNode::component(ClickableActionButton {
                clicks: self.clicks,
                focused: self.btn_focused,
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                cross_align: FlexAlign::Stretch,
                ..FlexLayout::column()
            })),
            background_color: Some(Color::rgb(10, 15, 25)),
            ..Style::empty()
        })
    }
}
