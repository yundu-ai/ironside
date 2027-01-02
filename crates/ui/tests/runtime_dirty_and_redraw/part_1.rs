use super::*;

#[test]
fn desktop_app_redraws_on_hover_scrollbar_drag_and_transition_frames() {
    let mut app = DesktopApp::new(HoverTransitionAndScrollHost, Size::new(320.0, 240.0), 1.0);
    assert!(app.take_scene_if_needed().is_some());
    assert!(!app.needs_redraw());

    // Hover onto HoverTarget (x=30, y=20): must mark needs_redraw and start transition.
    assert!(app.handle_physical_pointer(
        PointerEventKind::Move,
        30.0,
        20.0,
        PointerButton::Left,
        PointerType::Mouse,
        Modifiers::default(),
    ));
    assert!(app.needs_redraw());
    assert!(app.take_scene_if_needed().is_some());
    assert!(app.runtime().has_active_transitions());

    // Mid-transition frame at 100ms MUST set needs_redraw = true and produce interpolated color!
    assert!(app.advance_time(Duration::from_millis(100)));
    assert!(app.needs_redraw());
    let mid_scene = app
        .take_scene_if_needed()
        .expect("mid-transition frame must not be skipped");
    assert!(mid_scene.draw_calls.iter().any(|dc| matches!(
        dc,
        DrawCall::Rectangle { color, .. } if color.r > 80 && color.r < 160
    )));

    // Completion frame at 200ms renders target hover color; later idle frame stays clean.
    assert!(app.advance_time(Duration::from_millis(200)));
    assert!(app.needs_redraw());
    let end_scene = app.take_scene_if_needed().expect("completion frame");
    assert!(end_scene.draw_calls.iter().any(|dc| matches!(
        dc,
        DrawCall::Rectangle { color, .. } if *color == Color::rgb(220, 40, 60)
    )));
    assert!(!app.advance_time(Duration::from_millis(250)));
    assert!(!app.needs_redraw());

    // Drag scrollbar on the list (located at y=40..140, width=200 -> track around x=196).
    let root_id = app.runtime().widget_tree().unwrap().root_id();
    let list_id = app.runtime().get_widget(root_id).unwrap().children()[1];
    let list_rect = app.layout().geometry(list_id).unwrap().rect;
    let bar_x = f64::from(list_rect.x + list_rect.width - 2.0);
    let bar_y = f64::from(list_rect.y + 4.0);

    assert!(app.handle_physical_pointer(
        PointerEventKind::Down,
        bar_x,
        bar_y,
        PointerButton::Left,
        PointerType::Mouse,
        Modifiers::default(),
    ));
    assert!(app.needs_redraw());
    let _ = app.take_scene_if_needed();

    assert!(app.handle_physical_pointer(
        PointerEventKind::Move,
        bar_x,
        bar_y + 45.0,
        PointerButton::Left,
        PointerType::Mouse,
        Modifiers::default(),
    ));
    assert!(app.needs_redraw());
    assert!(app.runtime().scroll_offset(list_id).y > 0.0);
    let _ = app.take_scene_if_needed();

    assert!(app.handle_physical_pointer(
        PointerEventKind::Up,
        bar_x,
        bar_y + 45.0,
        PointerButton::Left,
        PointerType::Mouse,
        Modifiers::default(),
    ));
    assert!(app.needs_redraw());
}

#[test]
fn desktop_app_outside_pointer_dismisses_dialog_popover_menu_combobox_and_datepicker() {
    let dialog_open = Signal::new(true);
    let popover_open = Signal::new(false);
    let menu_open = Signal::new(false);
    let combo_open = Signal::new(false);
    let date_open = Signal::new(false);
    let behind_clicks = Rc::new(RefCell::new(0usize));

    let mut app = DesktopApp::new(
        OutsideDismissHarness {
            dialog_open,
            popover_open,
            menu_open,
            combo_open,
            date_open,
            behind_clicks: Rc::clone(&behind_clicks),
        },
        Size::new(640.0, 480.0),
        1.0,
    );
    let _ = app.take_scene_if_needed();

    // 1. Dialog outside click at top-left (10, 10) dismisses dialog and does NOT click Behind button.
    assert!(app.handle_physical_click(10.0, 10.0, PointerButton::Left));
    assert!(!dialog_open.get());
    assert_eq!(*behind_clicks.borrow(), 0);
    assert!(app.needs_redraw());
    let _ = app.take_scene_if_needed();

    // 2. Popover outside click at far corner (620, 460) dismisses popover.
    popover_open.set(true);
    assert!(app.flush_external_updates());
    let _ = app.take_scene_if_needed();
    assert!(app.handle_physical_click(620.0, 460.0, PointerButton::Left));
    assert!(!popover_open.get());
    assert!(app.needs_redraw());
    let _ = app.take_scene_if_needed();

    // 3. DropdownMenu outside click dismisses menu.
    menu_open.set(true);
    assert!(app.flush_external_updates());
    let _ = app.take_scene_if_needed();
    assert!(app.handle_physical_click(10.0, 460.0, PointerButton::Left));
    assert!(!menu_open.get());
    assert!(app.needs_redraw());
    let _ = app.take_scene_if_needed();

    // 4. ComboBox outside click dismisses dropdown.
    combo_open.set(true);
    assert!(app.flush_external_updates());
    let _ = app.take_scene_if_needed();
    assert!(app.handle_physical_click(620.0, 460.0, PointerButton::Left));
    assert!(!combo_open.get());
    assert!(app.needs_redraw());
    let _ = app.take_scene_if_needed();

    // 5. DatePicker outside click dismisses calendar popup.
    date_open.set(true);
    assert!(app.flush_external_updates());
    let _ = app.take_scene_if_needed();
    assert!(app.handle_physical_click(620.0, 460.0, PointerButton::Left));
    assert!(!date_open.get());
    assert!(app.needs_redraw());
}

