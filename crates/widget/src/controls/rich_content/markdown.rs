//! Pure-Rust Markdown subset parser and themed [`MarkdownView`] renderer with
//! [`ShapedParagraph`]-backed rich-text geometry queries (ADR-0036).

use std::ops::Range;
use std::sync::Arc;

use ironside_core::component::{BuildContext, Component, WidgetNode, WidgetSemantics};
use ironside_core::geometry::{Insets, Point};
use ironside_core::rich_text::{TextSpan, rich_text_plain};
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    Border, BorderSides, BorderStyle, Color, FlexAlign, FlexDirection, FlexLayout, FontWeight,
    LayoutMode, Style,
};
use ironside_core::text::{
    DEFAULT_LINE_HEIGHT_RATIO, HitTestResult, ParagraphSpec, SelectionRect, ShapedParagraph,
    active_text_layout_engine,
};

use crate::theme::{ThemeTokens, current_theme_tokens};

use super::code_view::{CodeLanguage, CodeView};
pub use super::inline::parse_inline_spans;

/// Parsed block element emitted by [`parse_markdown_blocks`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MarkdownBlock {
    Heading {
        level: u8,
        text: String,
    },
    HorizontalRule,
    Blockquote(String),
    ListItem {
        ordered: bool,
        marker: String,
        text: String,
    },
    CodeBlock {
        lang: Option<String>,
        code: String,
    },
    Paragraph(String),
}

fn is_horizontal_rule(trimmed: &str) -> bool {
    if trimmed.len() < 3 {
        return false;
    }
    let first = trimmed.as_bytes()[0];
    if !matches!(first, b'-' | b'*' | b'_') {
        return false;
    }
    let count = trimmed.bytes().filter(|&b| b == first).count();
    count >= 3 && trimmed.bytes().all(|b| b == first || b == b' ')
}

fn parse_ordered_item(trimmed: &str) -> Option<(String, &str)> {
    let dot = trimmed.find(". ")?;
    let digits = &trimmed[..dot];
    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        Some((format!("{digits}."), trimmed[dot + 2..].trim()))
    } else {
        None
    }
}

/// Parses a subset of Markdown into [`MarkdownBlock`]s (headings, rules, blockquotes, lists,
/// fenced code blocks, and paragraphs).
pub fn parse_markdown_blocks(source: &str) -> Vec<MarkdownBlock> {
    let mut blocks = Vec::new();
    let mut lines = source.lines().peekable();

    while let Some(line) = lines.next() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }

        if let Some(rest) = trimmed.strip_prefix("```") {
            let lang = rest.trim();
            let lang = (!lang.is_empty()).then(|| lang.to_string());
            let mut code_lines = Vec::new();
            for code_line in lines.by_ref() {
                if code_line.trim().starts_with("```") {
                    break;
                }
                code_lines.push(code_line);
            }
            blocks.push(MarkdownBlock::CodeBlock {
                lang,
                code: code_lines.join("\n"),
            });
            continue;
        }

        if let Some((level, text)) = trimmed
            .strip_prefix("### ")
            .map(|t| (3, t))
            .or_else(|| trimmed.strip_prefix("## ").map(|t| (2, t)))
            .or_else(|| trimmed.strip_prefix("# ").map(|t| (1, t)))
        {
            blocks.push(MarkdownBlock::Heading {
                level,
                text: text.trim().into(),
            });
        } else if is_horizontal_rule(trimmed) {
            blocks.push(MarkdownBlock::HorizontalRule);
        } else if let Some(quote) = trimmed
            .strip_prefix("> ")
            .or_else(|| trimmed.strip_prefix('>'))
        {
            let mut parts = vec![quote.trim().to_string()];
            while let Some(&next) = lines.peek() {
                let nt = next.trim();
                if let Some(q) = nt.strip_prefix("> ").or_else(|| nt.strip_prefix('>')) {
                    parts.push(q.trim().to_string());
                    lines.next();
                } else {
                    break;
                }
            }
            blocks.push(MarkdownBlock::Blockquote(parts.join(" ")));
        } else if let Some(item) = trimmed
            .strip_prefix("- ")
            .or_else(|| trimmed.strip_prefix("* "))
            .or_else(|| trimmed.strip_prefix("+ "))
        {
            blocks.push(MarkdownBlock::ListItem {
                ordered: false,
                marker: "•".into(),
                text: item.trim().into(),
            });
        } else if let Some((marker, text)) = parse_ordered_item(trimmed) {
            blocks.push(MarkdownBlock::ListItem {
                ordered: true,
                marker,
                text: text.into(),
            });
        } else {
            let mut parts = vec![trimmed.to_string()];
            while let Some(&next) = lines.peek() {
                let nt = next.trim();
                let is_block = nt.is_empty()
                    || ["```", "# ", "## ", "### ", ">", "- ", "* ", "+ "]
                        .iter()
                        .any(|p| nt.starts_with(p))
                    || is_horizontal_rule(nt)
                    || parse_ordered_item(nt).is_some();
                if is_block {
                    break;
                }
                parts.push(nt.to_string());
                lines.next();
            }
            blocks.push(MarkdownBlock::Paragraph(parts.join(" ")));
        }
    }

    blocks
}

