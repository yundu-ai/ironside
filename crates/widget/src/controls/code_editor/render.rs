//! Syntax-highlighted row layout, [`ShapedParagraph`]-backed gutter geometry, caret bar,
//! vertical motion, and glyph-accurate pointer hit-testing for [`super::CodeEditor`] (ADR-0036).

use std::sync::Arc;

use ironside_core::component::WidgetNode;
use ironside_core::geometry::{Insets, Point};
use ironside_core::rich_text::TextSpan;
use ironside_core::style::{
    CaretShape, Color, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Position, Style,
};
use ironside_core::text::{
    DEFAULT_LINE_HEIGHT_RATIO, ParagraphSpec, ShapedParagraph, TextEditor, TextLayoutAffinity,
    WrapMode, active_text_layout_engine,
};
use ironside_reactivity::Signal;

use crate::theme::ThemeTokens;

use super::super::rich_content::CodeLanguage;
use super::highlighter::{SyntaxHighlighter, render_highlighted_line};
use super::{BORDER_WIDTH, LINE_GAP, PADDING, ROW_GAP};

const CARET_WIDTH: f32 = 1.5;

/// Shapes `text` using the editor's monospace typography and exact `LINE_GAP` row spacing.
pub(super) fn shape_code_paragraph(text: &str, font_size: f32) -> Arc<ShapedParagraph> {
    let spec = ParagraphSpec::plain(text, font_size)
        .font_family("monospace")
        .line_height_ratio(DEFAULT_LINE_HEIGHT_RATIO)
        .line_gap(LINE_GAP)
        .wrap(WrapMode::None);
    active_text_layout_engine().layout_paragraph(&spec)
}

/// Computes `(digit_columns, gutter_width_px)` by shaping sample line-number digits with the
/// active [`TextLayoutEngine`].
pub(super) fn gutter_metrics(line_count: usize, font_size: f32) -> (usize, f32) {
    let chars = line_count.max(1).to_string().len().max(2);
    let sample = "0".repeat(chars);
    let digits_w = shape_code_paragraph(&sample, font_size).size().width.ceil();
    (chars, digits_w + 8.0)
}

/// Returns the `(x, y)` origin of code glyph coordinates inside [`super::CodeEditor`]'s local box.
pub(super) fn code_content_origin(text: &str, font_size: f32, show_nums: bool) -> (f32, f32) {
    let gutter_px = if show_nums {
        gutter_metrics(text.split('\n').count(), font_size).1 + ROW_GAP
    } else {
        0.0
    };
    (BORDER_WIDTH + PADDING + gutter_px, BORDER_WIDTH + PADDING)
}

/// Maps widget-local `(x, y)` coordinates to a grapheme-aligned UTF-8 byte offset via
/// [`ShapedParagraph::hit_test_point`].
pub(super) fn hit_byte(text: &str, local: (f32, f32), font_size: f32, show_nums: bool) -> usize {
    if text.is_empty() {
        return 0;
    }
    let (origin_x, origin_y) = code_content_origin(text, font_size, show_nums);
    let para = shape_code_paragraph(text, font_size);
    para.hit_test_point(Point::new(local.0 - origin_x, local.1 - origin_y))
        .byte_offset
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
    let para = shape_code_paragraph(&ed.text, font_size);
    let cur = para.clamp_boundary(ed.cursor_position);
    let pref_x = preferred_x.get().unwrap_or_else(|| {
        let x = para.caret_rect(cur, TextLayoutAffinity::Downstream).rect.x;
        preferred_x.set(Some(x));
        x
    });
    let next = para.move_vertically(cur, pref_x, delta_lines);
    ed.set_cursor_at_byte(next, extend_selection);
}

