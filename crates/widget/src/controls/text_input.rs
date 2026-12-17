//! Editable text input control supporting single-line, multi-line, and password modes.

use std::rc::Rc;
use std::sync::Arc;

use ironside_core::component::{
    BuildContext, Clipboard, ClipboardText, Component, Event, EventPropagation, ImeEventKind, Key,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{ActionBinding, SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    Border, BorderStyle, Color, FlexDirection, FlexLayout, LayoutMode, Overflow, Style,
};
use ironside_core::text::TextEditor;
use ironside_engine::runtime::{EditCommand, Keymap, MemoryClipboard};
use ironside_reactivity::{Signal, signal};

use crate::ACTION_SET_VALUE;

/// Mode of a [`TextInput`] control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextInputMode {
    #[default]
    SingleLine,
    MultiLine,
    Password,
}

type ChangeCallback = Rc<dyn Fn(&str)>;

/// Reusable editable text control with cursor, selection, undo/redo, clipboard, and IME preedit.
#[derive(Clone)]
pub struct TextInput {
    editor: Signal<TextEditor>,
    focused: Signal<bool>,
    mode: TextInputMode,
    placeholder: String,
    width: f32,
    height: Option<f32>,
    font_size: f32,
    keymap: Keymap,
    clipboard: Arc<dyn Clipboard>,
    semantic_key: Option<SemanticKey>,
    label: Option<String>,
    on_change: Option<ChangeCallback>,
    on_submit: Option<ChangeCallback>,
}

impl TextInput {
    pub fn new(editor: Signal<TextEditor>) -> Self {
        Self {
            editor,
            focused: signal(false),
            mode: TextInputMode::SingleLine,
            placeholder: String::new(),
            width: 240.0,
            height: None,
            font_size: 14.0,
            keymap: Keymap::default(),
            clipboard: Arc::new(MemoryClipboard::new()),
            semantic_key: None,
            label: None,
            on_change: None,
            on_submit: None,
        }
    }

    pub fn mode(mut self, mode: TextInputMode) -> Self {
        self.mode = mode;
        self
    }

    pub fn placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.placeholder = placeholder.into();
        self
    }

    pub fn width(mut self, width: f32) -> Self {
        self.width = width.max(20.0);
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height.max(16.0));
        self
    }

    pub fn keymap(mut self, keymap: Keymap) -> Self {
        self.keymap = keymap;
        self
    }

    pub fn clipboard(mut self, clipboard: Arc<dyn Clipboard>) -> Self {
        self.clipboard = clipboard;
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }

    pub fn label(mut self, label: impl Into<String>) -> Self {
        self.label = Some(label.into());
        self
    }

    pub fn on_change(mut self, callback: impl Fn(&str) + 'static) -> Self {
        self.on_change = Some(Rc::new(callback));
        self
    }

    pub fn on_submit(mut self, callback: impl Fn(&str) + 'static) -> Self {
        self.on_submit = Some(Rc::new(callback));
        self
    }
}

