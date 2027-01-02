//! Exact geometric queries on [`ParagraphLayout`]: hit testing, visual caret rect,
//! multi-segment BiDi selection rects, and visual-X vertical line movement.

use std::ops::Range;

use crate::geometry::{Point, Rect};

use super::super::bidi::TextDirection;
use super::super::boundaries::{next_grapheme_boundary, prev_grapheme_boundary};
use super::{
    CaretRect, GlyphClusterBox, HitTestResult, LineBox, ParagraphLayout, SelectionRect,
    TextLayoutAffinity,
};

const DEFAULT_CARET_THICKNESS: f32 = 1.0;

impl ParagraphLayout {
    /// Maps a paragraph-local `(x, y)` point to the nearest grapheme-aligned logical UTF-8 byte
    /// offset with caret affinity and exact snapped visual X coordinate.
    pub fn hit_test_point(&self, point: Point<f32>) -> HitTestResult {
        let Some((line_idx, y_inside)) = self.line_index_for_y(point.y) else {
            return HitTestResult {
                byte_offset: 0,
                affinity: TextLayoutAffinity::Downstream,
                line_index: 0,
                inside: false,
                visual_x: 0.0,
            };
        };
        let line = &self.lines[line_idx];
        let x = if point.x.is_finite() { point.x } else { 0.0 };
        let x_inside = x >= line.x_start && x <= line.x_start + line.width;

        let clusters = collect_line_clusters(line);
        if clusters.is_empty() {
            return HitTestResult {
                byte_offset: self.clamp_boundary(line.byte_start),
                affinity: TextLayoutAffinity::Downstream,
                line_index: line.line_index,
                inside: y_inside && x_inside,
                visual_x: line.x_start,
            };
        }

        let first = clusters[0];
        if x <= first.x_start {
            let (byte_offset, affinity) = leading_edge_of_cluster(first);
            return HitTestResult {
                byte_offset: self.clamp_boundary(byte_offset),
                affinity,
                line_index: line.line_index,
                inside: y_inside && x_inside,
                visual_x: first.x_start,
            };
        }

        let last = *clusters.last().expect("non-empty clusters");
        if x >= last.x_end {
            let (byte_offset, affinity) = trailing_edge_of_cluster(last);
            return HitTestResult {
                byte_offset: self.clamp_boundary(byte_offset),
                affinity,
                line_index: line.line_index,
                inside: y_inside && x_inside,
                visual_x: last.x_end,
            };
        }

        // Find the cluster containing `x`, or the nearest boundary when `x` lies in a small gap.
        let mut chosen = first;
        let mut best_dist = f32::INFINITY;
        for &cluster in &clusters {
            if x >= cluster.x_start && x <= cluster.x_end {
                chosen = cluster;
                break;
            }
            let dist = if x < cluster.x_start {
                cluster.x_start - x
            } else {
                x - cluster.x_end
            };
            if dist < best_dist {
                best_dist = dist;
                chosen = cluster;
            }
        }

        let mid = 0.5 * (chosen.x_start + chosen.x_end);
        let (byte_offset, affinity, visual_x) = if x < mid {
            let (b, a) = leading_edge_of_cluster(chosen);
            (b, a, chosen.x_start)
        } else {
            let (b, a) = trailing_edge_of_cluster(chosen);
            (b, a, chosen.x_end)
        };

        HitTestResult {
            byte_offset: self.clamp_boundary(byte_offset),
            affinity,
            line_index: line.line_index,
            inside: y_inside && x_inside,
            visual_x,
        }
    }

    /// Computes the exact visual caret rectangle for `byte_offset` and `affinity`.
    pub fn caret_rect(&self, byte_offset: usize, affinity: TextLayoutAffinity) -> CaretRect {
        let clamped = self.clamp_boundary(byte_offset);
        let line_idx = self.line_index_for_byte(clamped, affinity);
        let line = &self.lines[line_idx];
        let height = line.height().max(self.default_line_height).max(1.0);

        let (x, direction) = caret_x_in_line(&self.text, line, clamped, affinity);
        CaretRect {
            rect: Rect::new(x, line.top, DEFAULT_CARET_THICKNESS, height),
            line_index: line.line_index,
            baseline: line.baseline,
            direction,
        }
    }

