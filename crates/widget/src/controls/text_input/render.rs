//! Caret, selection highlight, inline IME preedit, horizontal scroll window, vertical motion, and
//! [`ShapedParagraph`]-backed pointer hit-mapping helpers for [`super::TextInput`] (ADR-0036).

use std::sync::Arc;

use ironside_core::component::WidgetNode;
use ironside_core::geometry::{Insets, Point};
use ironside_core::rich_text::{TextSpan, TextSpanStyle};
use ironside_core::style::{
    CaretShape, Color, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Position, Style,
    TextModifiers, TextWrap,
};
use ironside_core::text::{
    DEFAULT_LINE_HEIGHT_RATIO, ParagraphSpec, ShapedParagraph, TextEditor, TextLayoutAffinity,
    WrapMode, active_text_layout_engine, next_grapheme_boundary,
};
use ironside_core::theme::ThemeTokens;
use ironside_reactivity::Signal;

use super::TextInputMode;

/// Caret thickness in logical pixels (1 CSS px bar).
pub(crate) const CARET_WIDTH: f32 = 1.0;

/// Shapes `text` into an immutable [`ShapedParagraph`] via the active [`TextLayoutEngine`].
pub(super) fn shape_input_paragraph(text: &str, font_size: f32) -> Arc<ShapedParagraph> {
    let spec = ParagraphSpec::plain(text, font_size)
        .line_height_ratio(DEFAULT_LINE_HEIGHT_RATIO)
        .wrap(WrapMode::None);
    active_text_layout_engine().layout_paragraph(&spec)
}

/// Computes `(scroll_x_chars, win_start_byte, win_end_byte)` keeping `cursor_byte` inside a
/// single-line input's logical `inner_width` using exact [`ShapedParagraph`] glyph coordinates.
pub(super) fn compute_single_line_window(
    display: &str,
    cursor_byte: usize,
    prev_scroll_chars: usize,
    inner_width: f32,
    font_size: f32,
) -> (usize, usize, usize) {
    if display.is_empty() || !inner_width.is_finite() || inner_width <= 0.0 {
        return (0, 0, display.len());
    }
    let para = shape_input_paragraph(display, font_size);
    let visible_w = (inner_width - CARET_WIDTH).max(1.0);
    let total_w = para.size().width;
    if total_w <= visible_w + 0.5 {
        return (0, 0, display.len());
    }

    let cursor_byte = para.clamp_boundary(cursor_byte);
    let caret_x = para
        .caret_rect(cursor_byte, TextLayoutAffinity::Downstream)
        .rect
        .x;
    let prev_scroll_byte = char_to_byte(display, prev_scroll_chars);
    let mut scroll_x = para
        .caret_rect(prev_scroll_byte, TextLayoutAffinity::Downstream)
        .rect
        .x;
    let max_scroll_x = (total_w - visible_w).max(0.0);
    scroll_x = scroll_x.clamp(0.0, max_scroll_x);
    if caret_x < scroll_x {
        scroll_x = caret_x;
    } else if caret_x > scroll_x + visible_w {
        scroll_x = caret_x - visible_w;
    }

    // Walk grapheme boundaries so scrolling never splits multi-byte characters or ZWJ emoji.
    let mut boundaries = Vec::new();
    let mut pos = 0usize;
    boundaries.push(0usize);
    while pos < display.len() {
        let next = next_grapheme_boundary(display, pos);
        if next <= pos {
            break;
        }
        boundaries.push(next);
        pos = next;
    }

    let x_of = |b: usize| -> f32 { para.caret_rect(b, TextLayoutAffinity::Downstream).rect.x };
    let mut win_start = 0usize;
    for &b in &boundaries {
        if b > cursor_byte {
            break;
        }
        let bx = x_of(b);
        win_start = b;
        if bx >= scroll_x - 0.5 && (caret_x - bx) <= visible_w + 0.5 {
            break;
        }
    }

    let start_x = x_of(win_start);
    let mut win_end = win_start;
    for &b in &boundaries {
        if b < win_start {
            continue;
        }
        if x_of(b) - start_x <= inner_width + 0.5 {
            win_end = b;
        } else {
            break;
        }
    }
    win_end = win_end.max(cursor_byte).min(display.len());

    let scroll_chars = display[..win_start].chars().count();
    (scroll_chars, win_start, win_end)
}