impl Component for TextInput {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);

        let editor_sig = self.editor.clone();
        let focused_sig = self.focused.clone();
        let mode = self.mode;
        let keymap = self.keymap.clone();
        let clipboard = Arc::clone(&self.clipboard);
        let on_change = self.on_change.clone();
        let on_submit = self.on_submit.clone();

        ctx.on_event(move |event| match event {
            Event::Focus(f) => {
                focused_sig.set(f.focused);
                if !f.focused {
                    let mut ed = editor_sig.get();
                    if ed.preedit.is_some() {
                        ed.clear_preedit();
                        editor_sig.set(ed);
                    }
                }
                EventPropagation::Stop
            }
            Event::Ime(ime) => {
                let mut ed = editor_sig.get();
                match &ime.kind {
                    ImeEventKind::Preedit { text, cursor } => {
                        ed.set_preedit(text.clone(), *cursor);
                        editor_sig.set(ed);
                    }
                    ImeEventKind::Commit(text) => {
                        let filtered = filter_for_mode(text, mode);
                        ed.commit_ime(&filtered);
                        let new_text = ed.text.clone();
                        editor_sig.set(ed);
                        if let Some(cb) = &on_change {
                            cb(&new_text);
                        }
                    }
                    ImeEventKind::Disabled => {
                        ed.clear_preedit();
                        editor_sig.set(ed);
                    }
                    _ => {}
                }
                EventPropagation::Stop
            }
            Event::Keyboard(kb) => {
                let mut ed = editor_sig.get();
                let before_text = ed.text.clone();
                let mut submitted = false;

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
                        EditCommand::Cut => {
                            if mode != TextInputMode::Password
                                && let Some(sel) = ed.selected_text()
                            {
                                clipboard.write_text(sel);
                                ed.delete_backward();
                            }
                        }
                        EditCommand::Paste => {
                            if let ClipboardText::Ready(Some(pasted)) = clipboard.read_text() {
                                let filtered = filter_for_mode(&pasted, mode);
                                ed.insert(&filtered);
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
                        EditCommand::NewLine if mode == TextInputMode::MultiLine => {
                            ed.insert("\n");
                        }
                        EditCommand::Submit => {
                            submitted = true;
                        }
                        _ => {}
                    }
                } else {
                    match &kb.key {
                        Key::ArrowUp if mode == TextInputMode::MultiLine => {
                            ed.move_up(kb.modifiers.shift);
                        }
                        Key::ArrowDown if mode == TextInputMode::MultiLine => {
                            ed.move_down(kb.modifiers.shift);
                        }
                        Key::Space
                            if !kb.modifiers.ctrl && !kb.modifiers.alt && !kb.modifiers.meta =>
                        {
                            ed.insert(" ");
                        }
                        Key::Character(ch)
                            if !kb.modifiers.ctrl && !kb.modifiers.alt && !kb.modifiers.meta =>
                        {
                            let filtered = filter_for_mode(ch, mode);
                            ed.insert(&filtered);
                        }
                        _ => return EventPropagation::Continue,
                    }
                }

                let after_text = ed.text.clone();
                editor_sig.set(ed);
                if after_text != before_text
                    && let Some(cb) = &on_change
                {
                    cb(&after_text);
                }
                if submitted && let Some(cb) = &on_submit {
                    cb(&after_text);
                }
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let ed = self.editor.get();
        let is_focused = self.focused.get();
        let is_password = self.mode == TextInputMode::Password;
        let display = ed.display_text(is_password);
        let is_empty = display.is_empty();
        let shown = if is_empty {
            self.placeholder.clone()
        } else {
            display.clone()
        };

        let mut children = vec![WidgetNode::text(shown).with_style(Style {
            color: Some(if is_empty {
                Color::rgb(130, 140, 155)
            } else {
                Color::rgb(235, 240, 248)
            }),
            font_size: Some(self.font_size),
            ..Style::default()
        })];

        // Visual underline bar when IME preedit composition is active.
        if let Some(preedit) = &ed.preedit {
            let approx_w = (preedit.chars().count() as f32 * self.font_size * 0.6).max(8.0);
            children.push(WidgetNode::container(vec![]).with_style(Style {
                width: Some(approx_w),
                height: Some(2.0),
                background_color: Some(Color::rgb(96, 165, 250)),
                ..Style::default()
            }));
        }

        let height = self.height.unwrap_or(match self.mode {
            TextInputMode::MultiLine => 96.0,
            TextInputMode::SingleLine | TextInputMode::Password => 36.0,
        });

        let mut node = WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 2.0,
                ..FlexLayout::default()
            })),
            width: Some(self.width),
            height: Some(height),
            padding: Some(Insets::new(6.0, 10.0, 6.0, 10.0)),
            background_color: Some(Color::rgb(24, 28, 36)),
            border: Some(Border {
                width: 1.0,
                color: if is_focused {
                    Color::rgb(59, 130, 246)
                } else {
                    Color::rgb(64, 72, 86)
                },
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(4.0),
            overflow: Some(Overflow::Clip),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            let role = match self.mode {
                TextInputMode::MultiLine => SemanticRole::TextArea,
                TextInputMode::SingleLine | TextInputMode::Password => SemanticRole::TextInput,
            };
            let sem_value = if is_password {
                "•".repeat(ed.text.chars().count())
            } else {
                ed.text
            };
            let mut sem = WidgetSemantics::new(key.clone(), role)
                .with_value(sem_value)
                .with_state(SemanticState {
                    focused: is_focused,
                    ..SemanticState::default()
                })
                .with_action(ActionBinding::new(ACTION_SET_VALUE));
            if let Some(label) = &self.label {
                sem = sem.with_label(label.clone());
            }
            node = node.semantics(sem);
        }
        node
    }
}

fn filter_for_mode(input: &str, mode: TextInputMode) -> String {
    match mode {
        TextInputMode::MultiLine => input.to_string(),
        TextInputMode::SingleLine | TextInputMode::Password => input.replace(['\r', '\n'], " "),
    }
}
