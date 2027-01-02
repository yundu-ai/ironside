//! Extraction of `cosmic_text::LayoutRun` glyphs into grapheme-safe [`GlyphRunBox`] structures.

use cosmic_text::{Align, Attrs, Metrics, Style as FontStyle};
use ironside_core::style::TextModifiers;
use ironside_core::text::{
    DEFAULT_LAYOUT_FONT_SIZE, GlyphClusterBox, GlyphRunBox, ParagraphAlign, ParagraphSpec,
    RichSpanSpec, TextDirection, next_grapheme_boundary, prev_grapheme_boundary,
};

use super::super::shaping_cache::{resolve_cosmic_weight, resolve_font_family_chain};

pub(super) struct RawVisualRun {
    pub(super) line_i: usize,
    pub(super) byte_start: usize,
    pub(super) byte_end: usize,
    pub(super) line_top: f32,
    pub(super) line_height: f32,
    pub(super) line_y: f32,
    pub(super) x_start: f32,
    pub(super) width: f32,
    pub(super) direction: TextDirection,
    pub(super) runs: Vec<GlyphRunBox>,
}

pub(super) fn extract_raw_run(
    full_text: &str,
    hard_lines: &[(usize, usize, usize, bool)],
    spec: &ParagraphSpec,
    run: &cosmic_text::LayoutRun<'_>,
) -> RawVisualRun {
    let (hard_start, hard_end, _, _) = hard_lines.get(run.line_i).copied().unwrap_or((
        full_text.len(),
        full_text.len(),
        full_text.len(),
        false,
    ));
    let line_dir = if run.rtl {
        TextDirection::Rtl
    } else {
        TextDirection::Ltr
    };

    if run.glyphs.is_empty() {
        return RawVisualRun {
            line_i: run.line_i,
            byte_start: hard_start,
            byte_end: hard_end,
            line_top: run.line_top,
            line_height: run.line_height,
            line_y: run.line_y,
            x_start: 0.0,
            width: run.line_w.max(0.0),
            direction: line_dir,
            runs: Vec::new(),
        };
    }

    let mut glyph_runs: Vec<GlyphRunBox> = Vec::new();
    let mut line_byte_min = usize::MAX;
    let mut line_byte_max = 0usize;
    let mut min_x = f32::INFINITY;

    for glyph in run.glyphs {
        let span_index = glyph.metadata;
        let bidi_level = glyph.level.number();
        let direction = if glyph.level.is_rtl() {
            TextDirection::Rtl
        } else {
            TextDirection::Ltr
        };
        let raw_start = (hard_start + glyph.start).min(full_text.len());
        let raw_end = (hard_start + glyph.end).min(full_text.len()).max(raw_start);
        let (c_start, c_end) = expand_to_grapheme_bounds(full_text, raw_start, raw_end);
        let gx0 = glyph.x;
        let gx1 = glyph.x + glyph.w.max(0.0);

        line_byte_min = line_byte_min.min(c_start);
        line_byte_max = line_byte_max.max(c_end);
        min_x = min_x.min(gx0);

        let baseline_offset = spec
            .spans
            .get(span_index)
            .map_or(0.0, |s| s.baseline_offset);
        let font_size = if glyph.font_size.is_finite() && glyph.font_size > 0.0 {
            glyph.font_size
        } else {
            DEFAULT_LAYOUT_FONT_SIZE
        };
        let ascent = (run.line_y - run.line_top).max(font_size * 0.75);
        let descent = (run.line_height - ascent).max(font_size * 0.2);

        let can_append = glyph_runs
            .last()
            .is_some_and(|r| r.span_index == span_index && r.bidi_level == bidi_level);
        if !can_append {
            glyph_runs.push(GlyphRunBox {
                span_index,
                byte_start: c_start,
                byte_end: c_end,
                direction,
                bidi_level,
                x_start: gx0,
                x_end: gx1,
                baseline_y: run.line_y - baseline_offset,
                font_size,
                ascent,
                descent,
                clusters: vec![GlyphClusterBox {
                    byte_start: c_start,
                    byte_end: c_end,
                    x_start: gx0,
                    x_end: gx1,
                    direction,
                }],
            });
            continue;
        }

        let cur_run = glyph_runs.last_mut().expect("last run exists");
        cur_run.byte_start = cur_run.byte_start.min(c_start);
        cur_run.byte_end = cur_run.byte_end.max(c_end);
        cur_run.x_start = cur_run.x_start.min(gx0);
        cur_run.x_end = cur_run.x_end.max(gx1);
        if let Some(prev_cluster) = cur_run.clusters.last_mut()
            && prev_cluster.byte_start == c_start
            && prev_cluster.byte_end == c_end
        {
            prev_cluster.x_start = prev_cluster.x_start.min(gx0);
            prev_cluster.x_end = prev_cluster.x_end.max(gx1);
        } else {
            cur_run.clusters.push(GlyphClusterBox {
                byte_start: c_start,
                byte_end: c_end,
                x_start: gx0,
                x_end: gx1,
                direction,
            });
        }
    }

    if line_byte_min == usize::MAX {
        line_byte_min = hard_start;
        line_byte_max = hard_end;
    }
    let x_start = if min_x.is_finite() { min_x } else { 0.0 };

    RawVisualRun {
        line_i: run.line_i,
        byte_start: line_byte_min,
        byte_end: line_byte_max,
        line_top: run.line_top,
        line_height: run.line_height,
        line_y: run.line_y,
        x_start,
        width: run.line_w.max(0.0),
        direction: line_dir,
        runs: glyph_runs,
    }
}

