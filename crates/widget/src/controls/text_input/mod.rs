//! Editable text input control supporting single-line, multi-line, password, mouse selection,
//! selection highlighting, inline IME preedit, and theme tokens.

mod input;
mod native_binding;
mod render;
#[cfg(test)]
mod tests;

use std::rc::Rc;
use std::sync::{Arc, OnceLock};

use ironside_core::component::{
    BuildContext, Clipboard, Component, Event, EventPropagation, ImeEventKind, PointerButton,
    PointerEventKind, WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::native_control::{KeyboardKind, ReturnKeyKind};
use ironside_core::semantic::{ActionBinding, SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    Border, BorderStyle, CursorShape, FlexDirection, FlexLayout, LayoutMode, Overflow, Style,
};
use ironside_core::text::{
    CaretRect, SelectionRect, ShapedParagraph, TextEditor, TextLayoutAffinity,
};
use ironside_engine::runtime::{
    Keymap, MemoryClipboard, release_pointer_capture, request_pointer_capture,
};
use ironside_reactivity::{Signal, signal};

use crate::ACTION_SET_VALUE;
use crate::theme::current_theme_tokens;

#[cfg(test)]
pub(crate) use render::{CARET_WIDTH, caret_lines_for_test};

/// Mode of a [`TextInput`] control.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextInputMode {
    #[default]
    SingleLine,
    MultiLine,
    Password,
}

type ChangeCallback = Rc<dyn Fn(&str)>;

const PADDING_X: f32 = 10.0;
const PADDING_Y: f32 = 6.0;
const BORDER_WIDTH: f32 = 1.0;

fn default_clipboard() -> Arc<dyn Clipboard> {
    static DEFAULT_CLIPBOARD: OnceLock<Arc<MemoryClipboard>> = OnceLock::new();
    let clip: Arc<MemoryClipboard> =
        Arc::clone(DEFAULT_CLIPBOARD.get_or_init(|| Arc::new(MemoryClipboard::new())));
    clip
}

/// Reusable editable text control with cursor, mouse/keyboard selection, undo/redo, clipboard,
/// and inline IME preedit.
#[derive(Clone)]
pub struct TextInput {
    editor: Signal<TextEditor>,
    focused: Signal<bool>,
    dragging: Signal<bool>,
    scroll_x_chars: Signal<usize>,
    preferred_x: Signal<Option<f32>>,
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
    pub(super) disabled: bool,
    pub(super) readonly: bool,
    pub(super) keyboard_kind: KeyboardKind,
    pub(super) return_key: ReturnKeyKind,
    pub(super) use_native: bool,
}

impl TextInput {
    pub fn new(editor: Signal<TextEditor>) -> Self {
        Self {
            editor,
            focused: signal(false),
            dragging: signal(false),
            scroll_x_chars: signal(0),
            preferred_x: signal(None),
            mode: TextInputMode::SingleLine,
            placeholder: String::new(),
            width: 240.0,
            height: None,
            font_size: 14.0,
            keymap: Keymap::default(),
            clipboard: default_clipboard(),
            semantic_key: None,
            label: None,
            on_change: None,
            on_submit: None,
            disabled: false,
            readonly: false,
            keyboard_kind: native_binding::default_keyboard_kind(),
            return_key: native_binding::default_return_key_kind(),
            use_native: false,
        }
    }

    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    pub fn readonly(mut self, readonly: bool) -> Self {
        self.readonly = readonly;
        self
    }

    /// Returns the current single-line horizontal scroll offset in Unicode scalar characters.
    pub fn scroll_x_chars(&self) -> usize {
        self.scroll_x_chars.get()
    }

    /// Shapes the current display text into a [`ShapedParagraph`] using the active layout engine.
    pub fn shaped_paragraph(&self) -> Arc<ShapedParagraph> {
        let masked = self.mode == TextInputMode::Password;
        self.editor
            .with(|ed| render::shape_input_paragraph(&ed.display_text(masked), self.font_size))
    }

    /// Queries the exact glyph-accurate caret rectangle in paragraph-local logical coordinates.
    pub fn caret_rect(&self) -> CaretRect {
        let masked = self.mode == TextInputMode::Password;
        self.editor.with(|ed| {
            let disp = ed.display_text(masked);
            render::shape_input_paragraph(&disp, self.font_size).caret_rect(
                render::display_cursor(ed, masked),
                TextLayoutAffinity::Downstream,
            )
        })
    }

