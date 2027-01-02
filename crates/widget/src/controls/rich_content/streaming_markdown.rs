//! AI-native incremental streaming Markdown parser and interactive view (`StreamingMarkdownState`,
//! `StreamingMarkdownView`, ADR-0039 §2).
//!
//! Appending streamed tokens reparses ONLY the active trailing block while keeping previously
//! settled blocks immutable (avoiding O(N²) full-document reparses), supports GFM tables, task
//! lists, nested bullet lists, copy-enabled code blocks, and inline interactive `Component` slots
//! (such as live `Approval` cards) embedded directly inside the document flow.

use std::rc::Rc;

use ironside_core::component::{BuildContext, Component, WidgetNode, WidgetSemantics};
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{Border, BorderStyle, Style};
use ironside_reactivity::Signal;

use super::inline::{rich_body, rich_heading, rich_quote, rich_table_header};
use crate::controls::rich_content::{CodeLanguage, highlight_code_line};
use crate::ergonomics::{Interactive, StyledNode, col, row, spacer, text};
use crate::theme::current_theme_tokens;

/// Single parsed block inside [`StreamingMarkdownState`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StreamingBlock {
    Heading {
        level: u8,
        text: String,
    },
    Paragraph(String),
    Quote(String),
    BulletList(Vec<(usize, String)>),
    TaskList(Vec<(bool, String)>),
    Table {
        headers: Vec<String>,
        rows: Vec<Vec<String>>,
    },
    CodeBlock {
        language: String,
        code: String,
    },
    /// Embedded custom interactive component slot triggered by `[[slot:<slot_id>]]`.
    InlineSlot {
        slot_id: String,
    },
}

/// Incremental streaming Markdown state that locks settled blocks and reparses only the active
/// trailing block when new chunks arrive.
#[derive(Debug, Default, Clone)]
pub struct StreamingMarkdownState {
    settled: Vec<StreamingBlock>,
    trailing_raw: String,
    active_trailing: Vec<StreamingBlock>,
    in_code_fence: bool,
    total_reparse_bytes: usize,
}

impl StreamingMarkdownState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Appends a streamed text chunk, sealing completed top-level blocks and reparsing only the
    /// trailing active buffer.
    pub fn push_chunk(&mut self, chunk: &str) {
        if chunk.is_empty() {
            return;
        }
        self.trailing_raw.push_str(chunk);

        // Scan line-by-line to seal completed blocks on blank-line boundaries outside code fences.
        let mut scan_pos = 0usize;
        let mut sealed_end = 0usize;
        let mut in_fence = false;

        let bytes = self.trailing_raw.as_bytes();
        while scan_pos < bytes.len() {
            let Some(rel_nl) = self.trailing_raw[scan_pos..].find('\n') else {
                break;
            };
            let line_end = scan_pos + rel_nl;
            let line = self.trailing_raw[scan_pos..line_end].trim_end_matches('\r');
            let trimmed = line.trim();

            if trimmed.starts_with("```") {
                in_fence = !in_fence;
                if !in_fence {
                    // Closing a fenced code block seals immediately.
                    sealed_end = line_end + 1;
                }
            } else if !in_fence
                && (trimmed.is_empty()
                    || (trimmed.starts_with("[[slot:") && trimmed.ends_with("]]")))
            {
                sealed_end = line_end + 1;
            }
            scan_pos = line_end + 1;
        }

        if sealed_end > 0 {
            let ready = self.trailing_raw[..sealed_end].to_string();
            self.total_reparse_bytes += ready.len();
            self.settled.extend(parse_blocks(&ready));
            self.trailing_raw.drain(..sealed_end);
        }

        self.in_code_fence = in_fence;
        self.total_reparse_bytes += self.trailing_raw.len();
        self.active_trailing = parse_blocks(&self.trailing_raw);
    }

    /// Finalizes any remaining active trailing block at end-of-stream.
    pub fn finish(&mut self) {
        if !self.trailing_raw.is_empty() {
            self.total_reparse_bytes += self.trailing_raw.len();
            self.settled.extend(parse_blocks(&self.trailing_raw));
            self.trailing_raw.clear();
            self.active_trailing.clear();
            self.in_code_fence = false;
        }
    }

    pub fn settled_len(&self) -> usize {
        self.settled.len()
    }

    pub fn total_reparse_bytes(&self) -> usize {
        self.total_reparse_bytes
    }

    /// Returns all currently visible blocks (settled + active trailing).
    pub fn blocks(&self) -> Vec<StreamingBlock> {
        let mut out = Vec::with_capacity(self.settled.len() + self.active_trailing.len());
        out.extend(self.settled.iter().cloned());
        out.extend(self.active_trailing.iter().cloned());
        out
    }
}

