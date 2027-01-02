//! Multi-style [`ironside_core::scene::DrawCall::RichText`] rasterization onto [`CellBuffer`].

use ironside_core::geometry::Point;
use ironside_core::rich_text::TextSpan;
use ironside_core::style::{Color, TextModifiers};

use crate::cell::{CellBuffer, CellRect, graphemes};

use super::primitives::apply_opacity;

#[allow(clippy::too_many_arguments)]
pub(super) fn render_rich_text(
    buffer: &mut CellBuffer,
    position: Point<f32>,
    spans: &[TextSpan],
    default_color: Color,
    base_modifiers: TextModifiers,
    opacity: f32,
    box_width: Option<f32>,
    active_clip: CellRect,
) {
    if !position.x.is_finite() || !position.y.is_finite() || spans.is_empty() {
        return;
    }

    let start_col = position.x.floor() as i64;
    let clip_top = active_clip.y as i64;
    let clip_bottom = active_clip.bottom() as i64;
    let max_col = box_width
        .filter(|w| w.is_finite() && *w >= 1.0)
        .map(|w| start_col.saturating_add(w.floor() as i64));

    let mut cursor_col = start_col;
    let mut row_i = position.y.floor() as i64;

    for span in spans {
        if span.text.is_empty() {
            continue;
        }
        let fg_raw = span.style.color.unwrap_or(default_color);
        let fg = (fg_raw.a > 0).then(|| apply_opacity(fg_raw, opacity));
        let bg = span
            .style
            .background_color
            .filter(|c| c.a > 0)
            .map(|c| apply_opacity(c, opacity));
        let modifiers = base_modifiers.union(span.style.modifiers());

        for (seg_idx, raw_line) in span.text.split('\n').enumerate() {
            if seg_idx > 0 {
                cursor_col = start_col;
                row_i = row_i.saturating_add(1);
            }
            if row_i >= clip_bottom {
                return;
            }
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            for cluster in graphemes(line) {
                if cluster.text.chars().all(char::is_control) {
                    continue;
                }
                let w = cluster.width as i64;
                if w == 0 {
                    continue;
                }
                if let Some(limit) = max_col
                    && cursor_col > start_col
                    && cursor_col.saturating_add(w) > limit
                {
                    cursor_col = start_col;
                    row_i = row_i.saturating_add(1);
                    if row_i >= clip_bottom {
                        return;
                    }
                }
                if row_i >= clip_top && row_i < clip_bottom {
                    if cursor_col >= 0
                        && let (Ok(col), Ok(row)) =
                            (usize::try_from(cursor_col), usize::try_from(row_i))
                    {
                        buffer.write_str_styled(
                            col,
                            row,
                            cluster.text,
                            fg,
                            bg,
                            modifiers,
                            Some(active_clip),
                        );
                    } else if cursor_col < 0 && cursor_col.saturating_add(w) > 0 {
                        // Wide grapheme straddles column 0; emit blank cell to keep pairing intact.
                        if let Ok(row) = usize::try_from(row_i)
                            && active_clip.contains(0, row)
                        {
                            buffer.write_str(0, row, " ", None, bg, Some(active_clip));
                        }
                    }
                }
                cursor_col = cursor_col.saturating_add(w);
            }
        }
    }
}