    /// Queries all visual highlight rectangles for the active selection in paragraph-local coords.
    pub fn selection_rects(&self) -> Vec<SelectionRect> {
        let masked = self.mode == TextInputMode::Password;
        self.editor.with(|ed| {
            if !ed.has_selection() {
                return Vec::new();
            }
            let (s, e) = render::display_selection_range(ed, masked);
            let disp = ed.display_text(masked);
            render::shape_input_paragraph(&disp, self.font_size).selection_rects(s..e)
        })
    }

    pub fn font_size(mut self, font_size: f32) -> Self {
        if font_size.is_finite() && font_size >= 8.0 {
            self.font_size = font_size;
        }
        self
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
        ctx.set_focusable(!self.disabled);
        if self.use_native {
            return self.build_native_island(ctx);
        }

        let widget_id = ctx.widget_id();
        let editor_sig = self.editor;
        let focused_sig = ctx.use_state("focused", || self.focused);
        let dragging_sig = ctx.use_state("dragging", || self.dragging);
        let scroll_x_sig = ctx.use_state("scroll_x_chars", || self.scroll_x_chars);
        let preferred_x_sig = ctx.use_state("preferred_x", || self.preferred_x);
        let focused_read = focused_sig;
        let scroll_x_read = scroll_x_sig;
        let mode = self.mode;
        let font_size = self.font_size;
        let inner_width = (self.width - (PADDING_X + BORDER_WIDTH) * 2.0).max(1.0);
        let origin_x = PADDING_X + BORDER_WIDTH;
        let origin_y = PADDING_Y + BORDER_WIDTH;
        let keymap = self.keymap.clone();
        let clipboard = Arc::clone(&self.clipboard);
        let disabled = self.disabled;
        let readonly = self.readonly;
        let on_change = self.on_change.clone();
        let on_submit = self.on_submit.clone();

        ctx.on_event(move |event| {
            if disabled {
                return EventPropagation::Continue;
            }
            match event {
                Event::Pointer(p) => match p.kind {
                    PointerEventKind::Down if p.button == PointerButton::Left => {
                        let local = p.local_position();
                        preferred_x_sig.set(None);
                        editor_sig.update(|ed| {
                            let byte_pos = render::byte_offset_for_point(
                                ed,
                                local.0 - origin_x,
                                local.1 - origin_y,
                                font_size,
                                mode,
                                scroll_x_sig.get(),
                            );
                            if p.click_count >= 3 {
                                ed.select_all();
                                dragging_sig.set(false);
                            } else if p.click_count == 2 {
                                ed.select_word_at_byte(byte_pos);
                                dragging_sig.set(false);
                            } else {
                                ed.set_cursor_at_byte(byte_pos, p.modifiers.shift);
                                dragging_sig.set(true);
                                request_pointer_capture(p.pointer_id, widget_id);
                            }
                            render::sync_scroll_x(ed, mode, &scroll_x_sig, inner_width, font_size);
                        });
                        EventPropagation::Stop
                    }
                    PointerEventKind::Move if dragging_sig.get() => {
                        let local = p.local_position();
                        editor_sig.update(|ed| {
                            let byte_pos = render::byte_offset_for_point(
                                ed,
                                local.0 - origin_x,
                                local.1 - origin_y,
                                font_size,
                                mode,
                                scroll_x_sig.get(),
                            );
                            ed.set_cursor_at_byte(byte_pos, true);
                            render::sync_scroll_x(ed, mode, &scroll_x_sig, inner_width, font_size);
                        });
                        EventPropagation::Stop
                    }
                    PointerEventKind::Up | PointerEventKind::Cancel if dragging_sig.get() => {
                        dragging_sig.set(false);
                        release_pointer_capture(p.pointer_id);
                        EventPropagation::Stop
                    }
                    _ => EventPropagation::Continue,
                },
                Event::Focus(f) => {
                    focused_sig.set(f.focused);
                    if !f.focused {
                        dragging_sig.set(false);
                        preferred_x_sig.set(None);
                        editor_sig.update_if_changed(|ed| {
                            if ed.preedit.is_some() {
                                ed.clear_preedit();
                                true
                            } else {
                                false
                            }
                        });
                    }
                    EventPropagation::Stop
                }
                Event::Ime(ime) => {
                    if readonly {
                        return EventPropagation::Continue;
                    }
                    preferred_x_sig.set(None);
                    let mut committed: Option<String> = None;
                    editor_sig.update_if_changed(|ed| match &ime.kind {
                        ImeEventKind::Preedit { text, cursor } => {
                            ed.set_preedit(text.clone(), *cursor);
                            render::sync_scroll_x(ed, mode, &scroll_x_sig, inner_width, font_size);
                            true
                        }
                        ImeEventKind::Commit(text) => {
                            let filtered = input::filter_for_mode(text, mode);
                            ed.commit_ime(&filtered);
                            committed = Some(ed.text.clone());
                            render::sync_scroll_x(ed, mode, &scroll_x_sig, inner_width, font_size);
                            true
                        }
                        ImeEventKind::Disabled => {
                            ed.clear_preedit();
                            render::sync_scroll_x(ed, mode, &scroll_x_sig, inner_width, font_size);
                            true
                        }
                        _ => false,
                    });
                    if let (Some(new_text), Some(cb)) = (committed, &on_change) {
                        cb(&new_text);
                    }
                    EventPropagation::Stop
                }
                Event::Keyboard(kb) => {
                    let mut outcome = input::KeyOutcome {
                        handled: false,
                        changed_text: None,
                        submitted_text: None,
                    };
                    editor_sig.update_if_changed(|ed| {
                        outcome = input::handle_keyboard_event(
                            ed,
                            kb,
                            mode,
                            readonly,
                            font_size,
                            inner_width,
                            &keymap,
                            &*clipboard,
                            &scroll_x_sig,
                            &preferred_x_sig,
                        );
                        outcome.handled
                    });
                    if !outcome.handled {
                        return EventPropagation::Continue;
                    }
                    if let (Some(after_text), Some(cb)) = (outcome.changed_text, &on_change) {
                        cb(&after_text);
                    }
                    if let (Some(after_text), Some(cb)) = (outcome.submitted_text, &on_submit) {
                        cb(&after_text);
                    }
                    EventPropagation::Stop
                }
                _ => EventPropagation::Continue,
            }
        });

        let tokens = current_theme_tokens();
        let _ = focused_read.get();
        let is_focused = ctx.is_focused();
        let is_password = self.mode == TextInputMode::Password;
        let caret_visible = ctx.caret_visible();
        let scroll_x_current = scroll_x_read.get();
        let (children, sem_value) = self.editor.with(|ed| {
            let display = ed.display_text(is_password);
            let placeholder =
                (display.is_empty() && !self.placeholder.is_empty()).then_some(&*self.placeholder);
            let single_line_window = (self.mode != TextInputMode::MultiLine).then(|| {
                let (_, win_start, win_end) = render::compute_single_line_window(
                    &display,
                    render::display_cursor(ed, is_password),
                    scroll_x_current,
                    inner_width,
                    self.font_size,
                );
                (win_start, win_end)
            });

            let children = render::build_input_lines(
                ed,
                &display,
                is_focused,
                caret_visible,
                is_password,
                placeholder,
                self.font_size,
                single_line_window,
                tokens,
            );
            let sem_value = self.semantic_key.as_ref().map(|_| {
                if is_password {
                    "•".repeat(ed.text.chars().count())
                } else {
                    ed.text.clone()
                }
            });
            (children, sem_value)
        });

        let height = self.height.unwrap_or(match self.mode {
            TextInputMode::MultiLine => 96.0,
            TextInputMode::SingleLine | TextInputMode::Password => 36.0,
        });
        let overflow = match self.mode {
            TextInputMode::MultiLine => Overflow::Auto,
            TextInputMode::SingleLine | TextInputMode::Password => Overflow::Clip,
        };

        let mut node = WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 0.0,
                ..FlexLayout::default()
            })),
            width: Some(self.width),
            height: Some(height),
            padding: Some(Insets::new(PADDING_Y, PADDING_X, PADDING_Y, PADDING_X)),
            background_color: Some(if self.disabled {
                tokens.disabled_bg
            } else {
                tokens.surface_canvas
            }),
            border: Some(Border {
                width: BORDER_WIDTH,
                color: if is_focused {
                    tokens.border_focus
                } else {
                    tokens.border_normal
                },
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(10.0),
            overflow: Some(overflow),
            cursor: Some(if self.disabled {
                CursorShape::NotAllowed
            } else {
                CursorShape::Text
            }),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            let role = match self.mode {
                TextInputMode::MultiLine => SemanticRole::TextArea,
                TextInputMode::SingleLine | TextInputMode::Password => SemanticRole::TextInput,
            };
            let mut sem = WidgetSemantics::new(key.clone(), role)
                .with_value(sem_value.unwrap_or_default())
                .with_state(SemanticState {
                    focused: is_focused,
                    disabled: self.disabled,
                    readonly: self.readonly,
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