#[allow(clippy::too_many_arguments)]
pub(super) fn build_code_rows(
    display: &str,
    cursor: usize,
    sel: Option<(usize, usize)>,
    preedit_range: Option<(usize, usize)>,
    is_focused: bool,
    caret_visible: bool,
    language: CodeLanguage,
    highlighter: Option<&dyn SyntaxHighlighter>,
    show_line_numbers: bool,
    font_size: f32,
    tokens: ThemeTokens,
) -> Vec<WidgetNode> {
    let raw_lines: Vec<&str> = display.split('\n').collect();
    let (gutter_chars, gutter_w) = gutter_metrics(raw_lines.len(), font_size);
    let caret_height = shape_code_paragraph(display, font_size)
        .caret_rect(cursor, TextLayoutAffinity::Downstream)
        .rect
        .height;
    let sel_bg = Color::rgba(
        tokens.accent_primary.r,
        tokens.accent_primary.g,
        tokens.accent_primary.b,
        110,
    );
    let mut line_start = 0usize;
    let mut rows = Vec::with_capacity(raw_lines.len());

    for (idx, line) in raw_lines.iter().enumerate() {
        let line_end = line_start + line.len();
        let on_line = is_focused && cursor >= line_start && cursor <= line_end;
        let line_sel = sel.and_then(|(s, e)| {
            let s2 = s.max(line_start).min(line_end);
            let e2 = e.max(line_start).min(line_end);
            (s2 < e2).then_some((s2 - line_start, e2 - line_start))
        });
        let line_preedit = preedit_range.and_then(|(s, e)| {
            let s2 = s.max(line_start).min(line_end);
            let e2 = e.max(line_start).min(line_end);
            (s2 < e2).then_some((s2 - line_start, e2 - line_start))
        });

        let spans = apply_range_style(
            apply_selection(
                render_highlighted_line(highlighter, language, idx, line, tokens),
                0,
                line_sel,
                sel_bg,
            ),
            0,
            line_preedit,
            |style| style.underline = true,
        );
        let code_cell = if on_line {
            let col = cursor.saturating_sub(line_start).min(line.len());
            let caret_x = if line.is_empty() {
                0.0
            } else {
                shape_code_paragraph(line, font_size)
                    .caret_rect(col, TextLayoutAffinity::Downstream)
                    .rect
                    .x
            };
            WidgetNode::container(vec![
                rich_code_node(spans, font_size, tokens.text_primary),
                caret_bar(caret_visible, caret_height, caret_x, tokens.text_primary),
            ])
            .with_style(Style {
                position: Some(Position::Relative),
                min_height: Some(caret_height),
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Row,
                    cross_align: FlexAlign::Stretch,
                    ..FlexLayout::default()
                })),
                ..Style::default()
            })
        } else {
            rich_code_node(spans, font_size, tokens.text_primary)
        };

        let mut row_children = Vec::with_capacity(2);
        if show_line_numbers {
            row_children.push(
                WidgetNode::text(format!("{:>width$}", idx + 1, width = gutter_chars)).with_style(
                    Style {
                        width: Some(gutter_w),
                        font_size: Some(font_size),
                        font_family: Some("monospace".into()),
                        color: Some(if on_line {
                            tokens.text_primary
                        } else {
                            tokens.text_muted
                        }),
                        ..Style::empty()
                    },
                ),
            );
        }
        row_children.push(code_cell);
        rows.push(WidgetNode::container(row_children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                gap: ROW_GAP,
                ..FlexLayout::default()
            })),
            ..Style::default()
        }));
        line_start = (line_end + 1).min(display.len());
    }
    rows
}

fn rich_code_node(spans: Vec<TextSpan>, font_size: f32, color: Color) -> WidgetNode {
    WidgetNode::rich_text(spans).with_style(Style {
        font_size: Some(font_size),
        font_family: Some("monospace".into()),
        color: Some(color),
        ..Style::empty()
    })
}

/// Out-of-flow absolute-positioned caret overlay aligned with W3C CSS UI 4 / WHATWG HTML.
fn caret_bar(visible: bool, caret_height: f32, caret_x: f32, color: Color) -> WidgetNode {
    WidgetNode::container(vec![]).with_style(Style {
        position: Some(Position::Absolute),
        inset: Some(Insets::new(
            Some(0.0),
            None,
            Some(0.0),
            Some(caret_x.max(0.0)),
        )),
        width: Some(CARET_WIDTH),
        min_height: Some(caret_height),
        caret_shape: Some(CaretShape::Bar),
        background_color: Some(if visible { color } else { Color::transparent() }),
        ..Style::default()
    })
}

fn apply_selection(
    spans: Vec<TextSpan>,
    base: usize,
    sel: Option<(usize, usize)>,
    bg: Color,
) -> Vec<TextSpan> {
    apply_range_style(spans, base, sel, |style| style.background_color = Some(bg))
}

fn apply_range_style(
    spans: Vec<TextSpan>,
    base: usize,
    range: Option<(usize, usize)>,
    mutate: impl Fn(&mut ironside_core::rich_text::TextSpanStyle),
) -> Vec<TextSpan> {
    let Some((s, e)) = range else { return spans };
    let mut out = Vec::with_capacity(spans.len() + 2);
    let mut pos = base;
    for span in spans {
        let len = span.text.len();
        let end = pos + len;
        if e <= pos || s >= end {
            out.push(span);
        } else {
            let a = s.saturating_sub(pos).min(len);
            let b = e.saturating_sub(pos).min(len);
            if a > 0 {
                out.push(TextSpan {
                    text: span.text[..a].to_string(),
                    style: span.style.clone(),
                });
            }
            if b > a {
                let mut hi = span.style.clone();
                mutate(&mut hi);
                out.push(TextSpan {
                    text: span.text[a..b].to_string(),
                    style: hi,
                });
            }
            if b < len {
                out.push(TextSpan {
                    text: span.text[b..].to_string(),
                    style: span.style,
                });
            }
        }
        pos = end;
    }
    out
}
