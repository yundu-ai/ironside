//! Opt-in `.native()` Native Control Binding path for [`super::TextInput`] and multi-line
//! `TextArea` (ADR-0041).

use ironside_core::component::{
    BuildContext, Event, EventPropagation, WidgetNode, WidgetSemantics,
};
use ironside_core::native_control::{
    KeyboardKind, NativeControlDescriptor, NativeControlEvent, NativeControlKind, ReturnKeyKind,
};
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::Style;

use crate::theme::current_theme_tokens;

use super::{TextInput, TextInputMode};

impl TextInput {
    pub fn keyboard_kind(mut self, kind: KeyboardKind) -> Self {
        self.keyboard_kind = kind;
        self
    }

    pub fn return_key(mut self, kind: ReturnKeyKind) -> Self {
        self.return_key = kind;
        self
    }

    /// Opts into OS-native control rendering via Native View Island (ADR-0041).
    pub fn native(mut self) -> Self {
        self.use_native = true;
        self
    }

    /// Builds the Native View Island placeholder node when `.native()` is enabled.
    pub(super) fn build_native_island(&self, ctx: &mut BuildContext) -> WidgetNode {
        let editor_sig = self.editor;
        let disabled = self.disabled;
        let readonly = self.readonly;
        let on_change = self.on_change.clone();
        let on_submit = self.on_submit.clone();
        ctx.on_event(move |event| match event {
            Event::NativeControl(NativeControlEvent::TextChanged { value, .. })
                if !disabled && !readonly =>
            {
                let mut changed = false;
                editor_sig.update(|ed| {
                    if ed.text != *value {
                        let len = value.len();
                        ed.text = value.clone();
                        ed.cursor_position = len;
                        ed.selection_start = len;
                        ed.selection_end = len;
                        changed = true;
                    }
                });
                if changed && let Some(cb) = &on_change {
                    cb(value);
                }
                EventPropagation::Stop
            }
            Event::NativeControl(NativeControlEvent::Submitted { value, .. }) if !disabled => {
                if let Some(cb) = &on_submit {
                    cb(value);
                }
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let tokens = current_theme_tokens();
        let is_dark = tokens.surface_canvas.r < 128;
        let current_text = self.editor.get().text;
        let kind = match self.mode {
            TextInputMode::MultiLine => NativeControlKind::TextArea {
                value: current_text.clone(),
                placeholder: self.placeholder.clone(),
                max_lines: None,
                disabled: self.disabled,
            },
            TextInputMode::SingleLine | TextInputMode::Password => NativeControlKind::TextInput {
                value: current_text.clone(),
                placeholder: self.placeholder.clone(),
                keyboard: if self.mode == TextInputMode::Password {
                    KeyboardKind::Password
                } else {
                    self.keyboard_kind
                },
                return_key: self.return_key,
                disabled: self.disabled,
            },
        };
        let descriptor = NativeControlDescriptor::new(kind)
            .with_corner_radius(10.0)
            .with_accent_color(tokens.accent_primary)
            .with_dark_mode(is_dark);

        let key = self
            .semantic_key
            .clone()
            .unwrap_or_else(|| SemanticKey::new("native/text_input").expect("valid fallback key"));
        let mut semantics = WidgetSemantics::new(key, SemanticRole::TextInput)
            .with_value(current_text)
            .with_state(SemanticState {
                disabled: self.disabled,
                readonly: self.readonly,
                ..SemanticState::default()
            })
            .with_native_control(descriptor);
        if let Some(label) = &self.label {
            semantics = semantics.with_label(label.clone());
        }

        let default_h = if self.mode == TextInputMode::MultiLine {
            88.0
        } else {
            36.0
        };
        WidgetNode::placeholder("native_text_input")
            .semantics(semantics)
            .with_style(Style {
                width: Some(self.width),
                height: Some(self.height.unwrap_or(default_h)),
                flex_shrink: Some(0.0),
                ..Style::empty()
            })
    }
}

pub(super) fn default_keyboard_kind() -> KeyboardKind {
    KeyboardKind::Default
}

pub(super) fn default_return_key_kind() -> ReturnKeyKind {
    ReturnKeyKind::Default
}
