//! Read-only selectable and copyable text control with [`ShapedParagraph`]-backed glyph-accurate
//! pointer hit-testing and multi-line/BiDi drag selection (ADR-0036).

use std::sync::Arc;

use ironside_core::component::{
    BuildContext, Clipboard, Component, Event, EventPropagation, PointerButton, PointerEventKind,
    WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::Point;
use ironside_core::rich_text::{TextSpan, rich_text_plain};
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{Color, CursorShape, Style};
use ironside_core::text::{
    DEFAULT_LAYOUT_FONT_SIZE, DEFAULT_LINE_HEIGHT_RATIO, FixedCellTextLayoutEngine, ParagraphSpec,
    SelectionRect, ShapedParagraph, TextLayoutEngine, active_text_layout_engine,
};
use ironside_engine::runtime::{
    EditCommand, Keymap, MemoryClipboard, release_pointer_capture, request_pointer_capture,
};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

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
    fixed_char_width: Option<f32>,
    selection_color: Option<Color>,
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
            fixed_char_width: None,
            selection_color: None,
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

    /// Overrides the active [`TextLayoutEngine`] with a fixed-cell width (primarily for
    /// deterministic cell-grid tests).
    pub fn char_width(mut self, width: f32) -> Self {
        if width.is_finite() && width > 0.5 {
            self.fixed_char_width = Some(width);
        }
        self
    }

    pub fn selection_color(mut self, color: Color) -> Self {
        self.selection_color = Some(color);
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

    /// Shapes this control's spans into an immutable [`ShapedParagraph`].
    pub fn shaped_paragraph(&self) -> Arc<ShapedParagraph> {
        shape_selectable_paragraph(&self.spans, self.style.as_ref(), self.fixed_char_width)
    }

    /// Returns glyph-accurate visual selection rectangles for the active selection range.
    pub fn selection_rects(&self) -> Vec<SelectionRect> {
        let Some((start, end)) = self.selection.get().range() else {
            return Vec::new();
        };
        self.shaped_paragraph().selection_rects(start..end)
    }
}

fn content_origin(style: Option<&Style>) -> (f32, f32) {
    let pad = style.and_then(|s| s.padding).unwrap_or_default();
    let bw = style
        .and_then(|s| s.border)
        .map_or(0.0, |b| b.width.max(0.0));
    (pad.left + bw, pad.top + bw)
}

fn shape_selectable_paragraph(
    spans: &[TextSpan],
    style: Option<&Style>,
    fixed_char_width: Option<f32>,
) -> Arc<ShapedParagraph> {
    let base_fs = style
        .and_then(|s| s.font_size)
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(DEFAULT_LAYOUT_FONT_SIZE);
    let pad = style.and_then(|s| s.padding).unwrap_or_default();
    let bw = style
        .and_then(|s| s.border)
        .map_or(0.0, |b| b.width.max(0.0));
    let max_width = style
        .and_then(|s| s.width.or(s.max_width))
        .filter(|w| w.is_finite() && *w > 0.0)
        .map(|w| (w - pad.left - pad.right - bw * 2.0).max(1.0));

    let mut spec = ParagraphSpec::from_rich_spans(spans, base_fs);
    spec.line_height_ratio = DEFAULT_LINE_HEIGHT_RATIO;
    spec.apply_style(style, max_width);

    if let Some(cell_w) = fixed_char_width {
        FixedCellTextLayoutEngine::new(cell_w, None).layout_paragraph(&spec)
    } else {
        active_text_layout_engine().layout_paragraph(&spec)
    }
}

fn hit_byte_for_point(
    spans: &[TextSpan],
    style: Option<&Style>,
    fixed_char_width: Option<f32>,
    local: (f32, f32),
) -> usize {
    if spans.iter().all(|s| s.text.is_empty()) {
        return 0;
    }
    let (ox, oy) = content_origin(style);
    let paragraph = shape_selectable_paragraph(spans, style, fixed_char_width);
    paragraph
        .hit_test_point(Point::new(local.0 - ox, local.1 - oy))
        .byte_offset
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
        let spans = self.spans.clone();
        let style_for_hit = self.style.clone();
        let selection = self.selection;
        let clipboard = Arc::clone(&self.clipboard);
        let keymap = self.keymap.clone();
        let fixed_char_width = self.fixed_char_width;

        let widget_id = ctx.widget_id();
        ctx.on_event(move |event| match event {
            Event::Pointer(p) => match p.kind {
                PointerEventKind::Down if p.button == PointerButton::Left => {
                    let offset = hit_byte_for_point(
                        &spans,
                        style_for_hit.as_ref(),
                        fixed_char_width,
                        p.local_position(),
                    );
                    if p.click_count >= 3 {
                        selection.set(TextSelectionState {
                            anchor: 0,
                            head: plain.len(),
                            dragging: false,
                        });
                    } else if p.click_count == 2 {
                        let mut ed = ironside_core::text::TextEditor::with_text(plain.clone());
                        ed.select_word_at_byte(offset);
                        let (start, end) = ed.selection_range();
                        selection.set(TextSelectionState {
                            anchor: start,
                            head: end,
                            dragging: false,
                        });
                    } else {
                        selection.set(TextSelectionState {
                            anchor: offset,
                            head: offset,
                            dragging: true,
                        });
                        request_pointer_capture(p.pointer_id, widget_id);
                    }
                    EventPropagation::Stop
                }
                PointerEventKind::Move => {
                    let mut st = selection.get();
                    if st.dragging {
                        st.head = hit_byte_for_point(
                            &spans,
                            style_for_hit.as_ref(),
                            fixed_char_width,
                            p.local_position(),
                        );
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
                        release_pointer_capture(p.pointer_id);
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

        let tokens = current_theme_tokens();
        let selection_color = self.selection_color.unwrap_or_else(|| {
            let a = tokens.accent_primary;
            Color::rgba(a.r, a.g, a.b, 110)
        });
        let highlighted =
            apply_selection_highlight(&self.spans, self.selection.get().range(), selection_color);
        let mut style = self.style.clone().unwrap_or_default();
        if style.color.is_none() {
            style.color = Some(tokens.text_primary);
        }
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
