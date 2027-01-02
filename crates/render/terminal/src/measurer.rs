//! Terminal [`TextMeasurer`] and deterministic [`TerminalTextLayoutEngine`] mapping 1.0 logical
//! unit to 1 terminal cell using unified Unicode extended grapheme cluster widths (WASM-safe,
//! zero font engine dependencies).

use std::sync::Arc;

use ironside_core::geometry::Size;
use ironside_core::style::Style;
use ironside_core::text::{
    BaseDirection, GlyphClusterBox, GlyphRunBox, LineBox, ParagraphAlign, ParagraphLayout,
    ParagraphSpec, TextDirection, TextLayoutEngine, WrapMode, base_direction, is_strong_ltr,
    is_strong_rtl,
};
use ironside_engine::layout::TextMeasurer;

use crate::cell::{display_width, graphemes};

pub(crate) const TERMINAL_FINGERPRINT: u64 = 0x5445_524D_494E_414C;

/// Cell-based [`TextMeasurer`] using `unicode-width` (1 column narrow, 2 columns wide, 1 unit per line).
///
/// Also implements [`TextLayoutEngine`] by delegating to [`TerminalTextLayoutEngine`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TerminalTextMeasurer;

/// Deterministic terminal cell [`TextLayoutEngine`] backed by the crate's extended grapheme
/// cluster width helpers with zero font-engine dependencies.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct TerminalTextLayoutEngine;

impl TerminalTextLayoutEngine {
    pub const fn new() -> Self {
        Self
    }
}

impl TextLayoutEngine for TerminalTextMeasurer {
    fn metrics_fingerprint(&self) -> Option<u64> {
        TerminalTextLayoutEngine.metrics_fingerprint()
    }

    fn layout_paragraph(&self, spec: &ParagraphSpec) -> Arc<ParagraphLayout> {
        TerminalTextLayoutEngine.layout_paragraph(spec)
    }
}

impl TextLayoutEngine for TerminalTextLayoutEngine {
    fn metrics_fingerprint(&self) -> Option<u64> {
        Some(TERMINAL_FINGERPRINT)
    }

    fn layout_paragraph(&self, spec: &ParagraphSpec) -> Arc<ParagraphLayout> {
        let full_text = spec.plain_text();
        let para_dir = match spec.base_direction {
            BaseDirection::Auto => base_direction(&full_text),
            BaseDirection::Ltr => TextDirection::Ltr,
            BaseDirection::Rtl => TextDirection::Rtl,
        };
        let max_cols = match spec.wrap {
            WrapMode::None => None,
            _ => spec.max_width.and_then(parse_max_cols),
        };
        let span_ranges = compute_span_ranges(&spec.spans);

        let mut visual_lines = Vec::new();
        let mut y = 0.0_f32;
        let hard_lines = split_hard_lines(&full_text);

        for (hard_idx, (line_start, line_end, next_start, has_nl)) in
            hard_lines.into_iter().enumerate()
        {
            if hard_idx > 0 && spec.line_gap > 0.0 {
                y += spec.line_gap;
            }
            let slice = &full_text[line_start..line_end];
            let clusters = collect_cell_clusters(slice, line_start, &span_ranges);
            let wrapped = wrap_cell_clusters(&clusters, max_cols, spec.wrap);
            let wrapped_len = wrapped.len();

            for (wrap_idx, chunk) in wrapped.into_iter().enumerate() {
                if wrap_idx > 0 && spec.line_gap > 0.0 {
                    y += spec.line_gap;
                }
                let is_last = wrap_idx + 1 == wrapped_len;
                let (seg_start, seg_end) = match (chunk.first(), chunk.last()) {
                    (Some(f), Some(l)) => (f.byte_start, l.byte_end),
                    _ => (line_start, line_end),
                };
                let next_byte = if is_last { next_start } else { seg_end };
                let line = build_terminal_line(
                    visual_lines.len(),
                    chunk,
                    seg_start,
                    seg_end,
                    next_byte,
                    is_last && has_nl,
                    y,
                    para_dir,
                    spec.align,
                    spec.max_width,
                );
                y = line.bottom;
                visual_lines.push(line);
            }
        }

        Arc::new(ParagraphLayout::from_lines(
            full_text,
            para_dir,
            1.0,
            visual_lines,
        ))
    }
}

impl TextMeasurer for TerminalTextMeasurer {
    fn metrics_fingerprint(&self) -> Option<u64> {
        Some(TERMINAL_FINGERPRINT)
    }