#[test]
fn desktop_app_code_editor_consumes_tab_and_maps_scrolled_clicks_accurately() {
    let lines: String = (0..20)
        .map(|i| format!("line_{i:02}_abcdef"))
        .collect::<Vec<_>>()
        .join("\n");
    let code = Signal::new(TextEditor::with_text(lines.clone()));
    let multiline = Signal::new(TextEditor::with_text(lines));

    let mut app = DesktopApp::new(
        CodeEditorAndButtonApp { code, multiline },
        Size::new(400.0, 320.0),
        1.0,
    );
    let _ = app.take_scene_if_needed();

    let root = app.runtime().widget_tree().unwrap().root_id();
    let root_children = app.runtime().get_widget(root).unwrap().children().to_vec();
    let editor_id = root_children[0];
    let button_id = root_children[1];
    let multiline_id = root_children[2];

    // Focus CodeEditor at byte 0 and press Tab / Shift+Tab through DesktopApp::handle_keyboard.
    app.runtime_mut().set_focus(Some(editor_id)).unwrap();
    let mut ed = code.get();
    ed.set_cursor_at_byte(0, false);
    code.set(ed);
    app.flush_external_updates();

    assert!(app.handle_keyboard(Key::Tab, Modifiers::default()));
    assert_eq!(app.runtime().focused_widget(), Some(editor_id));
    assert!(code.get().text.starts_with("  line_00"));

    assert!(app.handle_keyboard(
        Key::Tab,
        Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    ));
    assert_eq!(app.runtime().focused_widget(), Some(editor_id));
    assert!(code.get().text.starts_with("line_00"));

    // Ctrl+Tab is not consumed by CodeEditor -> moves focus to NextBtn.
    assert!(app.handle_keyboard(
        Key::Tab,
        Modifiers {
            ctrl: true,
            ..Modifiers::default()
        },
    ));
    assert_eq!(app.runtime().focused_widget(), Some(button_id));

    // Scroll CodeEditor down via wheel, then click near its top viewport edge.
    let ed_rect = app.layout().geometry(editor_id).unwrap().rect;
    assert!(app.handle_physical_wheel(
        f64::from(ed_rect.x + 60.0),
        f64::from(ed_rect.y + 20.0),
        ScrollDelta::Pixels(0.0, 126.0),
        Modifiers::default(),
    ));
    assert!(app.runtime().scroll_offset(editor_id).y > 100.0);

    app.handle_physical_click(
        f64::from(ed_rect.x + 60.0),
        f64::from(ed_rect.y + 18.0),
        PointerButton::Left,
    );
    let cursor = code.get().cursor_position;
    let clicked_line = code.get().text[..cursor].matches('\n').count();
    assert!(
        clicked_line >= 5,
        "expected click on scrolled CodeEditor to land on scrolled-in line (>= 5), got line {clicked_line}"
    );

    // Same check for scrolled multiline TextInput.
    let ml_rect = app.layout().geometry(multiline_id).unwrap().rect;
    assert!(app.handle_physical_wheel(
        f64::from(ml_rect.x + 20.0),
        f64::from(ml_rect.y + 20.0),
        ScrollDelta::Pixels(0.0, 110.0),
        Modifiers::default(),
    ));
    assert!(app.runtime().scroll_offset(multiline_id).y > 80.0);

    app.handle_physical_click(
        f64::from(ml_rect.x + 20.0),
        f64::from(ml_rect.y + 14.0),
        PointerButton::Left,
    );
    let ml_cursor = multiline.get().cursor_position;
    let ml_line = multiline.get().text[..ml_cursor].matches('\n').count();
    assert!(
        ml_line >= 4,
        "expected click on scrolled multiline TextInput to land on scrolled-in line (>= 4), got line {ml_line}"
    );
}

