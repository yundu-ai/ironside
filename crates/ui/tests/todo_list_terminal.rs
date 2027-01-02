use ironside_ui::todo_app::{TodoApp, TodoState};
use ironside_ui::{
    CellBuffer, Color, Key, KeyModifiers, PointerButton, TerminalApp, TerminalColorMode,
    TerminalInput,
};

fn key(k: Key) -> TerminalInput {
    TerminalInput::Key {
        key: k,
        modifiers: KeyModifiers::default(),
    }
}

fn type_str(app: &mut TerminalApp, text: &str) {
    for ch in text.chars() {
        app.handle_input(key(Key::Character(ch.to_string())));
    }
}

fn click(col: u16, row: u16) -> TerminalInput {
    TerminalInput::Click {
        col,
        row,
        button: PointerButton::Left,
    }
}

fn find_text_cell(buffer: &CellBuffer, needle: &str) -> Option<(u16, u16)> {
    let needle_chars: Vec<char> = needle.chars().collect();
    if needle_chars.is_empty() {
        return None;
    }

    for row in 0..buffer.height() {
        let mut cells: Vec<(usize, char)> = Vec::new();
        for col in 0..buffer.width() {
            let cell = buffer.get(col, row)?;
            if !cell.continuation {
                cells.push((col, cell.ch));
            }
        }
        for window in cells.windows(needle_chars.len()) {
            if window
                .iter()
                .zip(needle_chars.iter())
                .all(|((_, ch), expected)| ch == expected)
            {
                return Some((window[0].0 as u16, row as u16));
            }
        }
    }
    None
}

#[test]
fn terminal_todo_list_end_to_end_add_toggle_filter_delete_and_resize() {
    let state = TodoState::new();
    let mut app = TerminalApp::new(
        TodoApp::with_state(state.clone()),
        80,
        24,
        TerminalColorMode::TrueColor,
    );
    app.focus_next();

    let initial_plain = app.renderer().to_plain_text();
    assert!(initial_plain.contains("Ironside Todo List"));
    assert!(initial_plain.contains("待办: 0"));
    assert!(initial_plain.contains("(暂无匹配待办)"));

    type_str(&mut app, "Write tests");
    assert!(app.renderer().to_plain_text().contains("❯ Write tests"));
    assert!(
        app.cursor().is_some(),
        "focused TodoInput must expose hardware terminal cursor"
    );
    app.handle_input(key(Key::Enter));

    let after_first = app.renderer().to_plain_text();
    assert!(after_first.contains("[ ] Write tests"));
    assert!(after_first.contains("待办: 1"));

    type_str(&mut app, "买牛奶糖");
    app.handle_input(key(Key::Backspace));
    assert!(app.renderer().to_plain_text().contains("❯ 买牛奶"));
    assert!(app.renderer().to_plain_text().contains('╭'));

    let (add_col, add_row) =
        find_text_cell(app.renderer().buffer(), "[+ 添加]").expect("Add button visible");
    app.handle_input(click(add_col, add_row));

    let after_second = app.renderer().to_plain_text();
    assert!(after_second.contains("[ ] 买牛奶"));
    assert!(after_second.contains("待办: 2"));

    let (milk_col, milk_row) =
        find_text_cell(app.renderer().buffer(), "[ ] 买牛奶").expect("milk item visible");
    let right_border_col = app.renderer().buffer().width() - 2;
    assert_eq!(
        app.renderer()
            .buffer()
            .get(right_border_col, usize::from(milk_row))
            .map(|c| c.ch),
        Some('│')
    );

    app.handle_input(click(milk_col, milk_row));
    let after_toggle = app.renderer().to_plain_text();
    assert!(after_toggle.contains("[x] 买牛奶"));
    assert!(after_toggle.contains("待办: 1"));

    let (done_col, done_row) =
        find_text_cell(app.renderer().buffer(), "[x] 买牛奶").expect("completed milk visible");
    assert_eq!(
        app.renderer()
            .buffer()
            .get(usize::from(done_col), usize::from(done_row))
            .and_then(|c| c.fg),
        Some(Color::rgb(100, 220, 140))
    );

    let (active_col, active_row) =
        find_text_cell(app.renderer().buffer(), "[未完成 Active]").expect("Active filter visible");
    app.handle_input(click(active_col, active_row));
    let active_plain = app.renderer().to_plain_text();
    assert!(active_plain.contains("[ ] Write tests"));
    assert!(!active_plain.contains("买牛奶"));

    let (done_filter_col, done_filter_row) =
        find_text_cell(app.renderer().buffer(), "[已完成 Done]").expect("Done filter visible");
    app.handle_input(click(done_filter_col, done_filter_row));
    let done_plain = app.renderer().to_plain_text();
    assert!(done_plain.contains("[x] 买牛奶"));
    assert!(!done_plain.contains("Write tests"));

    let (all_col, all_row) =
        find_text_cell(app.renderer().buffer(), "[全部 All]").expect("All filter visible");
    app.handle_input(click(all_col, all_row));
    let all_plain = app.renderer().to_plain_text();
    assert!(all_plain.contains("[ ] Write tests"));
    assert!(all_plain.contains("[x] 买牛奶"));

    let (_, milk_row_again) =
        find_text_cell(app.renderer().buffer(), "[x] 买牛奶").expect("milk row visible");
    let del_col = (0..app.renderer().buffer().width())
        .find(|&c| {
            app.renderer()
                .buffer()
                .get(c, usize::from(milk_row_again))
                .map(|cell| cell.ch)
                == Some('[')
                && app
                    .renderer()
                    .buffer()
                    .get(c + 1, usize::from(milk_row_again))
                    .map(|cell| cell.ch)
                    == Some('删')
        })
        .expect("delete button on milk row") as u16;
    app.handle_input(click(del_col, milk_row_again));

    let after_delete = app.renderer().to_plain_text();
    assert!(!after_delete.contains("买牛奶"));
    assert!(after_delete.contains("[ ] Write tests"));
    assert_eq!(state.items().len(), 1);

    app.handle_input(TerminalInput::Resize { cols: 64, rows: 16 });
    assert_eq!(app.renderer().buffer().width(), 64);
    assert_eq!(app.renderer().buffer().height(), 16);
    let resized_plain = app.renderer().to_plain_text();
    assert!(resized_plain.contains("Ironside Todo List"));
    assert!(resized_plain.contains("[ ] Write tests"));
    assert!(app.renderer().to_ansi_string().contains("\x1b[38;2;"));
}