/// Keeps `scroll_x_sig` synchronized with `ed`'s caret for single-line / password inputs.
pub(super) fn sync_scroll_x(
    ed: &TextEditor,
    mode: TextInputMode,
    scroll_x_sig: &Signal<usize>,
    inner_width: f32,
    font_size: f32,
) {
    if mode == TextInputMode::MultiLine {
        return;
    }
    let masked = mode == TextInputMode::Password;
    let disp = ed.display_text(masked);
    let (next, _, _) = compute_single_line_window(
        &disp,
        display_cursor(ed, masked),
        scroll_x_sig.get(),
        inner_width,
        font_size,
    );
    if next != scroll_x_sig.get() {
        scroll_x_sig.set(next);
    }
}

/// Maps local `(x, y)` coordinates inside the input's content box to a grapheme-aligned UTF-8
/// byte offset using [`ShapedParagraph::hit_test_point`].
pub(super) fn byte_offset_for_point(
    ed: &TextEditor,
    local_x: f32,
    local_y: f32,
    font_size: f32,
    mode: TextInputMode,
    scroll_x_chars: usize,
) -> usize {
    if ed.text.is_empty() {
        return 0;
    }
    match mode {
        TextInputMode::MultiLine => {
            let para = shape_input_paragraph(&ed.text, font_size);
            para.hit_test_point(Point::new(local_x, local_y))
                .byte_offset
        }
        TextInputMode::SingleLine => {
            let start_byte = char_to_byte(&ed.text, scroll_x_chars);
            let visible = ed.text[start_byte..].split('\n').next().unwrap_or("");
            let para = shape_input_paragraph(visible, font_size);
            start_byte
                + para
                    .hit_test_point(Point::new(local_x, local_y))
                    .byte_offset
        }
        TextInputMode::Password => {
            let masked = "•".repeat(ed.text.chars().count());
            let start_byte = char_to_byte(&masked, scroll_x_chars);
            let visible = &masked[start_byte..];
            let para = shape_input_paragraph(visible, font_size);
            let hit_byte = start_byte
                + para
                    .hit_test_point(Point::new(local_x, local_y))
                    .byte_offset;
            let char_idx = masked[..hit_byte.min(masked.len())].chars().count();
            ed.byte_index_for_char_index(char_idx)
        }
    }
}

/// Moves the caret vertically by `delta_lines` while preserving visual `preferred_x` via
/// [`ShapedParagraph::move_vertically`].
pub(super) fn move_vertically(
    ed: &mut TextEditor,
    preferred_x: &Signal<Option<f32>>,
    delta_lines: i32,
    font_size: f32,
    extend_selection: bool,
) {
    let para = shape_input_paragraph(&ed.text, font_size);
    let cur = para.clamp_boundary(ed.cursor_position);
    let pref_x = preferred_x.get().unwrap_or_else(|| {
        let x = para.caret_rect(cur, TextLayoutAffinity::Downstream).rect.x;
        preferred_x.set(Some(x));
        x
    });
    let next = para.move_vertically(cur, pref_x, delta_lines);
    ed.set_cursor_at_byte(next, extend_selection);
}

