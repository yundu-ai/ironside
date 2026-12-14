use crossterm::event::{
    Event as CrosstermEvent, KeyCode, KeyEvent, KeyEventKind, KeyEventState, KeyModifiers,
    MouseButton, MouseEvent, MouseEventKind,
};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Insets, Size};
use ironside_core::style::{Border, BorderStyle, Color, Overflow, Style};
use ironside_engine::layout::{FlexAlign, FlexLayout, LayoutMode};
use ironside_engine::runtime::{
    Event, EventPropagation, FocusEvent, Key, KeyboardEvent, Modifiers, PointerButton, PointerEvent,
};
use ironside_reactivity::{Signal, signal};
use ironside_render_terminal::{
    TerminalApp, TerminalColorMode, TerminalInput, map_crossterm_event,
};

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

// ============================================================================
// Slice 3: crossterm 事件纯映射（无真实 TTY）
// ============================================================================

#[test]
fn map_crossterm_event_maps_key_presses_modifiers_backtab_and_ignores_release() {
    // Character press with combined modifiers.
    assert_eq!(
        map_crossterm_event(key_event(
            KeyCode::Char('c'),
            KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER,
            KeyEventKind::Press,
        )),
        Some(TerminalInput::Key {
            key: Key::Character("c".into()),
            modifiers: Modifiers {
                shift: false,
                ctrl: true,
                alt: true,
                meta: true,
            },
        })
    );

    // CJK character press.
    assert_eq!(
        map_crossterm_event(key_event(
            KeyCode::Char('买'),
            KeyModifiers::NONE,
            KeyEventKind::Press,
        )),
        Some(TerminalInput::Key {
            key: Key::Character("买".into()),
            modifiers: Modifiers::default(),
        })
    );

    // Key release and repeat must be ignored (avoids duplicate events on Windows).
    assert_eq!(
        map_crossterm_event(key_event(
            KeyCode::Char('a'),
            KeyModifiers::NONE,
            KeyEventKind::Release,
        )),
        None
    );
    assert_eq!(
        map_crossterm_event(key_event(
            KeyCode::Char('a'),
            KeyModifiers::NONE,
            KeyEventKind::Repeat,
        )),
        None
    );

    // Special keys.
    for (code, expected_key) in [
        (KeyCode::Enter, Key::Enter),
        (KeyCode::Esc, Key::Escape),
        (KeyCode::Backspace, Key::Backspace),
        (KeyCode::Tab, Key::Tab),
        (KeyCode::Up, Key::ArrowUp),
        (KeyCode::Down, Key::ArrowDown),
        (KeyCode::Left, Key::ArrowLeft),
        (KeyCode::Right, Key::ArrowRight),
    ] {
        assert_eq!(
            map_crossterm_event(key_event(code, KeyModifiers::NONE, KeyEventKind::Press)),
            Some(TerminalInput::Key {
                key: expected_key,
                modifiers: Modifiers::default(),
            })
        );
    }

    // BackTab forces shift=true on Key::Tab.
    assert_eq!(
        map_crossterm_event(key_event(
            KeyCode::BackTab,
            KeyModifiers::NONE,
            KeyEventKind::Press,
        )),
        Some(TerminalInput::Key {
            key: Key::Tab,
            modifiers: Modifiers {
                shift: true,
                ..Modifiers::default()
            },
        })
    );

    // Unsupported key codes return None.
    assert_eq!(
        map_crossterm_event(key_event(
            KeyCode::F(1),
            KeyModifiers::NONE,
            KeyEventKind::Press,
        )),
        None
    );
}

#[test]
fn map_crossterm_event_maps_mouse_down_clicks_resize_and_ignores_other_events() {
    for (btn, expected) in [
        (MouseButton::Left, PointerButton::Left),
        (MouseButton::Middle, PointerButton::Middle),
        (MouseButton::Right, PointerButton::Right),
    ] {
        assert_eq!(
            map_crossterm_event(mouse_event(MouseEventKind::Down(btn), 12, 5)),
            Some(TerminalInput::Click {
                col: 12,
                row: 5,
                button: expected,
            })
        );
    }

    // Mouse up / move events are ignored.
    assert_eq!(
        map_crossterm_event(mouse_event(MouseEventKind::Up(MouseButton::Left), 12, 5)),
        None
    );
    assert_eq!(
        map_crossterm_event(mouse_event(MouseEventKind::Moved, 4, 2)),
        None
    );

    // Resize maps cleanly.
    assert_eq!(
        map_crossterm_event(CrosstermEvent::Resize(80, 24)),
        Some(TerminalInput::Resize { cols: 80, rows: 24 })
    );

    // Unhandled terminal events return None.
    assert_eq!(map_crossterm_event(CrosstermEvent::FocusGained), None);
    assert_eq!(map_crossterm_event(CrosstermEvent::FocusLost), None);
}

