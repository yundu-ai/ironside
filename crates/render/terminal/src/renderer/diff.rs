//! Double-buffered minimal ANSI diff encoder with DEC Mode 2026 synchronized output framing
//! and DECSCUSR hardware cursor synchronization.

use std::fmt::Write as _;

use ironside_core::style::{CaretShape, Color, TextModifiers};

use crate::cell::CellBuffer;
use crate::color::{
    ANSI_BSU, ANSI_ESU, ANSI_RESET, TerminalColorMode, encode_cursor_shape, write_sgr_transition,
};

const ANSI_CURSOR_HIDE: &str = "\x1b[?25l";
const ANSI_CURSOR_SHOW: &str = "\x1b[?25h";

/// Hardware terminal cursor position and shape resolved for the current frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TerminalCursor {
    pub col: u16,
    pub row: u16,
    pub shape: CaretShape,
}

/// Encoded frame diff payload together with whether any cell content changed.
pub(super) struct DiffFrame {
    pub(super) output: String,
    pub(super) cells_changed: bool,
}

/// Encodes either a full frame (when `previous` is absent or resized) or a minimal ANSI diff
/// against `previous`, optionally anchored at `origin_row` (for inline viewports) and wrapped in
/// DEC Mode 2026 synchronized output markers (`BSU`/`ESU`).
///
/// Allocates zero heap memory when no cells and no cursor state changed, and writes `BSU`/`ESU`
/// directly into a single pre-sized buffer without double-`String` copying.
#[allow(clippy::too_many_arguments)]
pub(super) fn encode_diff_frame(
    current: &CellBuffer,
    previous: Option<&CellBuffer>,
    cursor: Option<TerminalCursor>,
    prev_cursor: Option<TerminalCursor>,
    mode: TerminalColorMode,
    origin_row: u16,
    synchronized: bool,
) -> DiffFrame {
    let full_redraw = previous
        .is_none_or(|prev| prev.width() != current.width() || prev.height() != current.height());
    let cells_changed = full_redraw || previous.is_some_and(|prev| current != prev);
    let cursor_changed =
        full_redraw || cursor != prev_cursor || (cells_changed && cursor.is_some());

    if !cells_changed && !cursor_changed {
        return DiffFrame {
            output: String::new(),
            cells_changed: false,
        };
    }

    let sync_overhead = if synchronized {
        ANSI_BSU.len() + ANSI_ESU.len()
    } else {
        0
    };
    let estimated_body = if full_redraw {
        current
            .width()
            .saturating_mul(current.height())
            .saturating_mul(2)
            .saturating_add(current.height().saturating_mul(12))
            .saturating_add(48)
    } else if cells_changed {
        96
    } else {
        32
    };
    let mut out = String::with_capacity(sync_overhead.saturating_add(estimated_body));

    if synchronized {
        out.push_str(ANSI_BSU);
    }

    if full_redraw {
        out.push_str(ANSI_CURSOR_HIDE);
        encode_full_rows(&mut out, current, mode, origin_row);
    } else if cells_changed && let Some(prev) = previous {
        // Hide cursor during multi-cell writes when it was visible to avoid cursor flicker.
        if prev_cursor.is_some() {
            out.push_str(ANSI_CURSOR_HIDE);
        }
        encode_diff_cells(&mut out, current, prev, mode, origin_row);
    }

    if cursor_changed {
        match cursor {
            Some(c) => {
                let target_row = origin_row.saturating_add(c.row).saturating_add(1);
                let target_col = c.col.saturating_add(1);
                out.push_str(encode_cursor_shape(c.shape));
                let _ = write!(out, "\x1b[{target_row};{target_col}H");
                out.push_str(ANSI_CURSOR_SHOW);
            }
            None => {
                if !full_redraw {
                    out.push_str(ANSI_CURSOR_HIDE);
                }
            }
        }
    }

    if synchronized {
        out.push_str(ANSI_ESU);
    }

    DiffFrame {
        output: out,
        cells_changed,
    }
}

fn encode_full_rows(
    out: &mut String,
    buffer: &CellBuffer,
    mode: TerminalColorMode,
    origin_row: u16,
) {
    let width = buffer.width();
    let height = buffer.height();
    let mut active_fg: Option<Color> = None;
    let mut active_bg: Option<Color> = None;
    let mut active_mods = TextModifiers::NONE;

    for row in 0..height {
        let term_row = usize::from(origin_row) + row + 1;
        let _ = write!(out, "\x1b[{term_row};1H");
        for col in 0..width {
            let Some(cell) = buffer.get(col, row) else {
                continue;
            };
            if cell.continuation {
                continue;
            }
            write_sgr_transition(
                out,
                &mut active_fg,
                &mut active_bg,
                &mut active_mods,
                cell.fg,
                cell.bg,
                cell.modifiers,
                mode,
            );
            cell.write_grapheme(out);
        }
    }

    if active_fg.is_some() || active_bg.is_some() || !active_mods.is_empty() {
        out.push_str(ANSI_RESET);
    }
}

fn encode_diff_cells(
    out: &mut String,
    current: &CellBuffer,
    previous: &CellBuffer,
    mode: TerminalColorMode,
    origin_row: u16,
) {
    let mut active_fg: Option<Color> = None;
    let mut active_bg: Option<Color> = None;
    let mut active_mods = TextModifiers::NONE;
    let mut cursor_pos: Option<(usize, usize)> = None;

    current.for_each_diff(previous, |patch| {
        let need_move = cursor_pos != Some((patch.col, patch.row));
        if need_move {
            let term_row = usize::from(origin_row) + patch.row + 1;
            let term_col = patch.col + 1;
            let _ = write!(out, "\x1b[{term_row};{term_col}H");
        }

        write_sgr_transition(
            out,
            &mut active_fg,
            &mut active_bg,
            &mut active_mods,
            patch.cell.fg,
            patch.cell.bg,
            patch.cell.modifiers,
            mode,
        );
        patch.cell.write_grapheme(out);

        let advance = patch.cell.display_width().max(1);
        cursor_pos = Some((patch.col + advance, patch.row));
    });

    if active_fg.is_some() || active_bg.is_some() || !active_mods.is_empty() {
        out.push_str(ANSI_RESET);
    }
}

/// Exports the full cell grid with ANSI SGR color and modifier escapes separated by `'\n'`.
pub(super) fn encode_ansi_string(buffer: &CellBuffer, mode: TerminalColorMode) -> String {
    let width = buffer.width();
    let height = buffer.height();
    let mut out = String::with_capacity(width.saturating_mul(height) + height);

    for row in 0..height {
        if row > 0 {
            out.push('\n');
        }
        let mut active_fg: Option<Color> = None;
        let mut active_bg: Option<Color> = None;
        let mut active_mods = TextModifiers::NONE;

        for col in 0..width {
            let Some(cell) = buffer.get(col, row) else {
                continue;
            };
            if cell.continuation {
                continue;
            }
            write_sgr_transition(
                &mut out,
                &mut active_fg,
                &mut active_bg,
                &mut active_mods,
                cell.fg,
                cell.bg,
                cell.modifiers,
                mode,
            );
            cell.write_grapheme(&mut out);
        }

        if active_fg.is_some() || active_bg.is_some() || !active_mods.is_empty() {
            out.push_str(ANSI_RESET);
        }
    }

    out
}
