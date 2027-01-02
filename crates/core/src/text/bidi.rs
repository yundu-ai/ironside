//! Unicode UAX #9 BiDi resolution (via `unicode-bidi`) and logical <-> visual coordinate mapping.

use unicode_bidi::{BidiClass, BidiInfo, Level, bidi_class};

use super::boundaries::{next_grapheme_boundary, prev_grapheme_boundary};

/// Text directionality for a paragraph or visual run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TextDirection {
    Ltr,
    Rtl,
}

/// A single contiguous visual run within a line after BiDi reordering.
#[derive(Debug, Clone, PartialEq)]
pub struct VisualRun {
    pub byte_start: usize,
    pub byte_end: usize,
    pub direction: TextDirection,
    pub visual_x_start: f32,
    pub visual_x_end: f32,
}

/// Resolved UAX #9 paragraph metadata: base direction, per-character embedding levels, and
/// visual-order character indices for the single-line paragraph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BidiParagraphResolution {
    pub paragraph_direction: TextDirection,
    pub char_levels: Vec<u8>,
    pub visual_char_order: Vec<usize>,
}

/// Returns `true` when `c` has a strong right-to-left UAX #9 class (`R` or `AL`).
pub fn is_strong_rtl(c: char) -> bool {
    matches!(bidi_class(c), BidiClass::R | BidiClass::AL)
}

/// Returns `true` when `c` has strong left-to-right UAX #9 class (`L`).
pub fn is_strong_ltr(c: char) -> bool {
    matches!(bidi_class(c), BidiClass::L)
}

/// Resolves the base paragraph direction following UAX #9 rules P2/P3 (defaulting to LTR).
pub fn base_direction(text: &str) -> TextDirection {
    if text.is_empty() {
        return TextDirection::Ltr;
    }
    let info = BidiInfo::new(text, None);
    match info.paragraphs.first() {
        Some(para) if para.level.is_rtl() => TextDirection::Rtl,
        _ => TextDirection::Ltr,
    }
}

/// Resolves full UAX #9 paragraph direction, per-character embedding levels, and visual order.
pub fn resolve_bidi_paragraph(
    text: &str,
    explicit_direction: Option<TextDirection>,
) -> BidiParagraphResolution {
    let default_level = explicit_direction.map(|d| match d {
        TextDirection::Ltr => Level::ltr(),
        TextDirection::Rtl => Level::rtl(),
    });
    if text.is_empty() {
        return BidiParagraphResolution {
            paragraph_direction: explicit_direction.unwrap_or(TextDirection::Ltr),
            char_levels: Vec::new(),
            visual_char_order: Vec::new(),
        };
    }
    let info = BidiInfo::new(text, default_level);
    let para = &info.paragraphs[0];
    let paragraph_direction = if para.level.is_rtl() {
        TextDirection::Rtl
    } else {
        TextDirection::Ltr
    };
    let (levels, visual_runs) = info.visual_runs(para, para.range.clone());

    let mut byte_to_char_idx = vec![0usize; text.len()];
    let mut char_levels = Vec::new();
    for (ci, (byte_idx, ch)) in text.char_indices().enumerate() {
        for slot in &mut byte_to_char_idx[byte_idx..byte_idx + ch.len_utf8()] {
            *slot = ci;
        }
        char_levels.push(levels[byte_idx].number());
    }

    let mut visual_char_order = Vec::with_capacity(char_levels.len());
    for run in visual_runs {
        if run.is_empty() {
            continue;
        }
        let is_rtl = levels[run.start].is_rtl();
        let mut indices: Vec<usize> = text[run.clone()]
            .char_indices()
            .map(|(rel, _)| byte_to_char_idx[run.start + rel])
            .collect();
        if is_rtl {
            indices.reverse();
        }
        visual_char_order.extend(indices);
    }

    BidiParagraphResolution {
        paragraph_direction,
        char_levels,
        visual_char_order,
    }
}

fn grapheme_width(grapheme: &str, base_advance: f32) -> f32 {
    let first = grapheme.chars().next().unwrap_or(' ');
    let u = first as u32;
    let is_wide = matches!(
        u,
        0x1100..=0x115F
            | 0x2E80..=0xA4CF
            | 0xAC00..=0xD7A3
            | 0xF900..=0xFAFF
            | 0xFE10..=0xFE6F
            | 0xFF00..=0xFF60
            | 0x1F300..=0x1FAFF
            | 0x20000..=0x2FFFD
    );
    if is_wide {
        base_advance * 1.8
    } else {
        base_advance
    }
}

/// Segments a single line into BiDi visual runs using UAX #9 auto paragraph direction.
pub fn layout_bidi_line(line: &str, base_advance: f32) -> Vec<VisualRun> {
    layout_bidi_line_with_direction(line, base_advance, None)
}