    /// Computes all visual highlight rectangles for logical byte selection `range`,
    /// splitting cleanly across multiple lines and UAX #9 BiDi visual runs.
    pub fn selection_rects(&self, range: Range<usize>) -> Vec<SelectionRect> {
        let start = self.clamp_boundary(range.start);
        let end = self.clamp_boundary(range.end);
        if start >= end {
            return Vec::new();
        }

        let mut out = Vec::new();
        for line in &self.lines {
            let line_h = line.height().max(self.default_line_height).max(1.0);
            if end < line.byte_start {
                break;
            }
            if start > line.byte_end && start >= line.next_line_byte_start {
                continue;
            }

            let clusters = collect_line_clusters(line);
            if clusters.is_empty() {
                // Empty hard-broken line fully inside a multi-line selection.
                if start <= line.byte_start
                    && end >= line.next_line_byte_start
                    && line.is_hard_break
                {
                    let indicator_w = (self.default_line_height * 0.25).max(3.0);
                    out.push(SelectionRect {
                        rect: Rect::new(line.x_start, line.top, indicator_w, line_h),
                        line_index: line.line_index,
                        direction: line.direction,
                    });
                }
                continue;
            }

            let mut line_segments: Vec<(f32, f32, TextDirection)> = Vec::new();
            for cluster in clusters {
                let s = start.max(cluster.byte_start);
                let e = end.min(cluster.byte_end);
                if s >= e {
                    continue;
                }
                let (x0, x1) = cluster_sub_span(&self.text, cluster, s, e);
                if x1 > x0 {
                    line_segments.push((x0, x1, cluster.direction));
                }
            }

            line_segments.sort_by(|a, b| a.0.total_cmp(&b.0));
            for (x0, x1, direction) in line_segments {
                if let Some(last) = out.last_mut()
                    && last.line_index == line.line_index
                    && last.direction == direction
                    && (x0 - (last.rect.x + last.rect.width)).abs() <= 0.75
                {
                    let right = (last.rect.x + last.rect.width).max(x1);
                    last.rect.width = right - last.rect.x;
                } else {
                    out.push(SelectionRect {
                        rect: Rect::new(x0, line.top, x1 - x0, line_h),
                        line_index: line.line_index,
                        direction,
                    });
                }
            }
        }
        out
    }

    /// Moves the caret vertically by `delta_lines` while preserving visual horizontal coordinate
    /// `preferred_x` (pass a negative or non-finite value to derive `preferred_x` from `byte_offset`).
    pub fn move_vertically(&self, byte_offset: usize, preferred_x: f32, delta_lines: i32) -> usize {
        let clamped = self.clamp_boundary(byte_offset);
        if self.lines.is_empty() || delta_lines == 0 {
            return clamped;
        }
        let current_caret = self.caret_rect(clamped, TextLayoutAffinity::Downstream);
        let cur_line = current_caret.line_index;

        if delta_lines < 0 && cur_line == 0 {
            return self.lines[0].byte_start;
        }
        if delta_lines > 0 && cur_line + 1 >= self.lines.len() {
            return self.text.len();
        }

        let target_x = if preferred_x.is_finite() && preferred_x >= 0.0 {
            preferred_x
        } else {
            current_caret.rect.x
        };
        let target_idx = (cur_line as isize + delta_lines as isize)
            .clamp(0, (self.lines.len() - 1) as isize) as usize;
        let target_line = &self.lines[target_idx];
        let mid_y = 0.5 * (target_line.top + target_line.bottom);
        self.hit_test_point(Point::new(target_x, mid_y)).byte_offset
    }

    /// Clamps `byte_offset` to a valid UTF-8 character boundary within `self.text`.
    pub fn clamp_boundary(&self, byte_offset: usize) -> usize {
        let mut pos = byte_offset.min(self.text.len());
        while pos > 0 && !self.text.is_char_boundary(pos) {
            pos -= 1;
        }
        pos
    }

    /// Snaps `byte_offset` to the nearest extended grapheme cluster boundary.
    pub fn snap_to_grapheme_boundary(&self, byte_offset: usize) -> usize {
        let clamped = self.clamp_boundary(byte_offset);
        if clamped == 0 || clamped == self.text.len() {
            return clamped;
        }
        let prev = prev_grapheme_boundary(&self.text, clamped);
        let next = next_grapheme_boundary(&self.text, prev);
        if next == clamped {
            clamped
        } else if clamped - prev <= next - clamped {
            prev
        } else {
            next
        }
    }

    fn line_index_for_y(&self, y: f32) -> Option<(usize, bool)> {
        if self.lines.is_empty() {
            return None;
        }
        let y = if y.is_finite() { y } else { 0.0 };
        if y < self.lines[0].top {
            return Some((0, false));
        }
        let last_idx = self.lines.len() - 1;
        if y >= self.lines[last_idx].bottom {
            return Some((last_idx, false));
        }
        for (idx, line) in self.lines.iter().enumerate() {
            if y >= line.top && y < line.bottom {
                return Some((idx, true));
            }
            if idx + 1 < self.lines.len() {
                let next = &self.lines[idx + 1];
                if y >= line.bottom && y < next.top {
                    let mid = 0.5 * (line.bottom + next.top);
                    return Some((if y < mid { idx } else { idx + 1 }, false));
                }
            }
        }
        Some((last_idx, false))
    }

    fn line_index_for_byte(&self, byte_offset: usize, affinity: TextLayoutAffinity) -> usize {
        if self.lines.len() <= 1 {
            return 0;
        }
        for (idx, line) in self.lines.iter().enumerate() {
            let is_last = idx + 1 == self.lines.len();
            if is_last {
                return idx;
            }
            let next = &self.lines[idx + 1];
            // Soft-wrap boundary: both lines share the exact byte offset.
            if !line.is_hard_break && byte_offset == line.byte_end && byte_offset == next.byte_start
            {
                return match affinity {
                    TextLayoutAffinity::Upstream => idx,
                    TextLayoutAffinity::Downstream => idx + 1,
                };
            }
            if byte_offset <= line.byte_end {
                return idx;
            }
            if byte_offset < next.byte_start {
                return idx;
            }
        }
        self.lines.len() - 1
    }
}

