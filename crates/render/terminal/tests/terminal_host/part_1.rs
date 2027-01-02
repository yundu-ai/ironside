use super::*;

#[test]
fn map_crossterm_event_maps_key_presses_modifiers_backtab_and_ignores_release() {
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
        Some(TerminalInput::Key {
            key: Key::Character("a".into()),
            modifiers: Modifiers::default(),
        })
    );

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

    assert_eq!(
        map_crossterm_event(key_event(
            KeyCode::F(1),
            KeyModifiers::NONE,
            KeyEventKind::Press,
        )),
        Some(TerminalInput::Key {
            key: Key::F(1),
            modifiers: Modifiers::default(),
        })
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

    assert_eq!(
        map_crossterm_event(mouse_event(MouseEventKind::Up(MouseButton::Left), 12, 5)),
        Some(TerminalInput::PointerUp {
            col: 12,
            row: 5,
            button: PointerButton::Left,
        })
    );
    assert_eq!(
        map_crossterm_event(mouse_event(MouseEventKind::Moved, 4, 2)),
        Some(TerminalInput::PointerMove { col: 4, row: 2 })
    );
    assert_eq!(
        map_crossterm_event(mouse_event(MouseEventKind::ScrollUp, 4, 2)),
        Some(TerminalInput::Scroll {
            col: 4,
            row: 2,
            delta_y: -1,
        })
    );
    assert_eq!(
        map_crossterm_event(CrosstermEvent::Paste("pasted".into())),
        Some(TerminalInput::Paste("pasted".into()))
    );

    assert_eq!(
        map_crossterm_event(CrosstermEvent::Resize(80, 24)),
        Some(TerminalInput::Resize { cols: 80, rows: 24 })
    );

    assert_eq!(map_crossterm_event(CrosstermEvent::FocusGained), None);
    assert_eq!(map_crossterm_event(CrosstermEvent::FocusLost), None);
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
            first_val,
            first_focused,
            second_val,
            second_focused,
            clicks,
            btn_focused,
        },
        20,
        10,
        TerminalColorMode::TrueColor,
    );

    assert_eq!(app.viewport(), Size::new(20.0, 10.0));
    assert_eq!(app.renderer().buffer().width(), 20);
    assert_eq!(app.renderer().buffer().height(), 10);
    assert_eq!(app.runtime().focused_widget(), None);

    assert!(!app.handle_input(TerminalInput::Key {
        key: Key::Character("z".into()),
        modifiers: Modifiers::default(),
    }));
    assert_eq!(first_val.get(), "");

    assert!(app.handle_input(TerminalInput::Click {
        col: 3,
        row: 8,
        button: PointerButton::Left,
    }));
    assert_eq!(clicks.get(), 1);
    assert!(btn_focused.get());
    assert!(app.renderer().to_plain_text().contains("│*Btn:1"));

    assert!(app.handle_input(TerminalInput::Key {
        key: Key::Enter,
        modifiers: Modifiers::default(),
    }));
    assert_eq!(clicks.get(), 2);
    assert!(app.renderer().to_plain_text().contains("│*Btn:2"));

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

    assert!(app.handle_input(TerminalInput::Key {
        key: Key::Tab,
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    }));
    assert!(first_focused.get());
    assert!(!second_focused.get());

    assert!(app.handle_input(TerminalInput::Click {
        col: 1,
        row: 0,
        button: PointerButton::Left,
    }));
    assert_eq!(app.runtime().focused_widget(), None);
    assert!(!first_focused.get());

    assert!(!app.handle_input(TerminalInput::Click {
        col: 99,
        row: 99,
        button: PointerButton::Left,
    }));
    assert_eq!(app.runtime().focused_widget(), None);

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

    assert!(app.handle_input(TerminalInput::Resize { cols: 0, rows: 0 }));
    assert_eq!(app.renderer().to_plain_text(), "");
}
