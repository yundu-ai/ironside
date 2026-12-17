use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use ironside_core::component::{Clipboard, ClipboardText, Key, Modifiers};

use super::Runtime;

/// In-memory [`Clipboard`] implementation for headless and offline tests.
#[derive(Debug, Default)]
pub struct MemoryClipboard {
    text: Mutex<Option<String>>,
}

impl MemoryClipboard {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Clipboard for MemoryClipboard {
    fn read_text(&self) -> ClipboardText {
        let content = self.text.lock().ok().and_then(|g| g.clone());
        ClipboardText::Ready(content)
    }

    fn write_text(&self, text: &str) {
        if let Ok(mut guard) = self.text.lock() {
            *guard = Some(text.to_string());
        }
    }
}

/// Platform-independent editing and navigation command resolved from `(Key, Modifiers)`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum EditCommand {
    SelectAll,
    Copy,
    Cut,
    Paste,
    Undo,
    Redo,
    MoveLeft,
    MoveRight,
    MoveWordLeft,
    MoveWordRight,
    MoveLineStart,
    MoveLineEnd,
    SelectLeft,
    SelectRight,
    SelectWordLeft,
    SelectWordRight,
    SelectLineStart,
    SelectLineEnd,
    DeleteBackward,
    DeleteForward,
    DeleteWordBackward,
    DeleteWordForward,
    Submit,
    NewLine,
    Cancel,
}

/// Overridable shortcut mapping table from `(Key, Modifiers)` to [`EditCommand`].
#[derive(Debug, Clone)]
pub struct Keymap {
    is_macos: bool,
    bindings: HashMap<(Key, Modifiers), EditCommand>,
}

impl Default for Keymap {
    fn default() -> Self {
        Self::for_platform(cfg!(target_os = "macos"))
    }
}

impl Keymap {
    /// Builds the standard shortcut table for macOS (`is_macos = true`) or Linux/Windows (`false`).
    pub fn for_platform(is_macos: bool) -> Self {
        let mut map = Self {
            is_macos,
            bindings: HashMap::new(),
        };
        let none = Modifiers::default();
        let shift = Modifiers {
            shift: true,
            ..none
        };
        let primary = if is_macos {
            Modifiers { meta: true, ..none }
        } else {
            Modifiers { ctrl: true, ..none }
        };
        let primary_shift = Modifiers {
            shift: true,
            ..primary
        };
        let word_mod = if is_macos {
            Modifiers { alt: true, ..none }
        } else {
            Modifiers { ctrl: true, ..none }
        };
        let word_shift = Modifiers {
            shift: true,
            ..word_mod
        };

        map.bind(Key::Character("a".into()), primary, EditCommand::SelectAll);
        map.bind(Key::Character("c".into()), primary, EditCommand::Copy);
        map.bind(Key::Character("x".into()), primary, EditCommand::Cut);
        map.bind(Key::Character("v".into()), primary, EditCommand::Paste);
        map.bind(Key::Character("z".into()), primary, EditCommand::Undo);
        map.bind(Key::Character("z".into()), primary_shift, EditCommand::Redo);
        if !is_macos {
            map.bind(Key::Character("y".into()), primary, EditCommand::Redo);
        }

        map.bind(Key::ArrowLeft, none, EditCommand::MoveLeft);
        map.bind(Key::ArrowRight, none, EditCommand::MoveRight);
        map.bind(Key::ArrowLeft, shift, EditCommand::SelectLeft);
        map.bind(Key::ArrowRight, shift, EditCommand::SelectRight);

        map.bind(Key::ArrowLeft, word_mod, EditCommand::MoveWordLeft);
        map.bind(Key::ArrowRight, word_mod, EditCommand::MoveWordRight);
        map.bind(Key::ArrowLeft, word_shift, EditCommand::SelectWordLeft);
        map.bind(Key::ArrowRight, word_shift, EditCommand::SelectWordRight);

        map.bind(Key::Home, none, EditCommand::MoveLineStart);
        map.bind(Key::End, none, EditCommand::MoveLineEnd);
        map.bind(Key::Home, shift, EditCommand::SelectLineStart);
        map.bind(Key::End, shift, EditCommand::SelectLineEnd);
        if is_macos {
            map.bind(Key::ArrowLeft, primary, EditCommand::MoveLineStart);
            map.bind(Key::ArrowRight, primary, EditCommand::MoveLineEnd);
            map.bind(Key::ArrowLeft, primary_shift, EditCommand::SelectLineStart);
            map.bind(Key::ArrowRight, primary_shift, EditCommand::SelectLineEnd);
        }

        map.bind(Key::Backspace, none, EditCommand::DeleteBackward);
        map.bind(Key::Delete, none, EditCommand::DeleteForward);
        map.bind(Key::Backspace, word_mod, EditCommand::DeleteWordBackward);
        map.bind(Key::Delete, word_mod, EditCommand::DeleteWordForward);

        map.bind(Key::Enter, none, EditCommand::Submit);
        map.bind(Key::Enter, shift, EditCommand::NewLine);
        map.bind(Key::Escape, none, EditCommand::Cancel);
        map
    }

    pub const fn is_macos(&self) -> bool {
        self.is_macos
    }

    pub fn bind(&mut self, key: Key, modifiers: Modifiers, command: EditCommand) {
        self.bindings
            .insert((normalize_key(&key), modifiers), command);
    }

    pub fn unbind(&mut self, key: &Key, modifiers: Modifiers) -> Option<EditCommand> {
        self.bindings.remove(&(normalize_key(key), modifiers))
    }

    pub fn resolve(&self, key: &Key, modifiers: Modifiers) -> Option<EditCommand> {
        self.bindings.get(&(normalize_key(key), modifiers)).copied()
    }
}

fn normalize_key(key: &Key) -> Key {
    match key {
        Key::Character(ch) => Key::Character(ch.to_ascii_lowercase()),
        other => other.clone(),
    }
}

impl Runtime {
    pub fn set_clipboard(&mut self, clipboard: Arc<dyn Clipboard>) {
        self.clipboard = clipboard;
    }

    pub fn clipboard(&self) -> &dyn Clipboard {
        self.clipboard.as_ref()
    }

    pub fn set_keymap(&mut self, keymap: Keymap) {
        self.keymap = keymap;
    }

    pub fn keymap(&self) -> &Keymap {
        &self.keymap
    }
}
