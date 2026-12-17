//! Read-only selectable and copyable text control with pointer drag selection (issue 34).

use std::sync::Arc;

use ironside_core::component::{
    BuildContext, Clipboard, Component, Event, EventPropagation, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::rich_text::{TextSpan, rich_text_plain};
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{Color, CursorShape, Style};
use ironside_engine::runtime::{EditCommand, Keymap, MemoryClipboard};
use ironside_reactivity::Signal;

const DEFAULT_SELECTION_BG: Color = Color::rgba(59, 130, 246, 110);

/// Internal selection state `(anchor_byte, head_byte, dragging)`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TextSelectionState {
    pub anchor: usize,
    pub head: usize,
    pub dragging: bool,
}

impl TextSelectionState {
    pub fn range(&self) -> Option<(usize, usize)> {
        if self.anchor == self.head {
            None
        } else {
            Some((self.anchor.min(self.head), self.anchor.max(self.head)))
        }
    }
}

/// Read-only text (plain or rich spans) supporting pointer drag selection, Select All, and Copy.
pub struct SelectableText {
    spans: Vec<TextSpan>,
    plain: String,
    selection: Signal<TextSelectionState>,
    clipboard: Arc<dyn Clipboard>,
    keymap: Keymap,
    char_width: f32,
    selection_color: Color,
    style: Option<Style>,
    semantic_key: Option<SemanticKey>,
}

impl SelectableText {
    pub fn new(text: impl Into<String>) -> Self {
        let plain = text.into();
        let spans = vec![TextSpan::plain(plain.clone())];
        Self::from_spans(spans, plain)
    }

    pub fn rich(spans: Vec<TextSpan>) -> Self {
        let plain = rich_text_plain(&spans);
        Self::from_spans(spans, plain)
    }

    fn from_spans(spans: Vec<TextSpan>, plain: String) -> Self {
        Self {
            spans,
            plain,
            selection: Signal::new(TextSelectionState::default()),
            clipboard: Arc::new(MemoryClipboard::new()),
            keymap: Keymap::default(),
            char_width: 8.4,
            selection_color: DEFAULT_SELECTION_BG,
            style: None,
            semantic_key: None,
        }
    }

    pub fn selection_signal(mut self, selection: Signal<TextSelectionState>) -> Self {
        self.selection = selection;
        self
    }

    pub fn clipboard(mut self, clipboard: Arc<dyn Clipboard>) -> Self {
        self.clipboard = clipboard;
        self
    }

    pub fn keymap(mut self, keymap: Keymap) -> Self {
        self.keymap = keymap;
        self
    }

    pub fn char_width(mut self, width: f32) -> Self {
        if width.is_finite() && width > 0.5 {
            self.char_width = width;
        }
        self
    }

    pub fn selection_color(mut self, color: Color) -> Self {
        self.selection_color = color;
        self
    }

    pub fn style(mut self, style: Style) -> Self {
        self.style = Some(style);
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }

    /// Returns the currently selected substring, if any.
    pub fn selected_text(&self) -> Option<String> {
        let (start, end) = self.selection.get().range()?;
        self.plain.get(start..end).map(str::to_string)
    }
}

fn byte_offset_for_x(text: &str, x: f32, char_width: f32) -> usize {
    if !x.is_finite() || x <= 0.0 || text.is_empty() {
        return 0;
    }
    let target_chars = (x / char_width).round().max(0.0) as usize;
    text.char_indices()
        .nth(target_chars)
        .map(|(byte_idx, _)| byte_idx)
        .unwrap_or(text.len())
}

fn apply_selection_highlight(
    spans: &[TextSpan],
    range: Option<(usize, usize)>,
    highlight: Color,
) -> Vec<TextSpan> {
    let Some((sel_start, sel_end)) = range else {
        return spans.to_vec();
    };
    let mut out = Vec::with_capacity(spans.len() + 2);
    let mut cursor = 0_usize;
    for span in spans {
        let span_start = cursor;
        let span_end = cursor + span.text.len();
        cursor = span_end;

        if span_end <= sel_start || span_start >= sel_end {
            out.push(span.clone());
            continue;
        }

        let local_start = sel_start.saturating_sub(span_start).min(span.text.len());
        let local_end = sel_end.saturating_sub(span_start).min(span.text.len());
        if local_start > 0 {
            out.push(TextSpan {
                text: span.text[..local_start].to_string(),
                style: span.style.clone(),
            });
        }
        if local_end > local_start {
            let mut sel_style = span.style.clone();
            sel_style.background_color = Some(highlight);
            out.push(TextSpan {
                text: span.text[local_start..local_end].to_string(),
                style: sel_style,
            });
        }
        if local_end < span.text.len() {
            out.push(TextSpan {
                text: span.text[local_end..].to_string(),
                style: span.style.clone(),
            });
        }
    }
    out
}

impl Component for SelectableText {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);

        let plain = self.plain.clone();
        let selection = self.selection.clone();
        let clipboard = Arc::clone(&self.clipboard);
        let keymap = self.keymap.clone();
        let char_width = self.char_width;

        ctx.on_event(move |event| match event {
            Event::Pointer(p) => match p.kind {
                PointerEventKind::Down if p.button == PointerButton::Left => {
                    let offset = byte_offset_for_x(&plain, p.position.0, char_width);
                    selection.set(TextSelectionState {
                        anchor: offset,
                        head: offset,
                        dragging: true,
                    });
                    EventPropagation::Stop
                }
                PointerEventKind::Move => {
                    let mut st = selection.get();
                    if st.dragging {
                        st.head = byte_offset_for_x(&plain, p.position.0, char_width);
                        selection.set(st);
                        EventPropagation::Stop
                    } else {
                        EventPropagation::Continue
                    }
                }
                PointerEventKind::Up | PointerEventKind::Cancel => {
                    let mut st = selection.get();
                    if st.dragging {
                        st.dragging = false;
                        selection.set(st);
                        EventPropagation::Stop
                    } else {
                        EventPropagation::Continue
                    }
                }
                _ => EventPropagation::Continue,
            },
            Event::Keyboard(k) => {
                let Some(cmd) = keymap.resolve(&k.key, k.modifiers) else {
                    return EventPropagation::Continue;
                };
                match cmd {
                    EditCommand::SelectAll => {
                        selection.set(TextSelectionState {
                            anchor: 0,
                            head: plain.len(),
                            dragging: false,
                        });
                        EventPropagation::Stop
                    }
                    EditCommand::Copy => {
                        if let Some((start, end)) = selection.get().range()
                            && let Some(slice) = plain.get(start..end)
                        {
                            clipboard.write_text(slice);
                        }
                        EventPropagation::Stop
                    }
                    // Read-only: ignore mutating edit commands without modifying text.
                    _ => EventPropagation::Continue,
                }
            }
            _ => EventPropagation::Continue,
        });

        let highlighted = apply_selection_highlight(
            &self.spans,
            self.selection.get().range(),
            self.selection_color,
        );
        let mut style = self.style.clone().unwrap_or_default();
        if style.cursor.is_none() {
            style.cursor = Some(CursorShape::Text);
        }

        let mut node = WidgetNode::rich_text(highlighted).with_style(style);
        if let Some(key) = &self.semantic_key {
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Paragraph)
                    .with_label(self.plain.clone()),
            );
        }
        node
    }
}