fn char_to_byte(text: &str, char_idx: usize) -> usize {
    text.char_indices()
        .nth(char_idx)
        .map_or(text.len(), |(b, _)| b)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_input_lines(
    ed: &TextEditor,
    display: &str,
    is_focused: bool,
    caret_visible: bool,
    is_password: bool,
    placeholder: Option<&str>,
    font_size: f32,
    single_line_byte_window: Option<(usize, usize)>,
    tokens: ThemeTokens,
) -> Vec<WidgetNode> {
    let sel_bg = Color::rgba(
        tokens.accent_primary.r,
        tokens.accent_primary.g,
        tokens.accent_primary.b,
        110,
    );
    let full_cursor = display_cursor(ed, is_password);
    let full_sel = if is_focused && ed.has_selection() {
        Some(display_selection_range(ed, is_password))
    } else {
        None
    };
    let full_preedit = display_preedit_range(ed, is_password);

    let (view_text, view_cursor, sel_range, preedit_range) =
        if let Some((win_start, win_end)) = single_line_byte_window {
            let win_start = win_start.min(display.len());
            let win_end = win_end.max(win_start).min(display.len());
            let slice = &display[win_start..win_end];
            let clip_range = |r: (usize, usize)| -> Option<(usize, usize)> {
                let s = r.0.max(win_start).min(win_end);
                let e = r.1.max(win_start).min(win_end);
                (s < e).then_some((s - win_start, e - win_start))
            };
            (
                slice,
                full_cursor.saturating_sub(win_start).min(slice.len()),
                full_sel.and_then(clip_range),
                full_preedit.and_then(clip_range),
            )
        } else {
            (display, full_cursor, full_sel, full_preedit)
        };

    let is_single_line = single_line_byte_window.is_some();
    if is_focused {
        let caret_height = shape_input_paragraph(view_text, font_size)
            .caret_rect(view_cursor, TextLayoutAffinity::Downstream)
            .rect
            .height;
        let caret = Caret {
            visible: caret_visible,
            single_line: is_single_line,
            font_size,
            caret_height,
            color: tokens.text_primary,
            muted: tokens.text_muted,
            accent: tokens.accent_primary,
            sel_bg,
        };
        caret.lines(
            view_text,
            view_cursor,
            placeholder,
            sel_range,
            preedit_range,
        )
    } else {
        vec![text_node(
            placeholder.unwrap_or(view_text),
            if placeholder.is_some() {
                tokens.text_muted
            } else {
                tokens.text_primary
            },
            font_size,
            is_single_line,
        )]
    }
}

fn text_node(text: &str, color: Color, font_size: f32, single_line: bool) -> WidgetNode {
    WidgetNode::text(text).with_style(Style {
        color: Some(color),
        font_size: Some(font_size),
        text_wrap: single_line.then_some(TextWrap::NoWrap),
        ..Style::default()
    })
}

fn display_byte_offset(ed: &TextEditor, raw_pos: usize, masked: bool) -> usize {
    let mut idx = raw_pos.min(ed.text.len());
    while idx > 0 && !ed.text.is_char_boundary(idx) {
        idx -= 1;
    }
    if masked {
        ed.text[..idx].chars().count() * '•'.len_utf8()
    } else {
        idx
    }
}

pub(super) fn display_cursor(ed: &TextEditor, masked: bool) -> usize {
    display_byte_offset(ed, ed.cursor_position, masked) + ed.preedit.as_ref().map_or(0, String::len)
}

pub(super) fn display_selection_range(ed: &TextEditor, masked: bool) -> (usize, usize) {
    let (s, e) = ed.selection_range();
    (
        display_byte_offset(ed, s, masked),
        display_byte_offset(ed, e, masked),
    )
}

fn display_preedit_range(ed: &TextEditor, masked: bool) -> Option<(usize, usize)> {
    let pre = ed.preedit.as_ref()?;
    if pre.is_empty() {
        return None;
    }
    let start = display_byte_offset(ed, ed.cursor_position, masked);
    Some((start, start + pre.len()))
}

struct Caret {
    visible: bool,
    single_line: bool,
    font_size: f32,
    caret_height: f32,
    color: Color,
    muted: Color,
    accent: Color,
    sel_bg: Color,
}

impl Caret {
    /// Out-of-flow absolute-positioned caret overlay aligned with W3C CSS UI 4 / WHATWG HTML:
    /// never splits the text run or shifts glyph layout when the caret moves or blinks.
    fn bar(&self, caret_x: f32) -> WidgetNode {
        WidgetNode::container(vec![]).with_style(Style {
            position: Some(Position::Absolute),
            inset: Some(Insets::new(
                Some(0.0),
                None,
                Some(0.0),
                Some(caret_x.max(0.0)),
            )),
            width: Some(CARET_WIDTH),
            min_height: Some(self.caret_height),
            caret_shape: Some(CaretShape::Bar),
            background_color: Some(if self.visible {
                self.color
            } else {
                Color::rgba(0, 0, 0, 0)
            }),
            ..Style::default()
        })
    }

    fn styled_segment(
        &self,
        full_display: &str,
        seg_start: usize,
        seg_end: usize,
        sel: Option<(usize, usize)>,
        preedit: Option<(usize, usize)>,
    ) -> WidgetNode {
        let seg = &full_display[seg_start..seg_end];
        let has_sel = sel.is_some_and(|(s, e)| s < seg_end && e > seg_start);
        let has_pre = preedit.is_some_and(|(s, e)| s < seg_end && e > seg_start);
        if !has_sel && !has_pre {
            return text_node(seg, self.color, self.font_size, self.single_line);
        }

        let mut cuts = vec![seg_start, seg_end];
        for range in [sel, preedit].into_iter().flatten() {
            if range.0 > seg_start && range.0 < seg_end {
                cuts.push(range.0);
            }
            if range.1 > seg_start && range.1 < seg_end {
                cuts.push(range.1);
            }
        }
        cuts.sort_unstable();
        cuts.dedup();

        let mut spans = Vec::with_capacity(cuts.len());
        for pair in cuts.windows(2) {
            let (a, b) = (pair[0], pair[1]);
            if a >= b {
                continue;
            }
            let in_sel = sel.is_some_and(|(s, e)| a >= s && b <= e);
            let in_pre = preedit.is_some_and(|(s, e)| a >= s && b <= e);
            let style = TextSpanStyle {
                color: Some(if in_pre { self.accent } else { self.color }),
                font_size: Some(self.font_size),
                underline: in_pre,
                background_color: in_sel.then_some(self.sel_bg),
                ..TextSpanStyle::default()
            };
            spans.push(TextSpan {
                text: full_display[a..b].to_string(),
                style,
            });
        }
        WidgetNode::rich_text(spans).with_style(Style {
            color: Some(self.color),
            font_size: Some(self.font_size),
            text_modifiers: has_pre.then_some(TextModifiers::UNDERLINE),
            text_wrap: self.single_line.then_some(TextWrap::NoWrap),
            ..Style::default()
        })
    }

    fn lines(
        &self,
        display: &str,
        cursor: usize,
        placeholder: Option<&str>,
        sel: Option<(usize, usize)>,
        preedit: Option<(usize, usize)>,
    ) -> Vec<WidgetNode> {
        let cursor = cursor.min(display.len());
        let line_start = display[..cursor].rfind('\n').map_or(0, |i| i + 1);
        let line_end = display[cursor..]
            .find('\n')
            .map_or(display.len(), |i| cursor + i);

        let mut out = Vec::new();
        if line_start > 0 {
            out.push(self.styled_segment(display, 0, line_start - 1, sel, preedit));
        }
        let line_text = &display[line_start..line_end];
        let local_cursor = cursor.saturating_sub(line_start).min(line_text.len());
        let caret_x = if line_text.is_empty() {
            0.0
        } else {
            shape_input_paragraph(line_text, self.font_size)
                .caret_rect(local_cursor, TextLayoutAffinity::Downstream)
                .rect
                .x
        };

        let mut row = Vec::new();
        if line_end > line_start {
            row.push(self.styled_segment(display, line_start, line_end, sel, preedit));
        } else if let Some(hint) = placeholder {
            row.push(text_node(
                hint,
                self.muted,
                self.font_size,
                self.single_line,
            ));
        }
        row.push(self.bar(caret_x));
        out.push(WidgetNode::container(row).with_style(Style {
            position: Some(Position::Relative),
            min_height: Some(self.caret_height),
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 0.0,
            })),
            ..Style::default()
        }));
        if line_end < display.len() {
            out.push(self.styled_segment(display, line_end + 1, display.len(), sel, preedit));
        }
        out
    }
}

#[cfg(test)]
pub(crate) fn caret_lines_for_test(ed: &TextEditor) -> usize {
    let display = ed.display_text(false);
    build_input_lines(
        ed,
        &display,
        true,
        true,
        false,
        None,
        14.0,
        None,
        ThemeTokens::dark(),
    )
    .len()
}
