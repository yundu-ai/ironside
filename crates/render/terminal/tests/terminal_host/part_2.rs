use super::*;

#[test]
fn escape_handling_rich_text_cell_layout_hardware_cursor_and_diff_flush() {
    use ironside_core::rich_text::TextSpan;
    use ironside_core::style::{CaretShape, TextModifiers};
    use ironside_render_terminal::{ANSI_BSU, ANSI_ESU, TerminalCursor};

    struct RichCursorApp {
        modal_open: Signal<bool>,
    }

    impl Component for RichCursorApp {
        fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
            ctx.set_focusable(true);
            let modal_open = self.modal_open;
            ctx.on_event(move |ev| match ev {
                Event::Keyboard(KeyboardEvent {
                    key: Key::Escape, ..
                }) if modal_open.get() => {
                    modal_open.set(false);
                    EventPropagation::Stop
                }
                _ => EventPropagation::Continue,
            });

            let status = if self.modal_open.get() {
                "OPEN"
            } else {
                "IDLE"
            };
            WidgetNode::container(vec![
                WidgetNode::rich_text(vec![
                    TextSpan::plain("状态:").dim(),
                    TextSpan::plain(status)
                        .bold()
                        .underline()
                        .color(Color::rgb(80, 220, 140)),
                ])
                .with_style(Style {
                    color: Some(Color::white()),
                    height: Some(1.0),
                    ..Style::empty()
                }),
                WidgetNode::container(vec![
                    WidgetNode::text("> hi").with_style(Style {
                        color: Some(Color::white()),
                        ..Style::empty()
                    }),
                    WidgetNode::container(vec![]).with_style(Style {
                        width: Some(1.0),
                        height: Some(1.0),
                        caret_shape: Some(CaretShape::Bar),
                        ..Style::empty()
                    }),
                ])
                .with_style(Style {
                    layout: Some(LayoutMode::Flex(FlexLayout::row())),
                    height: Some(1.0),
                    ..Style::empty()
                }),
            ])
            .with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout::column())),
                ..Style::empty()
            })
        }
    }

    let modal_open = signal(true);
    let mut app = TerminalApp::new(
        RichCursorApp { modal_open },
        20,
        4,
        TerminalColorMode::TrueColor,
    );
    app.focus_next();

    // RichText spans advance by terminal cell width: "状态:" (5 cols) + "OPEN" (4 cols).
    assert_eq!(
        app.to_plain_text().lines().next().unwrap(),
        "状态:OPEN           "
    );
    assert_eq!(
        app.renderer().buffer().get(0, 0).unwrap().modifiers,
        TextModifiers::DIM
    );
    assert_eq!(
        app.renderer().buffer().get(5, 0).unwrap().modifiers,
        TextModifiers::BOLD.union(TextModifiers::UNDERLINE)
    );
    assert_eq!(
        app.cursor(),
        Some(TerminalCursor {
            col: 4,
            row: 1,
            shape: CaretShape::Bar,
        })
    );

    // First diff flush emits full frame wrapped in DEC Mode 2026 BSU/ESU + DECSCUSR bar cursor.
    let first = app.flush_ansi_diff(true);
    assert!(first.starts_with(ANSI_BSU));
    assert!(first.ends_with(ANSI_ESU));
    assert!(first.contains("\x1b[5 q"));
    assert!(first.contains("\x1b[2;5H"));
    assert!(app.flush_ansi_diff(true).is_empty());

    // First Esc is consumed by the component (closes modal) -> handled == true!
    let outcome1 = app.handle_input_with_outcome(TerminalInput::Key {
        key: Key::Escape,
        modifiers: Modifiers::default(),
    });
    assert!(outcome1.handled);
    assert!(outcome1.rendered);
    assert!(!modal_open.get());

    // Incremental diff touches ONLY the changed status cells ("IDLE"), never row 1!
    let diff = app.flush_ansi_diff(true);
    assert!(diff.contains("IDLE"));
    assert!(!diff.contains("状态:"));
    assert!(!diff.contains("> hi"));

    // Second Esc is NOT consumed -> handled == false (allows host CtrlCOrUnhandledEsc exit).
    let outcome2 = app.handle_input_with_outcome(TerminalInput::Key {
        key: Key::Escape,
        modifiers: Modifiers::default(),
    });
    assert!(!outcome2.handled);
}