fn collect_line_clusters(line: &LineBox) -> Vec<GlyphClusterBox> {
    let mut clusters: Vec<GlyphClusterBox> = line
        .runs
        .iter()
        .flat_map(|r| r.clusters.iter().copied())
        .collect();
    clusters.sort_by(|a, b| a.x_start.total_cmp(&b.x_start));
    clusters
}

/// Logical byte offset and affinity corresponding to the visual LEFT edge of `cluster`.
fn leading_edge_of_cluster(cluster: GlyphClusterBox) -> (usize, TextLayoutAffinity) {
    match cluster.direction {
        TextDirection::Ltr => (cluster.byte_start, TextLayoutAffinity::Downstream),
        TextDirection::Rtl => (cluster.byte_end, TextLayoutAffinity::Upstream),
    }
}

/// Logical byte offset and affinity corresponding to the visual RIGHT edge of `cluster`.
fn trailing_edge_of_cluster(cluster: GlyphClusterBox) -> (usize, TextLayoutAffinity) {
    match cluster.direction {
        TextDirection::Ltr => (cluster.byte_end, TextLayoutAffinity::Upstream),
        TextDirection::Rtl => (cluster.byte_start, TextLayoutAffinity::Downstream),
    }
}

fn caret_x_in_line(
    full_text: &str,
    line: &LineBox,
    byte_offset: usize,
    affinity: TextLayoutAffinity,
) -> (f32, TextDirection) {
    let clusters = collect_line_clusters(line);
    if clusters.is_empty() {
        return (line.x_start, line.direction);
    }

    // Prefer exact boundary matches honoring affinity at BiDi run junctions.
    let mut upstream_match: Option<(f32, TextDirection)> = None;
    let mut downstream_match: Option<(f32, TextDirection)> = None;

    for cluster in &clusters {
        if byte_offset == cluster.byte_start {
            let x = match cluster.direction {
                TextDirection::Ltr => cluster.x_start,
                TextDirection::Rtl => cluster.x_end,
            };
            downstream_match.get_or_insert((x, cluster.direction));
        }
        if byte_offset == cluster.byte_end {
            let x = match cluster.direction {
                TextDirection::Ltr => cluster.x_end,
                TextDirection::Rtl => cluster.x_start,
            };
            upstream_match.get_or_insert((x, cluster.direction));
        }
        if byte_offset > cluster.byte_start && byte_offset < cluster.byte_end {
            let (x0, x1) = cluster_sub_span(full_text, *cluster, cluster.byte_start, byte_offset);
            let x = match cluster.direction {
                TextDirection::Ltr => x1,
                TextDirection::Rtl => x0,
            };
            return (x, cluster.direction);
        }
    }

    match affinity {
        TextLayoutAffinity::Upstream => {
            if let Some(hit) = upstream_match.or(downstream_match) {
                return hit;
            }
        }
        TextLayoutAffinity::Downstream => {
            if let Some(hit) = downstream_match.or(upstream_match) {
                return hit;
            }
        }
    }

    if byte_offset <= line.byte_start {
        let edge_x = match line.direction {
            TextDirection::Ltr => line.x_start,
            TextDirection::Rtl => line.x_start + line.width,
        };
        (edge_x, line.direction)
    } else {
        let edge_x = match line.direction {
            TextDirection::Ltr => line.x_start + line.width,
            TextDirection::Rtl => line.x_start,
        };
        (edge_x, line.direction)
    }
}

fn cluster_sub_span(
    full_text: &str,
    cluster: GlyphClusterBox,
    sel_start: usize,
    sel_end: usize,
) -> (f32, f32) {
    if sel_start <= cluster.byte_start && sel_end >= cluster.byte_end {
        return (cluster.x_start, cluster.x_end);
    }
    let slice = full_text
        .get(cluster.byte_start..cluster.byte_end)
        .unwrap_or("");
    let total_graphemes = count_graphemes(slice).max(1);
    let prefix_len = sel_start
        .saturating_sub(cluster.byte_start)
        .min(slice.len());
    let end_len = sel_end.saturating_sub(cluster.byte_start).min(slice.len());
    let g0 = count_graphemes(&slice[..prefix_len]) as f32 / total_graphemes as f32;
    let g1 = count_graphemes(&slice[..end_len]) as f32 / total_graphemes as f32;
    let w = cluster.width();
    match cluster.direction {
        TextDirection::Ltr => (cluster.x_start + w * g0, cluster.x_start + w * g1),
        TextDirection::Rtl => (cluster.x_end - w * g1, cluster.x_end - w * g0),
    }
}

fn count_graphemes(s: &str) -> usize {
    let mut count = 0usize;
    let mut pos = 0usize;
    while pos < s.len() {
        pos = next_grapheme_boundary(s, pos);
        count += 1;
    }
    count
}
