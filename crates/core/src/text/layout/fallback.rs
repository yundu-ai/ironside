//! Pure-Rust deterministic fallback and fixed-cell [`TextLayoutEngine`] implementations.

use std::sync::Arc;

use super::super::bidi::{TextDirection, base_direction, is_strong_ltr, is_strong_rtl};
use super::super::boundaries::next_grapheme_boundary;
use super::line_builder::{
    ASCENT_RATIO, LogicalCluster, assemble_visual_line, split_hard_lines, wrap_clusters,
};
use super::{
    BaseDirection, DEFAULT_LAYOUT_FONT_SIZE, DEFAULT_LINE_HEIGHT_RATIO, ParagraphLayout,
    ParagraphSpec, RichSpanSpec, TextLayoutEngine, WrapMode, sanitize_positive, sanitize_ratio,
};

const FALLBACK_NARROW_UNIT_RATIO: f32 = 0.6;

/// Pure-Rust deterministic [`TextLayoutEngine`] used in headless environments when no platform
/// font or terminal engine is installed.
#[derive(Debug, Clone, Copy, Default)]
pub struct FallbackTextLayoutEngine;

impl FallbackTextLayoutEngine {
    pub const fn new() -> Self {
        Self
    }
}

impl TextLayoutEngine for FallbackTextLayoutEngine {
    fn metrics_fingerprint(&self) -> Option<u64> {
        Some(0x4641_4C4C_4241_434B)
    }

    fn layout_paragraph(&self, spec: &ParagraphSpec) -> Arc<ParagraphLayout> {
        layout_with_measure(spec, None, |grapheme, font_size| {
            let narrow = font_size * FALLBACK_NARROW_UNIT_RATIO;
            if is_wide_grapheme(grapheme) {
                narrow * 2.0
            } else {
                narrow
            }
        })
    }
}

/// Deterministic fixed-cell [`TextLayoutEngine`] where every narrow grapheme occupies `cell_width`
/// and wide CJK/Emoji graphemes occupy `2.0 * cell_width`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FixedCellTextLayoutEngine {
    cell_width: f32,
    line_height: Option<f32>,
}

impl FixedCellTextLayoutEngine {
    pub fn new(cell_width: f32, line_height: Option<f32>) -> Self {
        Self {
            cell_width: sanitize_positive(cell_width, 1.0),
            line_height: line_height.filter(|h| h.is_finite() && *h > 0.0),
        }
    }

    pub fn cell_width(&self) -> f32 {
        self.cell_width
    }
}

impl TextLayoutEngine for FixedCellTextLayoutEngine {
    fn metrics_fingerprint(&self) -> Option<u64> {
        let lo = u64::from(self.cell_width.to_bits());
        let hi = u64::from(self.line_height.unwrap_or(0.0).to_bits()) << 32;
        Some((hi | lo) ^ 0x4649_5845_4443_454C)
    }

    fn layout_paragraph(&self, spec: &ParagraphSpec) -> Arc<ParagraphLayout> {
        let cell_w = self.cell_width;
        let forced_lh = self.line_height;
        layout_with_measure(spec, forced_lh, move |grapheme, _font_size| {
            if is_wide_grapheme(grapheme) {
                cell_w * 2.0
            } else {
                cell_w
            }
        })
    }
}

fn layout_with_measure(
    spec: &ParagraphSpec,
    forced_line_height: Option<f32>,
    measure_cluster: impl Fn(&str, f32) -> f32,
) -> Arc<ParagraphLayout> {
    let full_text = spec.plain_text();
    let base_fs = sanitize_positive(spec.font_size, DEFAULT_LAYOUT_FONT_SIZE);
    let base_lh_ratio = sanitize_ratio(spec.line_height_ratio, DEFAULT_LINE_HEIGHT_RATIO);
    let default_lh = forced_line_height.unwrap_or_else(|| (base_fs * base_lh_ratio).ceil());
    let para_dir = match spec.base_direction {
        BaseDirection::Auto => base_direction(&full_text),
        BaseDirection::Ltr => TextDirection::Ltr,
        BaseDirection::Rtl => TextDirection::Rtl,
    };

    let span_ranges = compute_span_ranges(&spec.spans);
    let max_width = match spec.wrap {
        WrapMode::None => None,
        _ => spec.max_width.filter(|w| w.is_finite() && *w > 0.0),
    };

    let hard_lines = split_hard_lines(&full_text);
    let mut visual_lines = Vec::new();
    let mut y = 0.0_f32;

    for (hard_idx, (line_start, line_end, next_start, has_newline)) in
        hard_lines.into_iter().enumerate()
    {
        if hard_idx > 0 && spec.line_gap > 0.0 {
            y += spec.line_gap;
        }
        let line_slice = &full_text[line_start..line_end];
        let clusters = build_logical_clusters(
            line_slice,
            line_start,
            spec,
            &span_ranges,
            forced_line_height,
            &measure_cluster,
        );

        let wrapped = wrap_clusters(&clusters, max_width, spec.wrap);
        let wrapped_count = wrapped.len();
        for (wrap_idx, chunk) in wrapped.into_iter().enumerate() {
            if wrap_idx > 0 && spec.line_gap > 0.0 {
                y += spec.line_gap;
            }
            let is_last_of_hard = wrap_idx + 1 == wrapped_count;
            let (seg_start, seg_end) =
                if let (Some(first), Some(last)) = (chunk.first(), chunk.last()) {
                    (first.byte_start, last.byte_end)
                } else {
                    (line_start, line_end)
                };
            let next_byte = if is_last_of_hard { next_start } else { seg_end };
            let line_box = assemble_visual_line(
                visual_lines.len(),
                chunk,
                seg_start,
                seg_end,
                next_byte,
                is_last_of_hard && has_newline,
                y,
                default_lh,
                para_dir,
                spec.align,
                spec.max_width,
            );
            y = line_box.bottom;
            visual_lines.push(line_box);
        }
    }

    Arc::new(ParagraphLayout::from_lines(
        full_text,
        para_dir,
        default_lh,
        visual_lines,
    ))
}

