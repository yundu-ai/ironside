//! Single-touch, focus, and soft-keyboard/IME input forwarding for `AppController`.

use ironside_core::types::WidgetId;
use ironside_engine::runtime::{
    ImeEventKind, Key, Modifiers as KeyModifiers, PointerButton, PointerEventKind, PointerType,
};

use super::{AppController, AppLifecycleState, TouchPhase};

impl AppController {
    /// Injects a single-touch event in physical pixels; ignored outside [`AppLifecycleState::Active`].
    pub fn on_touch(&mut self, phase: TouchPhase, physical_x: f32, physical_y: f32) -> bool {
        if self.state != AppLifecycleState::Active {
            return false;
        }
        let Some(app) = self.app.as_mut() else {
            return false;
        };
        let kind = match phase {
            TouchPhase::Down => {
                self.touch_active = true;
                PointerEventKind::Down
            }
            TouchPhase::Move => {
                if !self.touch_active {
                    return false;
                }
                PointerEventKind::Move
            }
            TouchPhase::Up => {
                self.touch_active = false;
                PointerEventKind::Up
            }
            TouchPhase::Cancel => {
                self.touch_active = false;
                PointerEventKind::Cancel
            }
        };
        let changed = app.handle_physical_pointer(
            kind,
            f64::from(physical_x),
            f64::from(physical_y),
            PointerButton::Left,
            PointerType::Touch,
            KeyModifiers::default(),
        );
        self.sync_soft_keyboard_visibility();
        changed
    }

    /// Dispatches a keyboard event to the focused widget in `Active` or `StartedNoSurface`;
    /// returns whether state changed.
    pub fn on_key(&mut self, key: Key, modifiers: KeyModifiers) -> bool {
        if !matches!(
            self.state,
            AppLifecycleState::Active | AppLifecycleState::StartedNoSurface
        ) {
            return false;
        }
        self.app
            .as_mut()
            .is_some_and(|app| app.handle_keyboard(key, modifiers))
    }

    /// Dispatches committed UTF-8 text from a soft keyboard or IME as `Ime::Commit` (and fallback
    /// `Key::Character` for widgets listening only to keyboard events), ignoring empty or
    /// control-only payloads.
    pub fn on_text_input(&mut self, text: &str) -> bool {
        if text.is_empty() || text.chars().all(char::is_control) {
            return false;
        }
        if !matches!(
            self.state,
            AppLifecycleState::Active | AppLifecycleState::StartedNoSurface
        ) {
            return false;
        }
        let ime_changed = self
            .app
            .as_mut()
            .is_some_and(|app| app.handle_ime(ImeEventKind::Commit(text.to_string())));
        if ime_changed {
            return true;
        }
        self.on_key(Key::Character(text.to_string()), KeyModifiers::default())
    }

    /// Alias for [`Self::on_text_input`].
    pub fn handle_text_input(&mut self, text: &str) -> bool {
        self.on_text_input(text)
    }

    /// Dispatches a soft-keyboard Backspace key to the focused widget.
    pub fn handle_backspace(&mut self) -> bool {
        self.on_key(Key::Backspace, KeyModifiers::default())
    }

    /// Dispatches a soft-keyboard Enter/Submit key to the focused widget.
    pub fn handle_submit(&mut self) -> bool {
        self.on_key(Key::Enter, KeyModifiers::default())
    }

    pub fn focus_next(&mut self) -> Option<WidgetId> {
        let next = self.app.as_mut().and_then(|app| app.focus_next());
        self.sync_soft_keyboard_visibility();
        next
    }

    pub fn clear_focus(&mut self) -> bool {
        let changed = self.app.as_mut().is_some_and(|app| app.clear_focus());
        self.sync_soft_keyboard_visibility();
        changed
    }
}
