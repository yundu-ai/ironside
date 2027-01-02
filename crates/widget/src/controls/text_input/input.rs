//! Keyboard editing command dispatch for [`super::TextInput`].

use ironside_core::component::{Clipboard, ClipboardText, Key, KeyboardEvent};
use ironside_core::text::TextEditor;
use ironside_engine::runtime::{EditCommand, Keymap};
use ironside_reactivity::Signal;

use super::{TextInputMode, render};

pub(super) struct KeyOutcome {
    pub(super) handled: bool,
    pub(super) changed_text: Option<String>,
    pub(super) submitted_text: Option<String>,
}

#[allow(clippy::too_many_arguments)]
pub(super) fn handle_keyboard_event(
    ed: &mut TextEditor,
    kb: &KeyboardEvent,
    mode: TextInputMode,
    readonly: bool,
    font_size: f32,
    inner_width: f32,
    keymap: &Keymap,
    clipboard: &dyn Clipboard,
    scroll_x_sig: &Signal<usize>,
    preferred_x_sig: &Signal<Option<f32>>,
) -> KeyOutcome {
    let before_text = ed.text.clone();
    let mut submitted = false;
    let mut keep_preferred_x = false;

    if let Some(cmd) = keymap.resolve(&kb.key, kb.modifiers) {
        match cmd {
            EditCommand::SelectAll => ed.select_all(),
            EditCommand::Copy => {
                if mode != TextInputMode::Password
                    && let Some(sel) = ed.selected_text()
                {
                    clipboard.write_text(sel);
                }
            }
            EditCommand::Cut if !readonly => {
                if mode != TextInputMode::Password
                    && let Some(sel) = ed.selected_text()
                {
                    clipboard.write_text(sel);
                    ed.delete_backward();
                }
            }
            EditCommand::Paste if !readonly => {
                if let ClipboardText::Ready(Some(pasted)) = clipboard.read_text() {
                    ed.insert(&filter_for_mode(&pasted, mode));
                }
            }
            EditCommand::Undo if !readonly => {
                ed.undo();
            }
            EditCommand::Redo if !readonly => {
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
            EditCommand::DeleteBackward if !readonly => ed.delete_backward(),
            EditCommand::DeleteForward if !readonly => ed.delete_forward(),
            EditCommand::DeleteWordBackward if !readonly => ed.delete_word_backward(),
            EditCommand::DeleteWordForward if !readonly => ed.delete_word_forward(),
            EditCommand::NewLine if !readonly && mode == TextInputMode::MultiLine => {
                ed.insert("\n")
            }
            EditCommand::Submit if ed.preedit.is_none() => submitted = true,
            _ => {}
        }
    } else {
        match &kb.key {
            Key::ArrowUp if mode == TextInputMode::MultiLine => {
                keep_preferred_x = true;
                render::move_vertically(ed, preferred_x_sig, -1, font_size, kb.modifiers.shift);
            }
            Key::ArrowDown if mode == TextInputMode::MultiLine => {
                keep_preferred_x = true;
                render::move_vertically(ed, preferred_x_sig, 1, font_size, kb.modifiers.shift);
            }
            Key::Space
                if !readonly && !kb.modifiers.ctrl && !kb.modifiers.alt && !kb.modifiers.meta =>
            {
                ed.insert(" ");
            }
            Key::Character(ch)
                if !readonly && !kb.modifiers.ctrl && !kb.modifiers.alt && !kb.modifiers.meta =>
            {
                ed.insert(&filter_for_mode(ch, mode));
            }
            _ => {
                return KeyOutcome {
                    handled: false,
                    changed_text: None,
                    submitted_text: None,
                };
            }
        }
    }

    if !keep_preferred_x {
        preferred_x_sig.set(None);
    }
    let changed_text = (ed.text != before_text).then(|| ed.text.clone());
    let submitted_text = submitted.then(|| ed.text.clone());
    render::sync_scroll_x(ed, mode, scroll_x_sig, inner_width, font_size);
    KeyOutcome {
        handled: true,
        changed_text,
        submitted_text,
    }
}

pub(super) fn filter_for_mode(input: &str, mode: TextInputMode) -> String {
    match mode {
        TextInputMode::MultiLine => input.to_string(),
        TextInputMode::SingleLine | TextInputMode::Password => input.replace(['\r', '\n'], " "),
    }
}
