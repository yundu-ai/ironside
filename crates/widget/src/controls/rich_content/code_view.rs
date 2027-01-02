//! Scrollable monospace [`CodeView`] with line-number gutter and lightweight syntax highlighting.

use ironside_core::component::{BuildContext, Component, WidgetNode, WidgetSemantics};
use ironside_core::geometry::Insets;
use ironside_core::rich_text::TextSpan;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{
    Border, BorderStyle, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style,
};

use crate::theme::{ThemeTokens, current_theme_tokens};

/// Syntax highlighting mode for [`CodeView`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CodeLanguage {
    Rust,
    Json,
    #[default]
    Plain,
}

impl CodeLanguage {
    /// Resolves a fenced Markdown language tag into a [`CodeLanguage`].
    pub fn from_fence(tag: &str) -> Self {
        match tag.trim().to_ascii_lowercase().as_str() {
            "rust" | "rs" => Self::Rust,
            "json" | "jsonc" => Self::Json,
            _ => Self::Plain,
        }
    }
}

const RUST_KEYWORDS: &[&str] = &[
    "as", "async", "await", "break", "const", "continue", "crate", "else", "enum", "extern",
    "false", "fn", "for", "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub",
    "ref", "return", "self", "Self", "static", "struct", "super", "trait", "true", "type",
    "unsafe", "use", "where", "while",
];

fn flush_plain(buf: &mut String, out: &mut Vec<TextSpan>, tokens: ThemeTokens) {
    if !buf.is_empty() {
        out.push(
            TextSpan::plain(std::mem::take(buf))
                .monospace()
                .color(tokens.text_primary),
        );
    }
}

fn scan_quoted_string(s: &str) -> usize {
    let mut chars = s.char_indices();
    let _ = chars.next(); // opening '"'
    let mut escaped = false;
    for (idx, ch) in chars {
        if escaped {
            escaped = false;
            continue;
        }
        if ch == '\\' {
            escaped = true;
        } else if ch == '"' {
            return idx + 1;
        }
    }
    s.len()
}

fn highlight_rust_line(line: &str, tokens: ThemeTokens) -> Vec<TextSpan> {
    let mut spans = Vec::new();
    let mut plain = String::new();
    let mut i = 0;

    while i < line.len() {
        let rest = &line[i..];
        if rest.starts_with("//") {
            flush_plain(&mut plain, &mut spans, tokens);
            spans.push(
                TextSpan::plain(rest)
                    .monospace()
                    .italic()
                    .color(tokens.text_muted),
            );
            break;
        }
        let Some(ch) = rest.chars().next() else {
            break;
        };
        if ch == '"' {
            flush_plain(&mut plain, &mut spans, tokens);
            let len = scan_quoted_string(rest);
            spans.push(
                TextSpan::plain(&rest[..len])
                    .monospace()
                    .color(tokens.status_success),
            );
            i += len;
        } else if ch.is_ascii_digit() {
            flush_plain(&mut plain, &mut spans, tokens);
            let end = rest
                .char_indices()
                .find(|&(_, c)| !(c.is_ascii_alphanumeric() || c == '_' || c == '.'))
                .map(|(idx, _)| idx)
                .unwrap_or(rest.len());
            spans.push(
                TextSpan::plain(&rest[..end])
                    .monospace()
                    .color(tokens.status_warning),
            );
            i += end;
        } else if ch.is_ascii_alphabetic() || ch == '_' {
            let end = rest
                .char_indices()
                .find(|&(_, c)| !(c.is_ascii_alphanumeric() || c == '_'))
                .map(|(idx, _)| idx)
                .unwrap_or(rest.len());
            let word = &rest[..end];
            if RUST_KEYWORDS.contains(&word) {
                flush_plain(&mut plain, &mut spans, tokens);
                spans.push(
                    TextSpan::plain(word)
                        .monospace()
                        .bold()
                        .color(tokens.accent_primary),
                );
            } else {
                plain.push_str(word);
            }
            i += end;
        } else {
            plain.push(ch);
            i += ch.len_utf8();
        }
    }

    flush_plain(&mut plain, &mut spans, tokens);
    if spans.is_empty() {
        spans.push(TextSpan::plain(" ").monospace().color(tokens.text_primary));
    }
    spans
}

