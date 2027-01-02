//! Shared inline Markdown span parser (`**bold**`, `*italic*`, `` `code` ``, `~~strike~~`)
//! and rich-text node builders reused by [`super::MarkdownView`] and
//! [`super::StreamingMarkdownView`].

use ironside_core::component::WidgetNode;
use ironside_core::rich_text::TextSpan;
use ironside_core::style::{FontWeight, Style};

use crate::ergonomics::StyledNode;
use crate::theme::ThemeTokens;

/// Parses inline Markdown spans (`**bold**`, `*italic*`, `` `code` ``, `~~strike~~`) into
/// themed [`TextSpan`]s without leaving raw delimiter markers in the output.
pub fn parse_inline_spans(text: &str, tokens: ThemeTokens) -> Vec<TextSpan> {
    let mut spans = Vec::new();
    let mut plain = String::new();
    let mut i = 0;

    let flush = |buf: &mut String, out: &mut Vec<TextSpan>| {
        if !buf.is_empty() {
            out.push(TextSpan::plain(std::mem::take(buf)).color(tokens.text_primary));
        }
    };

    while i < text.len() {
        let rest = &text[i..];
        if let Some(after) = rest.strip_prefix('`')
            && let Some(end) = after.find('`')
            && end > 0
        {
            flush(&mut plain, &mut spans);
            spans.push(
                TextSpan::plain(&after[..end])
                    .monospace()
                    .color(tokens.accent_primary)
                    .background(tokens.surface_control),
            );
            i += 1 + end + 1;
            continue;
        }
        if let Some(after) = rest.strip_prefix("**")
            && let Some(end) = after.find("**")
            && end > 0
        {
            flush(&mut plain, &mut spans);
            spans.push(
                TextSpan::plain(&after[..end])
                    .bold()
                    .color(tokens.text_primary),
            );
            i += end + 4;
            continue;
        }
        if let Some(after) = rest.strip_prefix("~~")
            && let Some(end) = after.find("~~")
            && end > 0
        {
            flush(&mut plain, &mut spans);
            spans.push(
                TextSpan::plain(&after[..end])
                    .strikethrough()
                    .color(tokens.text_primary),
            );
            i += end + 4;
            continue;
        }
        if let Some(after) = rest.strip_prefix('*')
            && !after.starts_with('*')
            && let Some(end) = after.find('*')
            && end > 0
        {
            flush(&mut plain, &mut spans);
            spans.push(
                TextSpan::plain(&after[..end])
                    .italic()
                    .color(tokens.text_primary),
            );
            i += end + 2;
            continue;
        }
        let Some(ch) = rest.chars().next() else {
            break;
        };
        plain.push(ch);
        i += ch.len_utf8();
    }

    flush(&mut plain, &mut spans);
    if spans.is_empty() {
        spans.push(TextSpan::plain("").color(tokens.text_primary));
    }
    spans
}

pub(super) fn rich_body(text: &str, tokens: ThemeTokens) -> WidgetNode {
    WidgetNode::rich_text(parse_inline_spans(text, tokens)).body()
}

pub(super) fn rich_heading(level: u8, text: &str, tokens: ThemeTokens) -> WidgetNode {
    let size = match level {
        1 => 22.0,
        2 => 18.0,
        _ => 15.0,
    };
    let spans: Vec<TextSpan> = parse_inline_spans(text, tokens)
        .into_iter()
        .map(|s| {
            let color = if s.style.monospace {
                s.style.color.unwrap_or(tokens.accent_primary)
            } else {
                tokens.text_title
            };
            s.bold().color(color).font_size(size)
        })
        .collect();
    WidgetNode::rich_text(spans).style_with(Style {
        font_size: Some(size),
        font_weight: Some(FontWeight::Bold),
        color: Some(tokens.text_title),
        ..Style::empty()
    })
}

pub(super) fn rich_quote(text: &str, tokens: ThemeTokens) -> WidgetNode {
    let spans: Vec<TextSpan> = parse_inline_spans(text, tokens)
        .into_iter()
        .map(|s| {
            if s.style.monospace {
                s
            } else {
                s.italic().color(tokens.text_muted)
            }
        })
        .collect();
    WidgetNode::rich_text(spans).muted()
}

pub(super) fn rich_table_header(text: &str, tokens: ThemeTokens) -> WidgetNode {
    let spans: Vec<TextSpan> = parse_inline_spans(text, tokens)
        .into_iter()
        .map(|s| {
            let color = if s.style.monospace {
                s.style.color.unwrap_or(tokens.accent_primary)
            } else {
                tokens.text_title
            };
            s.bold().color(color)
        })
        .collect();
    WidgetNode::rich_text(spans)
        .style_with(Style {
            font_weight: Some(FontWeight::Bold),
            color: Some(tokens.text_title),
            ..Style::empty()
        })
        .px(8.0)
        .py(4.0)
}