#[test]
fn desktop_app_tooltip_waits_for_hover_delay_and_cancels_on_leave() {
    let visible = Signal::new(false);
    let mut app = DesktopApp::new(TooltipDelayHost { visible }, Size::new(300.0, 200.0), 1.0);
    let _ = app.take_scene_if_needed();

    // Enter trigger at t=0: must NOT pop up immediately (0ms), and must schedule a deadline.
    app.handle_physical_pointer(
        PointerEventKind::Move,
        20.0,
        15.0,
        PointerButton::Left,
        PointerType::Mouse,
        Modifiers::default(),
    );
    assert!(
        !visible.get(),
        "Tooltip must not pop up immediately on Enter"
    );
    assert_eq!(app.next_deadline(), Some(Duration::from_millis(300)));

    // At t=150ms: still hidden.
    assert!(!app.advance_time(Duration::from_millis(150)));
    assert!(!visible.get());

    // Leave trigger at t=150ms -> timer cancelled; advancing to t=500ms must keep tooltip hidden.
    app.handle_physical_pointer(
        PointerEventKind::Move,
        20.0,
        50.0,
        PointerButton::Left,
        PointerType::Mouse,
        Modifiers::default(),
    );
    assert_eq!(app.next_deadline(), None);
    assert!(!app.advance_time(Duration::from_millis(500)));
    assert!(!visible.get());

    // Re-enter at t=500ms -> deadline at t=800ms -> pops up and triggers redraw at t=800ms.
    app.handle_physical_pointer(
        PointerEventKind::Move,
        20.0,
        15.0,
        PointerButton::Left,
        PointerType::Mouse,
        Modifiers::default(),
    );
    assert!(!visible.get());
    assert_eq!(app.next_deadline(), Some(Duration::from_millis(800)));

    assert!(app.advance_time(Duration::from_millis(800)));
    assert!(visible.get());
    assert!(app.needs_redraw());
    let scene = app.take_scene_if_needed().expect("tooltip scene");
    assert!(scene.draw_calls.iter().any(|dc| matches!(
        dc,
        DrawCall::Text { text, .. } if text == "Delayed Hint"
    )));
}

#[test]
fn terminal_app_wheel_scrolls_hit_tests_overlays_and_dismisses_on_outside_click() {
    let pop_open = Signal::new(true);
    let clicked_item = Signal::new(None);
    let mut app = TerminalApp::new(
        TerminalScrollAndOverlayHost {
            pop_open,
            clicked_item,
        },
        30,
        10,
        TerminalColorMode::TrueColor,
    );

    // Clicking outside open popover at (28, 9) must dismiss popover and re-render.
    assert!(app.handle_input(TerminalInput::Click {
        col: 28,
        row: 9,
        button: PointerButton::Left,
    }));
    assert!(!pop_open.get());
    assert!(app.runtime().overlay_stack().is_empty());

    // Scroll down 3 rows inside the 4-row scrollable list -> scroll_offset.y == 3.0.
    let root = app.runtime().widget_tree().unwrap().root_id();
    let list_id = app.runtime().get_widget(root).unwrap().children()[0];
    assert!(app.handle_input(TerminalInput::Scroll {
        col: 2,
        row: 1,
        delta_y: 3,
    }));
    assert!(
        (app.runtime().scroll_offset(list_id).y - 3.0).abs() < 1e-3,
        "expected terminal scroll_offset.y == 3.0, got {}",
        app.runtime().scroll_offset(list_id).y
    );

    // Clicking row 0 of the scrolled list must hit Item3 (not Item0!).
    assert!(app.handle_input(TerminalInput::Click {
        col: 2,
        row: 0,
        button: PointerButton::Left,
    }));
    let _ = app.handle_input(TerminalInput::PointerUp {
        col: 2,
        row: 0,
        button: PointerButton::Left,
    });
    assert_eq!(clicked_item.get(), Some(3));

    // Verify Button hover in TerminalApp triggers redraw via INTERACTION_STATE dirty flag.
    let tree = app.runtime().widget_tree().unwrap();
    let mut has_text = false;
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        let w = tree.get(id).unwrap();
        if matches!(w.kind(), WidgetKind::Text(t) if t == "Item4") {
            has_text = true;
        }
        stack.extend(w.children().iter().copied());
    }
    assert!(has_text);
    assert!(app.handle_input(TerminalInput::PointerMove { col: 2, row: 1 }));
}