fn expand_to_grapheme_bounds(text: &str, mut start: usize, mut end: usize) -> (usize, usize) {
    start = start.min(text.len());
    end = end.min(text.len()).max(start);
    while start > 0 && !text.is_char_boundary(start) {
        start -= 1;
    }
    while end < text.len() && !text.is_char_boundary(end) {
        end += 1;
    }
    if start >= text.len() {
        return (text.len(), text.len());
    }
    let g_start = if start == 0 {
        0
    } else {
        let p = prev_grapheme_boundary(text, start);
        let n = next_grapheme_boundary(text, p);
        if n == start { start } else { p }
    };
    let mut g_end = next_grapheme_boundary(text, g_start);
    while g_end < end && g_end < text.len() {
        g_end = next_grapheme_boundary(text, g_end);
    }
    (g_start, g_end)
}

pub(super) fn build_span_attrs<'a>(
    db: &cosmic_text::fontdb::Database,
    spec: &'a ParagraphSpec,
    span: &'a RichSpanSpec,
    span_index: usize,
    base_fs: f32,
    default_lh: f32,
) -> Attrs<'a> {
    let family_str = span.font_family.as_deref().or(spec.font_family.as_deref());
    let family = resolve_font_family_chain(db, family_str);
    let weight = resolve_cosmic_weight(
        span.font_weight.or(Some(spec.font_weight)),
        TextModifiers::NONE,
    );
    let style = if span.italic || spec.italic {
        FontStyle::Italic
    } else {
        FontStyle::Normal
    };
    let span_fs = spec.effective_font_size(span);
    let span_lh_ratio = spec.effective_line_height_ratio(span);
    let span_lh = (span_fs * span_lh_ratio).ceil();

    let mut attrs = Attrs::new()
        .family(family)
        .weight(weight)
        .style(style)
        .metadata(span_index);
    if (span_fs - base_fs).abs() > 1e-3 || (span_lh - default_lh).abs() > 1e-3 {
        attrs = attrs.metrics(Metrics::new(span_fs, span_lh));
    }
    let spacing = span
        .letter_spacing
        .filter(|v| v.is_finite())
        .unwrap_or(spec.letter_spacing);
    if spacing != 0.0 {
        attrs = attrs.letter_spacing(spacing / span_fs.max(1.0));
    }
    attrs
}

pub(super) fn map_align(align: ParagraphAlign, para_dir: TextDirection) -> Option<Align> {
    match align {
        ParagraphAlign::Left => Some(Align::Left),
        ParagraphAlign::Right => Some(Align::Right),
        ParagraphAlign::Center => Some(Align::Center),
        ParagraphAlign::Justify => Some(Align::Justified),
        ParagraphAlign::Start => match para_dir {
            TextDirection::Ltr => Some(Align::Left),
            TextDirection::Rtl => Some(Align::Right),
        },
        ParagraphAlign::End => match para_dir {
            TextDirection::Ltr => Some(Align::Right),
            TextDirection::Rtl => Some(Align::Left),
        },
    }
}

pub(super) fn split_hard_lines(text: &str) -> Vec<(usize, usize, usize, bool)> {
    let mut lines = Vec::new();
    let bytes = text.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\n' {
            let line_end = if i > start && bytes[i - 1] == b'\r' {
                i - 1
            } else {
                i
            };
            lines.push((start, line_end, i + 1, true));
            start = i + 1;
        }
        i += 1;
    }
    lines.push((start, text.len(), text.len(), false));
    lines
}