fn parse_blocks(src: &str) -> Vec<StreamingBlock> {
    let lines: Vec<&str> = src.lines().collect();
    let mut blocks = Vec::new();
    let mut i = 0usize;

    while i < lines.len() {
        let raw = lines[i];
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Inline interactive component slot: `[[slot:approval_42]]`
        if let Some(inner) = trimmed
            .strip_prefix("[[slot:")
            .and_then(|s| s.strip_suffix("]]"))
        {
            blocks.push(StreamingBlock::InlineSlot {
                slot_id: inner.trim().to_string(),
            });
            i += 1;
            continue;
        }

        // Fenced code block
        if let Some(lang) = trimmed.strip_prefix("```") {
            let language = lang.trim().to_string();
            i += 1;
            let mut code_lines = Vec::new();
            while i < lines.len() && !lines[i].trim().starts_with("```") {
                code_lines.push(lines[i]);
                i += 1;
            }
            if i < lines.len() {
                i += 1;
            }
            blocks.push(StreamingBlock::CodeBlock {
                language,
                code: code_lines.join("\n"),
            });
            continue;
        }

        // Heading
        if trimmed.starts_with('#') {
            let hashes = trimmed.bytes().take_while(|&b| b == b'#').count();
            if (1..=6).contains(&hashes) && trimmed.as_bytes().get(hashes).copied() == Some(b' ') {
                blocks.push(StreamingBlock::Heading {
                    level: hashes as u8,
                    text: trimmed[hashes + 1..].trim().to_string(),
                });
                i += 1;
                continue;
            }
        }

        // GFM Table: header row + separator `| --- |` + body rows
        if trimmed.contains('|')
            && i + 1 < lines.len()
            && is_gfm_table_separator(lines[i + 1].trim())
        {
            let headers = split_table_cells(trimmed);
            i += 2;
            let mut rows = Vec::new();
            while i < lines.len() && lines[i].trim().contains('|') {
                rows.push(split_table_cells(lines[i].trim()));
                i += 1;
            }
            blocks.push(StreamingBlock::Table { headers, rows });
            continue;
        }

        // GFM Task list (`- [x] ...` / `- [ ] ...`)
        if parse_task_line(trimmed).is_some() {
            let mut items = Vec::new();
            while i < lines.len()
                && let Some(item) = parse_task_line(lines[i].trim())
            {
                items.push(item);
                i += 1;
            }
            blocks.push(StreamingBlock::TaskList(items));
            continue;
        }

        // Nested bullet list (`- `, `* `, indented sub-items)
        if parse_bullet_line(raw).is_some() {
            let mut items = Vec::new();
            while i < lines.len()
                && let Some(item) = parse_bullet_line(lines[i])
            {
                items.push(item);
                i += 1;
            }
            blocks.push(StreamingBlock::BulletList(items));
            continue;
        }

        // Blockquote
        if let Some(q) = trimmed.strip_prefix("> ") {
            blocks.push(StreamingBlock::Quote(q.trim().to_string()));
            i += 1;
            continue;
        }

        // Paragraph
        let mut para = vec![trimmed];
        i += 1;
        while i < lines.len() {
            let next = lines[i].trim();
            if next.is_empty()
                || next.starts_with('#')
                || next.starts_with("```")
                || next.starts_with("> ")
                || next.starts_with("[[slot:")
                || parse_task_line(next).is_some()
                || parse_bullet_line(lines[i]).is_some()
            {
                break;
            }
            para.push(next);
            i += 1;
        }
        blocks.push(StreamingBlock::Paragraph(para.join(" ")));
    }
    blocks
}

fn is_gfm_table_separator(line: &str) -> bool {
    line.contains('|')
        && line.contains('-')
        && line
            .chars()
            .all(|c| matches!(c, '|' | '-' | ':' | ' ' | '\t'))
}

fn split_table_cells(line: &str) -> Vec<String> {
    let trimmed = line.trim().trim_matches('|');
    trimmed
        .split('|')
        .map(|cell| cell.trim().to_string())
        .collect()
}

fn parse_task_line(trimmed: &str) -> Option<(bool, String)> {
    if let Some(rest) = trimmed
        .strip_prefix("- [x] ")
        .or_else(|| trimmed.strip_prefix("- [X] "))
    {
        Some((true, rest.trim().to_string()))
    } else {
        trimmed
            .strip_prefix("- [ ] ")
            .map(|rest| (false, rest.trim().to_string()))
    }
}

fn parse_bullet_line(raw: &str) -> Option<(usize, String)> {
    let spaces = raw.bytes().take_while(|&b| b == b' ').count();
    let trimmed = &raw[spaces..];
    let rest = trimmed
        .strip_prefix("- ")
        .or_else(|| trimmed.strip_prefix("* "))?;
    if rest.starts_with("[ ] ") || rest.starts_with("[x] ") || rest.starts_with("[X] ") {
        return None;
    }
    Some((spaces / 2, rest.trim().to_string()))
}

type CopyCodeCallback = Rc<dyn Fn(&str)>;
type SlotRendererFn = Rc<dyn Fn(&str, &mut BuildContext) -> WidgetNode>;