fn highlight_json_line(line: &str, tokens: ThemeTokens) -> Vec<TextSpan> {
    let mut spans = Vec::new();
    let mut plain = String::new();
    let mut i = 0;

    while i < line.len() {
        let rest = &line[i..];
        let Some(ch) = rest.chars().next() else {
            break;
        };
        if ch == '"' {
            flush_plain(&mut plain, &mut spans, tokens);
            let len = scan_quoted_string(rest);
            let after = rest[len..].trim_start();
            let is_key = after.starts_with(':');
            let mut span = TextSpan::plain(&rest[..len]).monospace();
            if is_key {
                span = span.bold().color(tokens.accent_primary);
            } else {
                span = span.color(tokens.status_success);
            }
            spans.push(span);
            i += len;
        } else if ch.is_ascii_digit()
            || (ch == '-' && rest[1..].starts_with(|c: char| c.is_ascii_digit()))
        {
            flush_plain(&mut plain, &mut spans, tokens);
            let end = rest
                .char_indices()
                .enumerate()
                .find(|&(pos, (_, c))| {
                    if pos == 0 && c == '-' {
                        return false;
                    }
                    !(c.is_ascii_digit() || matches!(c, '.' | 'e' | 'E' | '+' | '-'))
                })
                .map(|(_, (idx, _))| idx)
                .unwrap_or(rest.len());
            spans.push(
                TextSpan::plain(&rest[..end])
                    .monospace()
                    .color(tokens.status_warning),
            );
            i += end;
        } else if ch.is_ascii_alphabetic() {
            let end = rest
                .char_indices()
                .find(|&(_, c)| !c.is_ascii_alphabetic())
                .map(|(idx, _)| idx)
                .unwrap_or(rest.len());
            let word = &rest[..end];
            if matches!(word, "true" | "false" | "null") {
                flush_plain(&mut plain, &mut spans, tokens);
                spans.push(
                    TextSpan::plain(word)
                        .monospace()
                        .bold()
                        .color(tokens.accent_primary),
                );
            } else {
                plain.push_str(word);
            }
            i += end;
        } else {
            plain.push(ch);
            i += ch.len_utf8();
        }
    }

    flush_plain(&mut plain, &mut spans, tokens);
    if spans.is_empty() {
        spans.push(TextSpan::plain(" ").monospace().color(tokens.text_primary));
    }
    spans
}

/// Tokenizes a single line of source code into themed [`TextSpan`]s.
pub fn highlight_code_line(
    line: &str,
    language: CodeLanguage,
    tokens: ThemeTokens,
) -> Vec<TextSpan> {
    match language {
        CodeLanguage::Rust => highlight_rust_line(line, tokens),
        CodeLanguage::Json => highlight_json_line(line, tokens),
        CodeLanguage::Plain => {
            let content = if line.is_empty() { " " } else { line };
            vec![
                TextSpan::plain(content)
                    .monospace()
                    .color(tokens.text_primary),
            ]
        }
    }
}

/// Scrollable monospace code viewer with line-number gutter and syntax highlighting.
pub struct CodeView {
    source: String,
    language: CodeLanguage,
    show_line_numbers: bool,
    height: Option<f32>,
    font_size: f32,
    semantic_key: Option<SemanticKey>,
}

impl CodeView {
    pub fn new(source: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            language: CodeLanguage::Plain,
            show_line_numbers: true,
            height: None,
            font_size: 13.0,
            semantic_key: None,
        }
    }

    pub fn language(mut self, language: CodeLanguage) -> Self {
        self.language = language;
        self
    }

    pub fn show_line_numbers(mut self, show: bool) -> Self {
        self.show_line_numbers = show;
        self
    }

    pub fn height(mut self, height: f32) -> Self {
        self.height = Some(height.max(40.0));
        self
    }

    pub fn font_size(mut self, font_size: f32) -> Self {
        if font_size.is_finite() && font_size >= 8.0 {
            self.font_size = font_size;
        }
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

impl Component for CodeView {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let raw_lines: Vec<&str> = if self.source.is_empty() {
            vec![""]
        } else {
            self.source.lines().collect()
        };
        let gutter_chars = raw_lines.len().to_string().len().max(2);
        let gutter_width = (gutter_chars as f32) * (self.font_size * 0.65) + 8.0;

        let rows: Vec<WidgetNode> = raw_lines
            .iter()
            .enumerate()
            .map(|(idx, line)| {
                let spans = highlight_code_line(line, self.language, tokens);
                let code_node = WidgetNode::rich_text(spans).with_style(Style {
                    font_size: Some(self.font_size),
                    font_family: Some("monospace".into()),
                    color: Some(tokens.text_primary),
                    ..Style::empty()
                });
                let mut row_children = Vec::with_capacity(2);
                if self.show_line_numbers {
                    row_children.push(
                        WidgetNode::text(format!("{:>width$}", idx + 1, width = gutter_chars))
                            .with_style(Style {
                                width: Some(gutter_width),
                                font_size: Some(self.font_size),
                                font_family: Some("monospace".into()),
                                color: Some(tokens.text_muted),
                                ..Style::empty()
                            }),
                    );
                }
                row_children.push(code_node);
                WidgetNode::container(row_children).with_style(Style {
                    layout: Some(LayoutMode::Flex(FlexLayout {
                        direction: FlexDirection::Row,
                        main_align: FlexAlign::Start,
                        cross_align: FlexAlign::Start,
                        gap: 8.0,
                    })),
                    ..Style::default()
                })
            })
            .collect();

        let mut node = WidgetNode::container(rows).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 2.0,
            })),
            height: self.height,
            padding: Some(Insets::all(10.0)),
            overflow: Some(Overflow::Auto),
            background_color: Some(tokens.surface_panel),
            border: Some(Border {
                width: 1.0,
                color: tokens.border_normal,
                style: BorderStyle::Solid,
            }),
            corner_radius: Some(6.0),
            ..Style::default()
        });

        if let Some(key) = &self.semantic_key {
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Code)
                    .with_value(self.source.clone()),
            );
        }
        node
    }
}
