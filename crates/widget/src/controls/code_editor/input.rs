//! Keyboard editing command dispatch and auto-indentation helpers for [`super::CodeEditor`].

use ironside_core::component::{Clipboard, ClipboardText, Key, Modifiers};
use ironside_core::text::TextEditor;
use ironside_engine::runtime::{EditCommand, Keymap};
use ironside_reactivity::Signal;

use super::render;

#[allow(clippy::too_many_arguments)]
pub(super) fn handle_code_key(
    ed: &mut TextEditor,
    key: &Key,
    modifiers: Modifiers,
    keymap: &Keymap,
    clipboard: &dyn Clipboard,
    tab_size: usize,
    font_size: f32,
    preferred_x_sig: &Signal<Option<f32>>,
) -> bool {
    let no_cmd = !modifiers.ctrl && !modifiers.alt && !modifiers.meta;
    if matches!(key, Key::Tab) && no_cmd {
        preferred_x_sig.set(None);
        if modifiers.shift {
            unindent_current_line(ed, tab_size);
        } else {
            ed.insert(&" ".repeat(tab_size));
        }
        return true;
    }
    if let Some(cmd) = keymap.resolve(key, modifiers) {
        preferred_x_sig.set(None);
        match cmd {
            EditCommand::SelectAll => ed.select_all(),
            EditCommand::Copy => {
                if let Some(sel) = ed.selected_text() {
                    clipboard.write_text(sel);
                }
            }
            EditCommand::Cut => {
                if let Some(sel) = ed.selected_text() {
                    clipboard.write_text(sel);
                    ed.delete_backward();
                }
            }
            EditCommand::Paste => {
                if let ClipboardText::Ready(Some(p)) = clipboard.read_text() {
                    ed.insert(&p);
                }
            }
            EditCommand::Undo => {
                ed.undo();
            }
            EditCommand::Redo => {
                ed.redo();
            }
            EditCommand::MoveLeft => ed.move_left(false),
            EditCommand::MoveRight => ed.move_right(false),
            EditCommand::SelectLeft => ed.move_left(true),
            EditCommand::SelectRight => ed.move_right(true),
            EditCommand::MoveWordLeft => ed.move_word_left(false),
            EditCommand::MoveWordRight => ed.move_word_right(false),
            EditCommand::SelectWordLeft => ed.move_word_left(true),
            EditCommand::SelectWordRight => ed.move_word_right(true),
            EditCommand::MoveLineStart => ed.move_line_start(false),
            EditCommand::MoveLineEnd => ed.move_line_end(false),
            EditCommand::SelectLineStart => ed.move_line_start(true),
            EditCommand::SelectLineEnd => ed.move_line_end(true),
            EditCommand::DeleteBackward => ed.delete_backward(),
            EditCommand::DeleteForward => ed.delete_forward(),
            EditCommand::DeleteWordBackward => ed.delete_word_backward(),
            EditCommand::DeleteWordForward => ed.delete_word_forward(),
            EditCommand::NewLine | EditCommand::Submit => {
                insert_auto_indented_newline(ed, tab_size)
            }
            _ => return false,
        }
        return true;
    }
    match key {
        Key::ArrowUp => {
            render::move_vertically(ed, preferred_x_sig, -1, font_size, modifiers.shift);
            return true;
        }
        Key::ArrowDown => {
            render::move_vertically(ed, preferred_x_sig, 1, font_size, modifiers.shift);
            return true;
        }
        Key::Space if no_cmd => ed.insert(" "),
        Key::Character(ch) if no_cmd => ed.insert(ch),
        _ => return false,
    }
    preferred_x_sig.set(None);
    true
}

fn insert_auto_indented_newline(ed: &mut TextEditor, tab_size: usize) {
    let pos = ed.cursor_position.min(ed.text.len());
    let line_start = ed.text[..pos].rfind('\n').map_or(0, |i| i + 1);
    let prefix = &ed.text[line_start..pos];
    let mut indent: String = prefix
        .chars()
        .take_while(|c| *c == ' ' || *c == '\t')
        .collect();
    if prefix.trim_end().ends_with(['{', '[']) {
        indent.push_str(&" ".repeat(tab_size));
    }
    ed.insert(&format!("\n{indent}"));
}

fn unindent_current_line(ed: &mut TextEditor, tab_size: usize) {
    let pos = ed.cursor_position.min(ed.text.len());
    let line_start = ed.text[..pos].rfind('\n').map_or(0, |i| i + 1);
    let remove = ed.text[line_start..]
        .bytes()
        .take(tab_size)
        .take_while(|&b| b == b' ')
        .count();
    if remove == 0 {
        return;
    }
    let next_cursor = pos.saturating_sub(remove).max(line_start);
    ed.set_cursor_at_byte(line_start, false);
    ed.set_cursor_at_byte(line_start + remove, true);
    ed.delete_backward();
    ed.set_cursor_at_byte(next_cursor, false);
}
