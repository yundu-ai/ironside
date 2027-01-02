//! Visual line wrapping, UAX #9 BiDi run reordering, and shared baseline assembly helpers.

use super::super::bidi::TextDirection;
use super::{GlyphClusterBox, GlyphRunBox, LineBox, ParagraphAlign, WrapMode};

pub(super) const ASCENT_RATIO: f32 = 0.8;

#[derive(Debug, Clone)]
pub(super) struct LogicalCluster {
    pub(super) span_index: usize,
    pub(super) byte_start: usize,
    pub(super) byte_end: usize,
    pub(super) width: f32,
    pub(super) font_size: f32,
    pub(super) line_height: f32,
    pub(super) ascent: f32,
    pub(super) descent: f32,
    pub(super) baseline_offset: f32,
    pub(super) strong_dir: Option<TextDirection>,
    pub(super) is_whitespace: bool,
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

pub(super) fn wrap_clusters(
    clusters: &[LogicalCluster],
    max_width: Option<f32>,
    wrap: WrapMode,
) -> Vec<Vec<LogicalCluster>> {
    if clusters.is_empty() {
        return vec![Vec::new()];
    }
    let Some(limit) = max_width else {
        return vec![clusters.to_vec()];
    };
    let mut lines: Vec<Vec<LogicalCluster>> = Vec::new();
    let mut current: Vec<LogicalCluster> = Vec::new();
    let mut cur_w = 0.0_f32;
    let mut last_ws_break: Option<usize> = None;

    for cluster in clusters {
        if !current.is_empty() && cur_w + cluster.width > limit {
            if matches!(wrap, WrapMode::Word | WrapMode::WordOrGlyph)
                && let Some(break_idx) = last_ws_break
                && break_idx > 0
                && break_idx < current.len()
            {
                let tail = current.split_off(break_idx);
                lines.push(current);
                cur_w = tail.iter().map(|c| c.width).sum();
                current = tail;
                last_ws_break = None;
            } else {
                lines.push(std::mem::take(&mut current));
                cur_w = 0.0;
                last_ws_break = None;
            }
        }
        cur_w += cluster.width;
        current.push(cluster.clone());
        if cluster.is_whitespace {
            last_ws_break = Some(current.len());
        }
    }
    if !current.is_empty() || lines.is_empty() {
        lines.push(current);
    }
    lines
}

#[allow(clippy::too_many_arguments)]
pub(super) fn assemble_visual_line(
    line_index: usize,
    clusters: Vec<LogicalCluster>,
    byte_start: usize,
    byte_end: usize,
    next_line_byte_start: usize,
    is_hard_break: bool,
    top: f32,
    default_lh: f32,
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
            bottom: top + default_lh,
            baseline: top + default_lh * ASCENT_RATIO,
            x_start: 0.0,
            width: 0.0,
            direction: para_dir,
            is_hard_break,
            runs: Vec::new(),
        };
    }

    let line_height = clusters
        .iter()
        .map(|c| c.line_height)
        .fold(default_lh, f32::max);
    let max_ascent = clusters
        .iter()
        .map(|c| c.ascent + c.baseline_offset.max(0.0))
        .fold(0.0_f32, f32::max);
    let max_descent = clusters
        .iter()
        .map(|c| c.descent + (-c.baseline_offset).max(0.0))
        .fold(0.0_f32, f32::max);
    let leading = (line_height - (max_ascent + max_descent)).max(0.0) * 0.5;
    let baseline = top + leading + max_ascent;

    let mut dir_runs: Vec<(TextDirection, Vec<LogicalCluster>)> = Vec::new();
    let mut cur_dir = para_dir;
    for cluster in clusters {
        let dir = cluster.strong_dir.unwrap_or(cur_dir);
        cur_dir = dir;
        if let Some(last) = dir_runs.last_mut()
            && last.0 == dir
        {
            last.1.push(cluster);
        } else {
            dir_runs.push((dir, vec![cluster]));
        }
    }

    if para_dir == TextDirection::Rtl {
        dir_runs.reverse();
    }

    let total_width: f32 = dir_runs
        .iter()
        .flat_map(|(_, cs)| cs.iter())
        .map(|c| c.width)
        .sum();
    let x_offset = compute_align_offset(align, para_dir, total_width, box_width);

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
            let run_x_start = x;
            let mut glyph_boxes = Vec::new();
            let mut b_min = usize::MAX;
            let mut b_max = 0usize;
            let mut font_size = run_clusters[idx].font_size;
            let mut ascent = run_clusters[idx].ascent;
            let mut descent = run_clusters[idx].descent;
            let mut baseline_off = run_clusters[idx].baseline_offset;

            while idx < run_clusters.len() && run_clusters[idx].span_index == span_index {
                let c = &run_clusters[idx];
                let cx0 = x;
                let cx1 = x + c.width;
                x = cx1;
                b_min = b_min.min(c.byte_start);
                b_max = b_max.max(c.byte_end);
                font_size = c.font_size;
                ascent = ascent.max(c.ascent);
                descent = descent.max(c.descent);
                baseline_off = c.baseline_offset;
                glyph_boxes.push(GlyphClusterBox {
                    byte_start: c.byte_start,
                    byte_end: c.byte_end,
                    x_start: cx0,
                    x_end: cx1,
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
                x_start: run_x_start,
                x_end: x,
                baseline_y: baseline - baseline_off,
                font_size,
                ascent,
                descent,
                clusters: glyph_boxes,
            });
        }
    }

    LineBox {
        line_index,
        byte_start,
        byte_end,
        next_line_byte_start,
        top,
        bottom: top + line_height,
        baseline,
        x_start: x_offset,
        width: total_width,
        direction: para_dir,
        is_hard_break,
        runs,
    }
}

fn compute_align_offset(
    align: ParagraphAlign,
    para_dir: TextDirection,
    line_width: f32,
    box_width: Option<f32>,
) -> f32 {
    let Some(bw) = box_width.filter(|w| w.is_finite() && *w > line_width) else {
        return 0.0;
    };
    let slack = bw - line_width;
    match align {
        ParagraphAlign::Left | ParagraphAlign::Justify => 0.0,
        ParagraphAlign::Right => slack,
        ParagraphAlign::Center => slack * 0.5,
        ParagraphAlign::Start => match para_dir {
            TextDirection::Ltr => 0.0,
            TextDirection::Rtl => slack,
        },
        ParagraphAlign::End => match para_dir {
            TextDirection::Ltr => slack,
            TextDirection::Rtl => 0.0,
        },
    }
}