    fn measure(&self, text: &str, _style: Option<&Style>, max_width: Option<f32>) -> Size<f32> {
        if text.is_empty() {
            return Size::zero();
        }
        let max_cols = max_width.and_then(parse_max_cols);
        let mut total_lines: usize = 0;
        let mut max_used_cols: usize = 0;
        for raw_line in text.split('\n') {
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            let (lines, widest) = match max_cols {
                Some(limit) => wrap_line_by_width(line, limit),
                None => (1, display_width(line)),
            };
            total_lines += lines;
            max_used_cols = max_used_cols.max(widest);
        }
        Size::new(max_used_cols as f32, total_lines as f32)
    }
}

#[derive(Debug, Clone)]
struct CellCluster {
    span_index: usize,
    byte_start: usize,
    byte_end: usize,
    cols: usize,
    strong_dir: Option<TextDirection>,
    is_whitespace: bool,
}

fn parse_max_cols(w: f32) -> Option<usize> {
    if w.is_nan() || w == f32::INFINITY {
        None
    } else if w <= 0.0 {
        Some(0)
    } else {
        Some(w.floor() as usize)
    }
}

fn compute_span_ranges(spans: &[ironside_core::text::RichSpanSpec]) -> Vec<(usize, usize, usize)> {
    let mut out = Vec::with_capacity(spans.len());
    let mut off = 0usize;
    for (idx, s) in spans.iter().enumerate() {
        let end = off + s.text.len();
        out.push((idx, off, end));
        off = end;
    }
    out
}

fn split_hard_lines(text: &str) -> Vec<(usize, usize, usize, bool)> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut start = 0usize;
    for (i, &b) in bytes.iter().enumerate() {
        if b == b'\n' {
            let end = if i > start && bytes[i - 1] == b'\r' {
                i - 1
            } else {
                i
            };
            out.push((start, end, i + 1, true));
            start = i + 1;
        }
    }
    out.push((start, text.len(), text.len(), false));
    out
}

fn collect_cell_clusters(
    slice: &str,
    origin: usize,
    span_ranges: &[(usize, usize, usize)],
) -> Vec<CellCluster> {
    graphemes(slice)
        .filter(|g| g.width > 0)
        .map(|g| {
            let abs_start = origin + g.byte_start;
            let abs_end = abs_start + g.text.len();
            let span_index = span_ranges
                .iter()
                .find(|(_, s, e)| abs_start >= *s && abs_start < *e)
                .map_or(0, |(idx, _, _)| *idx);
            let strong_dir = g.text.chars().find_map(|c| {
                if is_strong_rtl(c) {
                    Some(TextDirection::Rtl)
                } else if is_strong_ltr(c) || c.is_ascii_digit() {
                    Some(TextDirection::Ltr)
                } else {
                    None
                }
            });
            CellCluster {
                span_index,
                byte_start: abs_start,
                byte_end: abs_end,
                cols: g.width,
                strong_dir,
                is_whitespace: g.text.chars().all(char::is_whitespace),
            }
        })
        .collect()
}

fn wrap_cell_clusters(
    clusters: &[CellCluster],
    max_cols: Option<usize>,
    wrap: WrapMode,
) -> Vec<Vec<CellCluster>> {
    if clusters.is_empty() {
        return vec![Vec::new()];
    }
    let Some(limit) = max_cols else {
        return vec![clusters.to_vec()];
    };
    let mut lines: Vec<Vec<CellCluster>> = Vec::new();
    let mut cur: Vec<CellCluster> = Vec::new();
    let mut cur_cols = 0usize;
    let mut last_ws: Option<usize> = None;

    for c in clusters {
        if !cur.is_empty() && cur_cols.saturating_add(c.cols) > limit {
            if matches!(wrap, WrapMode::Word | WrapMode::WordOrGlyph)
                && let Some(brk) = last_ws
                && brk > 0
                && brk < cur.len()
            {
                let tail = cur.split_off(brk);
                lines.push(cur);
                cur_cols = tail.iter().map(|x| x.cols).sum();
                cur = tail;
                last_ws = None;
            } else {
                lines.push(std::mem::take(&mut cur));
                cur_cols = 0;
                last_ws = None;
            }
        }
        cur_cols += c.cols;
        cur.push(c.clone());
        if c.is_whitespace {
            last_ws = Some(cur.len());
        }
    }
    if !cur.is_empty() || lines.is_empty() {
        lines.push(cur);
    }
    lines
}