/// Pure-Rust Markdown subset viewer rendering headings, rules, quotes, lists, code blocks,
/// and inline formatting via `WidgetNode::rich_text` + [`ThemeTokens`].
pub struct MarkdownView {
    source: String,
    max_width: Option<f32>,
    semantic_key: Option<SemanticKey>,
}

impl MarkdownView {
    pub fn new(source: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            max_width: None,
            semantic_key: None,
        }
    }

    pub fn max_width(mut self, width: f32) -> Self {
        self.max_width = Some(width.max(80.0));
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }

    /// Shapes all textual Markdown blocks into immutable [`ShapedParagraph`]s using the active
    /// [`TextLayoutEngine`].
    pub fn shaped_paragraphs(&self) -> Vec<Arc<ShapedParagraph>> {
        let tokens = current_theme_tokens();
        parse_markdown_blocks(&self.source)
            .iter()
            .filter_map(|b| shape_markdown_block(b, self.max_width, tokens))
            .collect()
    }

    /// Shapes the parsed block at `block_index` (returns `None` for rules or out-of-range indices).
    pub fn shaped_block(&self, block_index: usize) -> Option<Arc<ShapedParagraph>> {
        let tokens = current_theme_tokens();
        let blocks = parse_markdown_blocks(&self.source);
        shape_markdown_block(blocks.get(block_index)?, self.max_width, tokens)
    }

    /// Hit-tests a block-local logical `(x, y)` coordinate against the block's [`ShapedParagraph`].
    pub fn hit_test_block(&self, block_index: usize, point: Point<f32>) -> Option<HitTestResult> {
        Some(self.shaped_block(block_index)?.hit_test_point(point))
    }

    /// Queries glyph-accurate visual selection rectangles within `block_index`.
    pub fn selection_rects_for_block(
        &self,
        block_index: usize,
        range: Range<usize>,
    ) -> Vec<SelectionRect> {
        self.shaped_block(block_index)
            .map_or_else(Vec::new, |p| p.selection_rects(range))
    }
}

fn heading_spans(level: u8, text: &str, tokens: ThemeTokens) -> (f32, Vec<TextSpan>) {
    let size = match level {
        1 => 22.0,
        2 => 18.0,
        _ => 15.0,
    };
    let spans = parse_inline_spans(text, tokens)
        .into_iter()
        .map(|s| s.bold().color(tokens.text_title).font_size(size))
        .collect();
    (size, spans)
}

fn shape_markdown_block(
    block: &MarkdownBlock,
    max_width: Option<f32>,
    tokens: ThemeTokens,
) -> Option<Arc<ShapedParagraph>> {
    let spec = match block {
        MarkdownBlock::Heading { level, text } => {
            let (size, spans) = heading_spans(*level, text, tokens);
            ParagraphSpec::from_rich_spans(&spans, size)
                .font_weight(FontWeight::Bold)
                .max_width(max_width)
        }
        MarkdownBlock::Blockquote(text) => {
            let spans: Vec<_> = parse_inline_spans(text, tokens)
                .into_iter()
                .map(|s| s.italic().color(tokens.text_muted))
                .collect();
            ParagraphSpec::from_rich_spans(&spans, 14.0)
                .italic(true)
                .max_width(max_width.map(|w| (w - 25.0).max(20.0)))
        }
        MarkdownBlock::ListItem { text, .. } => {
            ParagraphSpec::from_rich_spans(&parse_inline_spans(text, tokens), 14.0)
                .max_width(max_width.map(|w| (w - 24.0).max(20.0)))
        }
        MarkdownBlock::Paragraph(text) => {
            ParagraphSpec::from_rich_spans(&parse_inline_spans(text, tokens), 14.0)
                .max_width(max_width)
        }
        MarkdownBlock::CodeBlock { code, .. } => ParagraphSpec::plain(code.as_str(), 13.0)
            .font_family("monospace")
            .max_width(max_width),
        MarkdownBlock::HorizontalRule => return None,
    }
    .line_height_ratio(DEFAULT_LINE_HEIGHT_RATIO);
    Some(active_text_layout_engine().layout_paragraph(&spec))
}

fn attach_label_sem(
    node: WidgetNode,
    key: Option<SemanticKey>,
    role: SemanticRole,
    label: String,
) -> WidgetNode {
    match key {
        Some(k) => node.semantics(WidgetSemantics::new(k, role).with_label(label)),
        None => node,
    }
}