/// Interactive AI-native streaming Markdown view supporting copyable code blocks and embedded
/// custom [`Component`] cards (e.g. inline `Approval` confirmation cards).
pub struct StreamingMarkdownView {
    state: Signal<StreamingMarkdownState>,
    on_copy_code: Option<CopyCodeCallback>,
    slot_renderer: Option<SlotRendererFn>,
}

impl StreamingMarkdownView {
    pub fn new(state: Signal<StreamingMarkdownState>) -> Self {
        Self {
            state,
            on_copy_code: None,
            slot_renderer: None,
        }
    }

    pub fn on_copy_code(mut self, f: impl Fn(&str) + 'static) -> Self {
        self.on_copy_code = Some(Rc::new(f));
        self
    }

    pub fn slot_renderer(
        mut self,
        f: impl Fn(&str, &mut BuildContext) -> WidgetNode + 'static,
    ) -> Self {
        self.slot_renderer = Some(Rc::new(f));
        self
    }
}

impl Component for StreamingMarkdownView {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let tokens = current_theme_tokens();
        let blocks = self.state.get().blocks();
        let mut nodes = Vec::with_capacity(blocks.len());

        for (idx, block) in blocks.into_iter().enumerate() {
            let node = match block {
                StreamingBlock::Heading { level, text: t } => rich_heading(level, &t, tokens),
                StreamingBlock::Paragraph(t) => rich_body(&t, tokens),
                StreamingBlock::Quote(t) => WidgetNode::container(vec![rich_quote(&t, tokens)])
                    .p_start(12.0)
                    .style_with(Style {
                        border_logical: Some(ironside_core::style::LogicalBorderSides {
                            start: Some(Border {
                                width: 3.0,
                                color: tokens.accent_primary,
                                style: BorderStyle::Solid,
                            }),
                            ..Default::default()
                        }),
                        ..Style::empty()
                    }),
                StreamingBlock::BulletList(items) => {
                    let rows: Vec<WidgetNode> = items
                        .into_iter()
                        .map(|(depth, item)| {
                            row([
                                text("•").text_color(tokens.accent_primary).bold(),
                                rich_body(&item, tokens),
                            ])
                            .gap(6.0)
                            .p_start((depth as f32) * 14.0)
                        })
                        .collect();
                    col(rows).gap(4.0)
                }
                StreamingBlock::TaskList(items) => {
                    let rows: Vec<WidgetNode> = items
                        .into_iter()
                        .map(|(done, label)| {
                            let mark = if done { "☑" } else { "☐" };
                            row([text(mark).body(), rich_body(&label, tokens)]).gap(6.0)
                        })
                        .collect();
                    col(rows).gap(4.0)
                }
                StreamingBlock::Table { headers, rows } => {
                    let mut table_rows = Vec::with_capacity(rows.len() + 1);
                    let hdr_cells: Vec<WidgetNode> = headers
                        .into_iter()
                        .map(|h| rich_table_header(&h, tokens))
                        .collect();
                    table_rows.push(row(hdr_cells).bg(tokens.surface_panel));
                    for r in rows {
                        let cells: Vec<WidgetNode> = r
                            .into_iter()
                            .map(|c| rich_body(&c, tokens).px(8.0).py(4.0))
                            .collect();
                        table_rows.push(row(cells));
                    }
                    col(table_rows)
                        .border(1.0, tokens.border_normal)
                        .rounded(6.0)
                }
                StreamingBlock::CodeBlock { language, code } => {
                    let lang_kind = CodeLanguage::from_fence(&language);
                    let copy_cb = self.on_copy_code.clone();
                    let code_copy = code.clone();
                    let copy_btn = Interactive::new(
                        text("Copy")
                            .font_size(12.0)
                            .text_color(tokens.text_on_accent)
                            .bg(tokens.accent_primary)
                            .px(8.0)
                            .py(4.0)
                            .rounded(4.0)
                            .semantics(
                                WidgetSemantics::new(
                                    SemanticKey::new(format!("markdown/code/{idx}/copy")).unwrap(),
                                    SemanticRole::Button,
                                )
                                .with_label("Copy Code"),
                            ),
                    )
                    .focusable(true)
                    .on_click(move || {
                        if let Some(cb) = &copy_cb {
                            cb(&code_copy);
                        }
                    })
                    .into_node();

                    let bar = row([
                        text(if language.is_empty() {
                            "code".to_string()
                        } else {
                            language
                        })
                        .muted(),
                        spacer(),
                        copy_btn,
                    ])
                    .items_center();

                    let code_lines: Vec<WidgetNode> = code
                        .lines()
                        .map(|line| {
                            WidgetNode::rich_text(highlight_code_line(line, lang_kind, tokens))
                        })
                        .collect();

                    col([bar, col(code_lines).gap(2.0)])
                        .panel()
                        .p(10.0)
                        .gap(6.0)
                }
                StreamingBlock::InlineSlot { slot_id } => match &self.slot_renderer {
                    Some(render_slot) => render_slot(&slot_id, ctx),
                    None => text(format!("[slot:{slot_id}]")).muted(),
                },
            };
            nodes.push(node);
        }

        col(nodes).gap(10.0)
    }
}