fn compute_span_ranges(spans: &[RichSpanSpec]) -> Vec<(usize, usize, usize)> {
    let mut out = Vec::with_capacity(spans.len());
    let mut off = 0usize;
    for (idx, span) in spans.iter().enumerate() {
        let end = off + span.text.len();
        out.push((idx, off, end));
        off = end;
    }
    out
}

fn build_logical_clusters(
    line_slice: &str,
    line_byte_origin: usize,
    spec: &ParagraphSpec,
    span_ranges: &[(usize, usize, usize)],
    forced_line_height: Option<f32>,
    measure_cluster: &impl Fn(&str, f32) -> f32,
) -> Vec<LogicalCluster> {
    let mut clusters = Vec::new();
    let mut pos = 0usize;
    while pos < line_slice.len() {
        let next = next_grapheme_boundary(line_slice, pos);
        let grapheme = &line_slice[pos..next];
        let abs_start = line_byte_origin + pos;
        let abs_end = line_byte_origin + next;
        let span_index = span_ranges
            .iter()
            .find(|(_, s, e)| abs_start >= *s && abs_start < *e)
            .map_or(0, |(idx, _, _)| *idx);
        let span = spec.spans.get(span_index);
        let font_size = span.map_or_else(
            || sanitize_positive(spec.font_size, DEFAULT_LAYOUT_FONT_SIZE),
            |s| spec.effective_font_size(s),
        );
        let lh_ratio = span.map_or_else(
            || sanitize_ratio(spec.line_height_ratio, DEFAULT_LINE_HEIGHT_RATIO),
            |s| spec.effective_line_height_ratio(s),
        );
        let letter_spacing = span
            .and_then(|s| s.letter_spacing)
            .filter(|v| v.is_finite())
            .unwrap_or(spec.letter_spacing);
        let baseline_offset = span.map_or(0.0, |s| s.baseline_offset);
        let line_height = forced_line_height.unwrap_or_else(|| (font_size * lh_ratio).ceil());
        let ascent = font_size * ASCENT_RATIO;
        let descent = (font_size - ascent).max(0.0);
        let width = (measure_cluster(grapheme, font_size) + letter_spacing).max(0.0);
        let strong_dir = grapheme.chars().find_map(|c| {
            if is_strong_rtl(c) {
                Some(TextDirection::Rtl)
            } else if is_strong_ltr(c) || c.is_ascii_digit() {
                Some(TextDirection::Ltr)
            } else {
                None
            }
        });
        let is_whitespace = grapheme.chars().all(char::is_whitespace);
        clusters.push(LogicalCluster {
            span_index,
            byte_start: abs_start,
            byte_end: abs_end,
            width,
            font_size,
            line_height,
            ascent,
            descent,
            baseline_offset,
            strong_dir,
            is_whitespace,
        });
        pos = next;
    }
    clusters
}

pub(crate) fn is_wide_grapheme(grapheme: &str) -> bool {
    let mut chars = grapheme.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    let u = first as u32;
    if matches!(
        u,
        0x1100..=0x115F
            | 0x2E80..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE6F
            | 0xFF00..=0xFF60
            | 0x1F1E6..=0x1F1FF
            | 0x1F300..=0x1FAFF
            | 0x20000..=0x2FFFD
    ) {
        return true;
    }
    let mut has_vs16 = false;
    let mut has_zwj = false;
    for ch in chars {
        if ch == '\u{FE0F}' {
            has_vs16 = true;
        } else if ch == '\u{200D}' {
            has_zwj = true;
        }
    }
    has_vs16 || has_zwj
}