/// Segments a single line into BiDi visual runs with optional explicit paragraph direction override.
pub fn layout_bidi_line_with_direction(
    line: &str,
    base_advance: f32,
    explicit_direction: Option<TextDirection>,
) -> Vec<VisualRun> {
    if line.is_empty() {
        return Vec::new();
    }
    let default_level = explicit_direction.map(|d| match d {
        TextDirection::Ltr => Level::ltr(),
        TextDirection::Rtl => Level::rtl(),
    });
    let info = BidiInfo::new(line, default_level);
    let mut x = 0.0_f32;
    let mut out = Vec::new();
    for para in &info.paragraphs {
        let (levels, visual_runs) = info.visual_runs(para, para.range.clone());
        for run in visual_runs {
            if run.is_empty() {
                continue;
            }
            let direction = if levels[run.start].is_rtl() {
                TextDirection::Rtl
            } else {
                TextDirection::Ltr
            };
            let width = measure_slice_width(&line[run.clone()], base_advance);
            out.push(VisualRun {
                byte_start: run.start,
                byte_end: run.end,
                direction,
                visual_x_start: x,
                visual_x_end: x + width,
            });
            x += width;
        }
    }
    out
}

/// Maps a logical UTF-8 byte offset within `line` to its visual X coordinate.
pub fn logical_to_visual_x(line: &str, byte_offset: usize, base_advance: f32) -> f32 {
    let clamped = byte_offset.min(line.len());
    let runs = layout_bidi_line(line, base_advance);
    if runs.is_empty() {
        return 0.0;
    }
    for run in &runs {
        if clamped >= run.byte_start && clamped <= run.byte_end {
            let prefix_w = measure_slice_width(&line[run.byte_start..clamped], base_advance);
            return match run.direction {
                TextDirection::Ltr => run.visual_x_start + prefix_w,
                TextDirection::Rtl => (run.visual_x_end - prefix_w).max(run.visual_x_start),
            };
        }
    }
    runs.last().map_or(0.0, |r| r.visual_x_end)
}

/// Maps a visual X coordinate within `line` to the nearest grapheme-aligned logical byte offset.
pub fn visual_x_to_logical(line: &str, visual_x: f32, base_advance: f32) -> usize {
    let runs = layout_bidi_line(line, base_advance);
    if runs.is_empty() || visual_x <= 0.0 {
        return 0;
    }
    let target_run = runs
        .iter()
        .find(|r| visual_x >= r.visual_x_start && visual_x <= r.visual_x_end)
        .or_else(|| runs.last());
    let Some(run) = target_run else {
        return 0;
    };
    let local_offset = match run.direction {
        TextDirection::Ltr => (visual_x - run.visual_x_start).max(0.0),
        TextDirection::Rtl => (run.visual_x_end - visual_x).max(0.0),
    };
    let mut acc = 0.0_f32;
    let mut pos = run.byte_start;
    while pos < run.byte_end {
        let next = next_grapheme_boundary(line, pos).min(run.byte_end);
        let w = grapheme_width(&line[pos..next], base_advance);
        if local_offset < acc + w * 0.5 {
            return pos;
        }
        acc += w;
        pos = next;
    }
    prev_grapheme_boundary(line, run.byte_end).max(run.byte_end)
}

/// Computes visual `(x_start, x_end)` highlight spans for logical byte selection `(sel_start, sel_end)`.
pub fn selection_visual_spans(
    line: &str,
    sel_start: usize,
    sel_end: usize,
    base_advance: f32,
) -> Vec<(f32, f32)> {
    let (start, end) = if sel_start <= sel_end {
        (sel_start.min(line.len()), sel_end.min(line.len()))
    } else {
        (sel_end.min(line.len()), sel_start.min(line.len()))
    };
    if start == end {
        return Vec::new();
    }
    let runs = layout_bidi_line(line, base_advance);
    let mut spans = Vec::new();
    for run in &runs {
        let s = start.max(run.byte_start);
        let e = end.min(run.byte_end);
        if s >= e {
            continue;
        }
        let pre = measure_slice_width(&line[run.byte_start..s], base_advance);
        let seg = measure_slice_width(&line[s..e], base_advance);
        let (x0, x1) = match run.direction {
            TextDirection::Ltr => (run.visual_x_start + pre, run.visual_x_start + pre + seg),
            TextDirection::Rtl => (
                (run.visual_x_end - pre - seg).max(run.visual_x_start),
                (run.visual_x_end - pre).max(run.visual_x_start),
            ),
        };
        if x1 > x0 {
            spans.push((x0, x1));
        }
    }
    spans
}

fn measure_slice_width(slice: &str, base_advance: f32) -> f32 {
    let mut total = 0.0_f32;
    let mut pos = 0usize;
    while pos < slice.len() {
        let next = next_grapheme_boundary(slice, pos);
        total += grapheme_width(&slice[pos..next], base_advance);
        pos = next;
    }
    total
}
