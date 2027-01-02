use super::*;

#[test]
fn desktop_app_tab_skips_disabled_controls_and_scrolls_focus_into_view() {
    let mut app = DesktopApp::new(ScrollableDisabledButtonsApp, Size::new(200.0, 90.0), 1.0);
    let _ = app.take_scene_if_needed();

    let root = app.runtime().widget_tree().unwrap().root_id();
    let btns = app.runtime().get_widget(root).unwrap().children().to_vec();
    app.runtime_mut().set_disabled(btns[1], true);
    app.runtime_mut().set_disabled(btns[2], true);
    let _ = app.flush_external_updates();
    let _ = app.take_scene_if_needed();

    // First Tab -> Btn0.
    assert!(app.handle_keyboard(Key::Tab, Modifiers::default()));
    assert_eq!(app.runtime().focused_widget(), Some(btns[0]));
    assert!(app.needs_redraw());
    let _ = app.take_scene_if_needed();

    // Second Tab skips disabled Btn1 & Btn2 -> Btn3 (offscreen) and scrolls container into view.
    assert!(app.handle_keyboard(Key::Tab, Modifiers::default()));
    assert_eq!(app.runtime().focused_widget(), Some(btns[3]));
    assert!(
        app.runtime().scroll_offset(root).y > 0.0,
        "expected DesktopApp Tab focus change to scroll offscreen button into view"
    );
    assert!(app.needs_redraw());
}

#[test]
fn terminal_app_code_editor_consumes_tab_for_indentation() {
    let code = Signal::new(TextEditor::with_text("let a = 1;"));
    let mut app = TerminalApp::new(
        CodeEditor::new(code).tab_size(2),
        40,
        10,
        TerminalColorMode::TrueColor,
    );
    app.focus_next();
    let mut ed = code.get();
    ed.set_cursor_at_byte(0, false);
    code.set(ed);
    let _ = app.flush_frame();

    let outcome = app.handle_input_with_outcome(TerminalInput::Key {
        key: Key::Tab,
        modifiers: Modifiers::default(),
    });
    assert!(outcome.handled);
    assert!(outcome.rendered);
    assert_eq!(code.get().text, "  let a = 1;");
}
