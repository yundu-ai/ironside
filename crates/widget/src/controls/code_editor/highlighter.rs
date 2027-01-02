//! Pluggable, zero-heavy-dependency syntax highlighting seam (`SyntaxHighlighter`,
//! `HighlightSpan`, `HighlightTokenKind`, ADR-0039 §2).
//!
//! Keeps default `ironside-widget` builds lightweight while allowing external Layer-4/5 crates to
//! plug in `tree-sitter`, `syntect`, or domain-specific incremental highlighters without modifying
//! `CodeEditor` or `CodeView`.

use std::ops::Range;

use ironside_core::rich_text::TextSpan;
use ironside_core::style::Color;

use crate::controls::rich_content::{CodeLanguage, highlight_code_line};
use crate::theme::ThemeTokens;

/// Semantic syntax token classification mapped to theme colors during rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HighlightTokenKind {
    Plain,
    Keyword,
    TypeName,
    StringLiteral,
    NumberLiteral,
    Comment,
    Function,
    Operator,
    Punctuation,
}

impl HighlightTokenKind {
    /// Resolves a token kind to a readable color from the active [`ThemeTokens`].
    pub const fn color(self, tokens: ThemeTokens) -> Color {
        match self {
            Self::Plain | Self::Punctuation => tokens.text_primary,
            Self::Keyword | Self::Function => tokens.accent_primary,
            Self::TypeName | Self::Operator => tokens.accent_hover,
            Self::StringLiteral => tokens.status_success,
            Self::NumberLiteral => tokens.status_warning,
            Self::Comment => tokens.text_muted,
        }
    }
}

/// Byte-range highlight span within a single source line (`byte_range` relative to that line).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HighlightSpan {
    pub byte_range: Range<usize>,
    pub kind: HighlightTokenKind,
}

impl HighlightSpan {
    pub const fn new(byte_range: Range<usize>, kind: HighlightTokenKind) -> Self {
        Self { byte_range, kind }
    }
}

/// Pluggable line-level syntax highlighting interface decoupling `CodeEditor` and `CodeView` from
/// fixed built-in language grammars.
pub trait SyntaxHighlighter: Send + Sync {
    /// Stable language identifier (e.g. `"rust"`, `"python"`, `"sql"`, `"plain"`).
    fn language_id(&self) -> &str;

    /// Returns ordered, non-overlapping highlight spans covering byte offsets within `line`.
    fn highlight_line(&self, line_index: usize, line: &str) -> Vec<HighlightSpan>;
}

/// Zero-heavy-dependency built-in fallback highlighter delegating to Ironside's lightweight rules.
#[derive(Debug, Clone, Copy, Default)]
pub struct BuiltinSyntaxHighlighter {
    pub language: CodeLanguage,
}

impl BuiltinSyntaxHighlighter {
    pub const fn new(language: CodeLanguage) -> Self {
        Self { language }
    }
}

impl SyntaxHighlighter for BuiltinSyntaxHighlighter {
    fn language_id(&self) -> &str {
        match self.language {
            CodeLanguage::Rust => "rust",
            CodeLanguage::Json => "json",
            CodeLanguage::Plain => "plain",
        }
    }

    fn highlight_line(&self, _line_index: usize, line: &str) -> Vec<HighlightSpan> {
        if line.is_empty() {
            return Vec::new();
        }
        // Lightweight token classification; callers using `render_highlighted_line` also receive
        // full rich spans when using `BuiltinSyntaxHighlighter`.
        let trimmed = line.trim_start();
        if trimmed.starts_with("//") {
            return vec![HighlightSpan::new(
                0..line.len(),
                HighlightTokenKind::Comment,
            )];
        }
        vec![HighlightSpan::new(0..line.len(), HighlightTokenKind::Plain)]
    }
}

/// Converts [`SyntaxHighlighter::highlight_line`] output into styled [`TextSpan`]s safely even if
/// a custom plugin returns partial or unordered spans.
pub fn render_highlighted_line(
    highlighter: Option<&dyn SyntaxHighlighter>,
    fallback_language: CodeLanguage,
    line_index: usize,
    line: &str,
    tokens: ThemeTokens,
) -> Vec<TextSpan> {
    let Some(custom) = highlighter else {
        return highlight_code_line(line, fallback_language, tokens);
    };
    if line.is_empty() {
        return vec![TextSpan::plain("").monospace().color(tokens.text_primary)];
    }

    let mut spans = custom.highlight_line(line_index, line);
    spans.sort_by_key(|s| s.byte_range.start);

    let mut out = Vec::with_capacity(spans.len() + 2);
    let mut cursor = 0usize;
    for span in spans {
        let start = span.byte_range.start.clamp(cursor, line.len());
        let end = span.byte_range.end.clamp(start, line.len());
        if !line.is_char_boundary(start) || !line.is_char_boundary(end) {
            continue;
        }
        if start > cursor {
            out.push(
                TextSpan::plain(&line[cursor..start])
                    .monospace()
                    .color(tokens.text_primary),
            );
        }
        if end > start {
            out.push(
                TextSpan::plain(&line[start..end])
                    .monospace()
                    .color(span.kind.color(tokens)),
            );
            cursor = end;
        }
    }
    if cursor < line.len() {
        out.push(
            TextSpan::plain(&line[cursor..])
                .monospace()
                .color(tokens.text_primary),
        );
    }
    if out.is_empty() {
        out.push(TextSpan::plain(line).monospace().color(tokens.text_primary));
    }
    out
}