fn body_text_style(color: Color, max_width: Option<f32>) -> Style {
    Style {
        font_size: Some(14.0),
        line_height: Some(DEFAULT_LINE_HEIGHT_RATIO),
        color: Some(color),
        max_width,
        ..Style::empty()
    }
}

impl Component for MarkdownView {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let blocks = parse_markdown_blocks(&self.source);

        let mut children = Vec::with_capacity(blocks.len());
        for (idx, block) in blocks.into_iter().enumerate() {
            let sub_key = self
                .semantic_key
                .as_ref()
                .and_then(|k| SemanticKey::new(format!("{}/block-{idx}", k.as_str())).ok());

            let node = match block {
                MarkdownBlock::Heading { level, text } => {
                    let (size, spans) = heading_spans(level, &text, tokens);
                    let plain = rich_text_plain(&spans);
                    let mut n = WidgetNode::rich_text(spans).with_style(Style {
                        font_size: Some(size),
                        font_weight: Some(FontWeight::Bold),
                        line_height: Some(DEFAULT_LINE_HEIGHT_RATIO),
                        color: Some(tokens.text_title),
                        max_width: self.max_width,
                        ..Style::empty()
                    });
                    if let Some(k) = sub_key {
                        n = n.semantics(
                            WidgetSemantics::new(k, SemanticRole::Heading)
                                .with_label(plain)
                                .with_state(SemanticState {
                                    heading_level: Some(level),
                                    ..SemanticState::default()
                                }),
                        );
                    }
                    n
                }
                MarkdownBlock::HorizontalRule => {
                    let mut n = WidgetNode::container(Vec::new()).with_style(Style {
                        height: Some(1.0),
                        background_color: Some(tokens.border_normal),
                        ..Style::default()
                    });
                    if let Some(k) = sub_key {
                        n = n.semantics(WidgetSemantics::new(k, SemanticRole::Separator));
                    }
                    n
                }
                MarkdownBlock::Blockquote(text) => {
                    let spans: Vec<_> = parse_inline_spans(&text, tokens)
                        .into_iter()
                        .map(|s| s.italic().color(tokens.text_muted))
                        .collect();
                    let plain = rich_text_plain(&spans);
                    let n = WidgetNode::container(vec![WidgetNode::rich_text(spans)]).with_style(
                        Style {
                            padding: Some(Insets::new(6.0, 10.0, 6.0, 12.0)),
                            background_color: Some(tokens.surface_panel),
                            border_sides: Some(BorderSides {
                                left: Some(Border {
                                    width: 3.0,
                                    color: tokens.accent_primary,
                                    style: BorderStyle::Solid,
                                }),
                                ..BorderSides::default()
                            }),
                            corner_radius: Some(4.0),
                            ..Style::default()
                        },
                    );
                    attach_label_sem(n, sub_key, SemanticRole::Quote, plain)
                }
                MarkdownBlock::ListItem { marker, text, .. } => {
                    let spans = parse_inline_spans(&text, tokens);
                    let plain = rich_text_plain(&spans);
                    let n = WidgetNode::container(vec![
                        WidgetNode::text(marker).with_style(Style {
                            color: Some(tokens.accent_primary),
                            font_weight: Some(FontWeight::Bold),
                            ..Style::empty()
                        }),
                        WidgetNode::rich_text(spans)
                            .with_style(body_text_style(tokens.text_primary, None)),
                    ])
                    .with_style(Style {
                        layout: Some(LayoutMode::Flex(FlexLayout {
                            direction: FlexDirection::Row,
                            main_align: FlexAlign::Start,
                            cross_align: FlexAlign::Start,
                            gap: 8.0,
                        })),
                        padding: Some(Insets::new(0.0, 0.0, 0.0, 8.0)),
                        ..Style::default()
                    });
                    attach_label_sem(n, sub_key, SemanticRole::ListItem, plain)
                }
                MarkdownBlock::CodeBlock { lang, code } => {
                    let language = lang
                        .as_deref()
                        .map(CodeLanguage::from_fence)
                        .unwrap_or(CodeLanguage::Plain);
                    let mut view = CodeView::new(code)
                        .language(language)
                        .show_line_numbers(false);
                    if let Some(k) = sub_key {
                        view = view.semantic_key(k);
                    }
                    WidgetNode::component(view)
                }
                MarkdownBlock::Paragraph(text) => {
                    let spans = parse_inline_spans(&text, tokens);
                    let plain = rich_text_plain(&spans);
                    let n = WidgetNode::rich_text(spans)
                        .with_style(body_text_style(tokens.text_primary, self.max_width));
                    attach_label_sem(n, sub_key, SemanticRole::Paragraph, plain)
                }
            };
            children.push(node);
        }

        let mut root = WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 8.0,
            })),
            max_width: self.max_width,
            ..Style::default()
        });
        if let Some(key) = &self.semantic_key {
            root = root.semantics(WidgetSemantics::new(key.clone(), SemanticRole::Article));
        }
        root
    }
}