#[allow(clippy::too_many_arguments)]
fn build_terminal_line(
    line_index: usize,
    clusters: Vec<CellCluster>,
    byte_start: usize,
    byte_end: usize,
    next_line_byte_start: usize,
    is_hard_break: bool,
    top: f32,
    para_dir: TextDirection,
    align: ParagraphAlign,
    box_width: Option<f32>,
) -> LineBox {
    if clusters.is_empty() {
        return LineBox {
            line_index,
            byte_start,
            byte_end,
            next_line_byte_start,
            top,
            bottom: top + 1.0,
            baseline: top + 1.0,
            x_start: 0.0,
            width: 0.0,
            direction: para_dir,
            is_hard_break,
            runs: Vec::new(),
        };
    }

    let mut dir_runs: Vec<(TextDirection, Vec<CellCluster>)> = Vec::new();
    let mut cur_dir = para_dir;
    for c in clusters {
        let dir = c.strong_dir.unwrap_or(cur_dir);
        cur_dir = dir;
        if let Some(last) = dir_runs.last_mut()
            && last.0 == dir
        {
            last.1.push(c);
        } else {
            dir_runs.push((dir, vec![c]));
        }
    }
    if para_dir == TextDirection::Rtl {
        dir_runs.reverse();
    }

    let total_cols: usize = dir_runs
        .iter()
        .flat_map(|(_, cs)| cs.iter())
        .map(|c| c.cols)
        .sum();
    let width = total_cols as f32;
    let x_offset = box_width
        .filter(|w| w.is_finite() && *w > width)
        .map_or(0.0, |bw| {
            let slack = (bw.floor() - width).max(0.0);
            match align {
                ParagraphAlign::Left | ParagraphAlign::Justify => 0.0,
                ParagraphAlign::Right => slack,
                ParagraphAlign::Center => (slack * 0.5).floor(),
                ParagraphAlign::Start => match para_dir {
                    TextDirection::Ltr => 0.0,
                    TextDirection::Rtl => slack,
                },
                ParagraphAlign::End => match para_dir {
                    TextDirection::Ltr => slack,
                    TextDirection::Rtl => 0.0,
                },
            }
        });

    let mut runs = Vec::new();
    let mut x = x_offset;
    for (dir, mut run_clusters) in dir_runs {
        if dir == TextDirection::Rtl {
            run_clusters.reverse();
        }
        let bidi_level = if dir == TextDirection::Rtl { 1 } else { 0 };
        let mut idx = 0usize;
        while idx < run_clusters.len() {
            let span_index = run_clusters[idx].span_index;
            let run_x0 = x;
            let mut boxes = Vec::new();
            let mut b_min = usize::MAX;
            let mut b_max = 0usize;
            while idx < run_clusters.len() && run_clusters[idx].span_index == span_index {
                let c = &run_clusters[idx];
                let x0 = x;
                let x1 = x + c.cols as f32;
                x = x1;
                b_min = b_min.min(c.byte_start);
                b_max = b_max.max(c.byte_end);
                boxes.push(GlyphClusterBox {
                    byte_start: c.byte_start,
                    byte_end: c.byte_end,
                    x_start: x0,
                    x_end: x1,
                    direction: dir,
                });
                idx += 1;
            }
            runs.push(GlyphRunBox {
                span_index,
                byte_start: b_min,
                byte_end: b_max,
                direction: dir,
                bidi_level,
                x_start: run_x0,
                x_end: x,
                baseline_y: top + 1.0,
                font_size: 1.0,
                ascent: 1.0,
                descent: 0.0,
                clusters: boxes,
            });
        }
    }

    LineBox {
        line_index,
        byte_start,
        byte_end,
        next_line_byte_start,
        top,
        bottom: top + 1.0,
        baseline: top + 1.0,
        x_start: x_offset,
        width,
        direction: para_dir,
        is_hard_break,
        runs,
    }
}

fn wrap_line_by_width(line: &str, max_cols: usize) -> (usize, usize) {
    let mut lines: usize = 0;
    let mut max_line_cols: usize = 0;
    let mut current_cols: usize = 0;
    let mut has_visible_cluster = false;

    for cluster in graphemes(line) {
        if cluster.width == 0 {
            continue;
        }
        has_visible_cluster = true;
        if current_cols == 0 {
            current_cols = cluster.width;
        } else if current_cols.saturating_add(cluster.width) <= max_cols {
            current_cols += cluster.width;
        } else {
            lines += 1;
            max_line_cols = max_line_cols.max(current_cols);
            current_cols = cluster.width;
        }
    }
    if !has_visible_cluster {
        return (1, 0);
    }
    if current_cols > 0 {
        lines += 1;
        max_line_cols = max_line_cols.max(current_cols);
    }
    (lines, max_line_cols)
}