// ============================================================================
// Slice 4: TerminalApp 离线完整交互闭环（点击命中聚焦 + 键入/Tab + Resize）
// ============================================================================

struct TextInputField {
    prefix: &'static str,
    value: Signal<String>,
    focused: Signal<bool>,
}

impl Component for TextInputField {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);

        let value = self.value.clone();
        let focused = self.focused.clone();
        ctx.on_event(move |event| match event {
            Event::Focus(FocusEvent {
                focused: is_focused,
                ..
            }) => {
                focused.set(*is_focused);
                EventPropagation::Stop
            }
            Event::Keyboard(KeyboardEvent { key, .. }) => {
                let mut current = value.get();
                match key {
                    Key::Character(ch) => {
                        current.push_str(ch);
                        value.set(current);
                    }
                    Key::Backspace => {
                        current.pop();
                        value.set(current);
                    }
                    _ => {}
                }
                EventPropagation::Stop
            }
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
            padding: Some(Insets::all(1.0)),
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

        let clicks = self.clicks.clone();
        let focused = self.focused.clone();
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
            padding: Some(Insets::all(1.0)),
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
        // Layout in 20x10 (outer border + no padding? Let's keep no outer border so coordinates are super clear):
        // Row 0..1: Header ("表单")
        // Row 1..4: TextInputField A (rows 1..4)
        // Row 4..7: TextInputField B (rows 4..7)
        // Row 7..10: ClickableActionButton (rows 7..10)
        WidgetNode::container(vec![
            WidgetNode::text("表单").with_style(Style {
                height: Some(1.0),
                flex_shrink: Some(0.0),
                color: Some(Color::white()),
                ..Style::empty()
            }),
            WidgetNode::component(TextInputField {
                prefix: "A",
                value: self.first_val.clone(),
                focused: self.first_focused.clone(),
            }),
            WidgetNode::component(TextInputField {
                prefix: "B",
                value: self.second_val.clone(),
                focused: self.second_focused.clone(),
            }),
            WidgetNode::component(ClickableActionButton {
                clicks: self.clicks.clone(),
                focused: self.btn_focused.clone(),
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

#[test]
fn terminal_app_offline_click_hit_test_focus_typing_tab_and_resize() {
    let first_val = signal(String::new());
    let first_focused = signal(false);
    let second_val = signal(String::new());
    let second_focused = signal(false);
    let clicks = signal(0u32);
    let btn_focused = signal(false);

    let mut app = TerminalApp::new(
        OfflineFormApp {
            first_val: first_val.clone(),
            first_focused: first_focused.clone(),
            second_val: second_val.clone(),
            second_focused: second_focused.clone(),
            clicks: clicks.clone(),
            btn_focused: btn_focused.clone(),
        },
        20,
        10,
        TerminalColorMode::TrueColor,
    );

    assert_eq!(app.viewport(), Size::new(20.0, 10.0));
    assert_eq!(app.renderer().buffer().width(), 20);
    assert_eq!(app.renderer().buffer().height(), 10);
    assert_eq!(app.runtime().focused_widget(), None);

    // Unfocused typing changes nothing -> returns false (no redundant re-render).
    assert!(!app.handle_input(TerminalInput::Key {
        key: Key::Character("z".into()),
        modifiers: Modifiers::default(),
    }));
    assert_eq!(first_val.get(), "");

    // 1. Click inside the button's inline text area (col=3, row=8) ->
    //    hit_test hits inline Text, nearest_focusable focuses ClickableActionButton,
    //    PointerEvent increments clicks, and CellBuffer updates.
    assert!(app.handle_input(TerminalInput::Click {
        col: 3,
        row: 8,
        button: PointerButton::Left,
    }));
    assert_eq!(clicks.get(), 1);
    assert!(btn_focused.get());
    assert!(app.renderer().to_plain_text().contains("│*Btn:1"));

    // Pressing Enter while button is focused triggers another increment.
    assert!(app.handle_input(TerminalInput::Key {
        key: Key::Enter,
        modifiers: Modifiers::default(),
    }));
    assert_eq!(clicks.get(), 2);
    assert!(app.renderer().to_plain_text().contains("│*Btn:2"));

    // 2. Click inside Input A (col=2, row=2) -> blurs button, focuses Input A.
    assert!(app.handle_input(TerminalInput::Click {
        col: 2,
        row: 2,
        button: PointerButton::Left,
    }));
    assert!(first_focused.get());
    assert!(!btn_focused.get());
    assert_eq!(
        app.renderer().buffer().get(0, 1).unwrap().fg,
        Some(Color::rgb(80, 200, 255))
    );

    // Type CJK + ASCII + Backspace into Input A.
    for ch in ["买", "牛", "X"] {
        assert!(app.handle_input(TerminalInput::Key {
            key: Key::Character(ch.into()),
            modifiers: Modifiers::default(),
        }));
    }
    assert!(app.handle_input(TerminalInput::Key {
        key: Key::Backspace,
        modifiers: Modifiers::default(),
    }));
    assert_eq!(first_val.get(), "买牛");
    assert!(app.renderer().to_plain_text().contains("│>A:买牛"));

    // 3. Press Tab -> switches focus to Input B, then type "OK".
    assert!(app.handle_input(TerminalInput::Key {
        key: Key::Tab,
        modifiers: Modifiers::default(),
    }));
    assert!(!first_focused.get());
    assert!(second_focused.get());

    for ch in ["O", "K"] {
        assert!(app.handle_input(TerminalInput::Key {
            key: Key::Character(ch.into()),
            modifiers: Modifiers::default(),
        }));
    }
    assert_eq!(second_val.get(), "OK");
    let frame_20x10 = app.renderer().to_plain_text();
    assert!(frame_20x10.contains("│ A:买牛"));
    assert!(frame_20x10.contains("│>B:OK"));

    // 4. Press Shift+Tab -> returns focus to Input A.
    assert!(app.handle_input(TerminalInput::Key {
        key: Key::Tab,
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    }));
    assert!(first_focused.get());
    assert!(!second_focused.get());

    // 5. Click non-focusable header row (col=1, row=0) -> clears focus.
    assert!(app.handle_input(TerminalInput::Click {
        col: 1,
        row: 0,
        button: PointerButton::Left,
    }));
    assert_eq!(app.runtime().focused_widget(), None);
    assert!(!first_focused.get());

    // 6. Click out-of-bounds coordinates -> keeps focus cleared without panicking.
    assert!(!app.handle_input(TerminalInput::Click {
        col: 99,
        row: 99,
        button: PointerButton::Left,
    }));
    assert_eq!(app.runtime().focused_widget(), None);

    // 7. Resize to narrower viewport (12x10) -> recomputes layout and resizes CellBuffer cleanly.
    assert!(app.handle_input(TerminalInput::Resize { cols: 12, rows: 10 }));
    assert_eq!(app.viewport(), Size::new(12.0, 10.0));
    assert_eq!(app.renderer().buffer().width(), 12);
    assert_eq!(app.renderer().buffer().height(), 10);
    assert_eq!(
        app.layout()
            .geometry(app.runtime().widget_tree().unwrap().root_id())
            .unwrap()
            .rect
            .width,
        12.0
    );

    let expected_12x10 = [
        "表单        ",
        "┌──────────┐",
        "│ A:买牛   │",
        "└──────────┘",
        "┌──────────┐",
        "│ B:OK     │",
        "└──────────┘",
        "┌──────────┐",
        "│ Btn:2    │",
        "└──────────┘",
    ]
    .join("\n");
    assert_eq!(app.renderer().to_plain_text(), expected_12x10);

    // 8. Zero-size resize never panics.
    assert!(app.handle_input(TerminalInput::Resize { cols: 0, rows: 0 }));
    assert_eq!(app.renderer().to_plain_text(), "");
}
