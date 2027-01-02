//! TTY-free 2D terminal cell buffer with wide-character integrity invariants, SGR modifiers,
//! Porter-Duff alpha compositing, and minimal cell-diff computation.

mod grapheme;
mod types;

use ironside_core::style::{Color, TextModifiers};
use unicode_width::UnicodeWidthChar;

pub(crate) use grapheme::{display_width, graphemes};
pub use types::{Cell, CellPatch, CellRect};

/// Default dark fallback canvas used when alpha-compositing over an unset terminal cell background.
const DEFAULT_CANVAS_BG: Color = Color::rgb(12, 16, 22);

/// In-memory 2D terminal cell grid maintaining wide-character pairing invariants.
///
/// Every cell with `continuation == true` is immediately preceded by a width-2 leading cell;
/// overwriting or clipping either half clears its partner to prevent torn glyphs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellBuffer {
    width: usize,
    height: usize,
    cells: Vec<Cell>,
}

impl CellBuffer {
    pub fn new(width: usize, height: usize) -> Self {
        let len = width
            .checked_mul(height)
            .expect("CellBuffer dimensions overflow");
        Self {
            width,
            height,
            cells: vec![Cell::blank(); len],
        }
    }

    pub const fn width(&self) -> usize {
        self.width
    }

    pub const fn height(&self) -> usize {
        self.height
    }

    pub const fn bounds(&self) -> CellRect {
        CellRect::new(0, 0, self.width, self.height)
    }

    pub fn clear(&mut self) {
        self.cells.fill(Cell::blank());
    }

    /// Resizes the grid and resets every cell to blank.
    pub fn resize(&mut self, width: usize, height: usize) {
        let len = width
            .checked_mul(height)
            .expect("CellBuffer dimensions overflow");
        self.width = width;
        self.height = height;
        self.cells.clear();
        self.cells.resize(len, Cell::blank());
    }

    /// Copies dimensions and cell contents from `source` in place, reusing allocated capacity.
    pub fn copy_from(&mut self, source: &Self) {
        self.width = source.width;
        self.height = source.height;
        if self.cells.len() == source.cells.len() {
            self.cells.copy_from_slice(&source.cells);
        } else {
            self.cells.clear();
            self.cells.extend_from_slice(&source.cells);
        }
    }

    pub fn get(&self, col: usize, row: usize) -> Option<&Cell> {
        if col < self.width && row < self.height {
            Some(&self.cells[self.index(col, row)])
        } else {
            None
        }
    }

    /// Writes a single unstyled character at `(col, row)`, ignoring out-of-bounds or zero-width input.
    pub fn set_cell(
        &mut self,
        col: usize,
        row: usize,
        ch: char,
        fg: Option<Color>,
        bg: Option<Color>,
    ) {
        self.set_cell_styled(col, row, ch, fg, bg, TextModifiers::NONE);
    }

    /// Writes a single styled character at `(col, row)`, maintaining wide-character pairing invariants.
    pub fn set_cell_styled(
        &mut self,
        col: usize,
        row: usize,
        ch: char,
        fg: Option<Color>,
        bg: Option<Color>,
        modifiers: TextModifiers,
    ) {
        if col >= self.width || row >= self.height {
            return;
        }

        let char_width = UnicodeWidthChar::width(ch).unwrap_or(0);
        match char_width {
            0 => {}
            1 => {
                self.clear_wide_partner(col, row);
                let idx = self.index(col, row);
                let effective_bg = resolve_overlay_bg(bg, self.cells[idx].bg);
                let effective_fg = fg.map(|c| resolve_fg_color(c, effective_bg));
                self.cells[idx] = Cell {
                    ch,
                    extra: ['\0'; 6],
                    extra_len: 0,
                    fg: effective_fg,
                    bg: effective_bg,
                    modifiers,
                    continuation: false,
                };
            }
            2 => match col.checked_add(1) {
                Some(next_col) if next_col < self.width => {
                    self.clear_wide_partner(col, row);
                    self.clear_wide_partner(next_col, row);
                    let idx = self.index(col, row);
                    let effective_bg = resolve_overlay_bg(bg, self.cells[idx].bg);
                    let effective_fg = fg.map(|c| resolve_fg_color(c, effective_bg));
                    self.cells[idx] = Cell {
                        ch,
                        extra: ['\0'; 6],
                        extra_len: 0,
                        fg: effective_fg,
                        bg: effective_bg,
                        modifiers,
                        continuation: false,
                    };
                    self.cells[idx + 1] = Cell {
                        ch: ' ',
                        extra: ['\0'; 6],
                        extra_len: 0,
                        fg: None,
                        bg: effective_bg,
                        modifiers: TextModifiers::NONE,
                        continuation: true,
                    };
                }
                _ => {
                    self.sanitize_if_wide_part(col, row);
                }
            },
            _ => {}
        }
    }

    /// Fills `rect` intersected with buffer bounds and `clip`.
    ///
    /// Opaque colors (`bg.a == 255`) clear cells to spaces and clean orphaned wide-char halves on
    /// both edges. Translucent colors (`0 < bg.a < 255`) alpha-blend over existing cell backgrounds
    /// and tint foreground colors so dimmed backdrops and translucent highlights preserve content.
    pub fn fill_rect(&mut self, rect: CellRect, bg: Color, clip: Option<CellRect>) {
        if bg.a == 0 {
            return;
        }
        let Some(mut area) = rect.intersect(&self.bounds()) else {
            return;
        };
        if let Some(clip_rect) = clip {
            let Some(clipped) = area.intersect(&clip_rect) else {
                return;
            };
            area = clipped;
        }

        if bg.a == 255 {
            let fill_cell = Cell {
                ch: ' ',
                extra: ['\0'; 6],
                extra_len: 0,
                fg: None,
                bg: Some(bg),
                modifiers: TextModifiers::NONE,
                continuation: false,
            };
            let last_col = area.right() - 1;

            for row in area.y..area.bottom() {
                self.clear_wide_partner(area.x, row);
                self.clear_wide_partner(last_col, row);
                let row_start = self.index(area.x, row);
                let row_end = row_start + area.width;
                self.cells[row_start..row_end].fill(fill_cell);
            }
            return;
        }

        for row in area.y..area.bottom() {
            let row_start = self.index(area.x, row);
            let row_end = row_start + area.width;
            for cell in &mut self.cells[row_start..row_end] {
                let base_bg = cell.bg.unwrap_or(DEFAULT_CANVAS_BG);
                let blended_bg = bg.blend_over(base_bg);
                cell.bg = Some(blended_bg);
                if let Some(fg) = cell.fg {
                    cell.fg = Some(bg.blend_over(fg));
                }
            }
        }
    }

    /// Writes unstyled `text` on a single row starting at `(col, row)` and returns columns advanced.
    pub fn write_str(
        &mut self,
        col: usize,
        row: usize,
        text: &str,
        fg: Option<Color>,
        bg: Option<Color>,
        clip: Option<CellRect>,
    ) -> usize {
        self.write_str_styled(col, row, text, fg, bg, TextModifiers::NONE, clip)
    }

    /// Writes styled `text` on a single row starting at `(col, row)` and returns columns advanced.
    ///
    /// Skips zero-width characters, preserves existing cell backgrounds when `bg` is `None`, and
    /// stops cleanly when a 2-column wide character cannot fit completely within bounds and `clip`.
    #[allow(clippy::too_many_arguments)]
    pub fn write_str_styled(
        &mut self,
        col: usize,
        row: usize,
        text: &str,
        fg: Option<Color>,
        bg: Option<Color>,
        modifiers: TextModifiers,
        clip: Option<CellRect>,
    ) -> usize {
        let bounds = self.bounds();
        let effective_clip = match clip {
            Some(c) => match bounds.intersect(&c) {
                Some(inter) => inter,
                None => return 0,
            },
            None => {
                if bounds.width == 0 || bounds.height == 0 {
                    return 0;
                }
                bounds
            }
        };

        if row < effective_clip.y || row >= effective_clip.bottom() {
            return 0;
        }

        let mut cursor = col;
        let mut last_written_col: Option<usize> = None;

        for cluster in graphemes(text) {
            if cluster.text.chars().all(char::is_control) {
                continue;
            }
            if cluster.width == 0 {
                if let Some(prev_col) = last_written_col {
                    let idx = self.index(prev_col, row);
                    for ch in cluster.text.chars() {
                        if !ch.is_control() {
                            self.cells[idx].push_combining(ch);
                        }
                    }
                }
                continue;
            }
            if cursor >= effective_clip.right() {
                break;
            }

            match cluster.width {
                1 => {
                    if cursor >= effective_clip.x {
                        self.clear_wide_partner(cursor, row);
                        let idx = self.index(cursor, row);
                        let effective_bg = resolve_overlay_bg(bg, self.cells[idx].bg);
                        let effective_fg = fg.map(|c| resolve_fg_color(c, effective_bg));
                        self.cells[idx] = Cell::from_grapheme(
                            cluster.text,
                            effective_fg,
                            effective_bg,
                            modifiers,
                        );
                        last_written_col = Some(cursor);
                    } else {
                        last_written_col = None;
                    }
                    cursor = cursor.saturating_add(1);
                }
                2 => {
                    let Some(next_col) = cursor.checked_add(1) else {
                        break;
                    };
                    if next_col >= effective_clip.right() {
                        if cursor >= effective_clip.x && cursor < effective_clip.right() {
                            self.clear_cell_preserving_bg(cursor, row);
                        }
                        break;
                    }

                    if cursor >= effective_clip.x {
                        self.clear_wide_partner(cursor, row);
                        self.clear_wide_partner(next_col, row);
                        let idx = self.index(cursor, row);
                        let effective_bg = resolve_overlay_bg(bg, self.cells[idx].bg);
                        let effective_fg = fg.map(|c| resolve_fg_color(c, effective_bg));
                        self.cells[idx] = Cell::from_grapheme(
                            cluster.text,
                            effective_fg,
                            effective_bg,
                            modifiers,
                        );
                        self.cells[idx + 1] = Cell {
                            ch: ' ',
                            extra: ['\0'; 6],
                            extra_len: 0,
                            fg: None,
                            bg: effective_bg,
                            modifiers: TextModifiers::NONE,
                            continuation: true,
                        };
                        last_written_col = Some(cursor);
                    } else if next_col == effective_clip.x {
                        // Wide cluster straddles the left clip boundary; clear the visible cell instead of leaving a half-glyph.
                        self.clear_cell_preserving_bg(next_col, row);
                        last_written_col = None;
                    } else {
                        last_written_col = None;
                    }
                    cursor = cursor.saturating_add(2);
                }
                _ => {}
            }
        }

        cursor - col
    }

    /// Computes minimal cell patches transitioning `previous` into `self`.
    ///
    /// Returns every non-continuation cell when dimensions differ, and safely includes wide-char
    /// leading cells whenever either half changes so incremental terminal updates never tear glyphs.
    pub fn diff(&self, previous: &Self) -> Vec<CellPatch> {
        let mut patches = Vec::new();
        self.for_each_diff(previous, |patch| patches.push(patch));
        patches
    }

    /// Streams changed non-continuation cells from `previous` into `self` without intermediate allocation.
    pub(crate) fn for_each_diff(&self, previous: &Self, mut f: impl FnMut(CellPatch)) {
        let same_size = self.width == previous.width && self.height == previous.height;

        for row in 0..self.height {
            let mut col = 0;
            while col < self.width {
                let idx = self.index(col, row);
                let curr = self.cells[idx];
                if curr.continuation {
                    col += 1;
                    continue;
                }

                let is_wide = col + 1 < self.width && self.cells[idx + 1].continuation;
                let changed = if !same_size {
                    true
                } else {
                    let prev_curr = previous.cells[idx];
                    let curr_diff = curr != prev_curr;
                    let partner_diff = is_wide && (self.cells[idx + 1] != previous.cells[idx + 1]);
                    curr_diff || partner_diff
                };

                if changed {
                    f(CellPatch {
                        col,
                        row,
                        cell: curr,
                    });
                }

                col += if is_wide { 2 } else { 1 };
            }
        }
    }

    /// Exports lines joined by `'\n'`, omitting wide-character continuation cells.
    pub fn to_plain_text(&self) -> String {
        let mut out = String::with_capacity(self.cells.len() + self.height);
        for row in 0..self.height {
            if row > 0 {
                out.push('\n');
            }
            let row_start = row * self.width;
            for cell in &self.cells[row_start..row_start + self.width] {
                if !cell.continuation {
                    cell.write_grapheme(&mut out);
                }
            }
        }
        out
    }

    #[inline]
    const fn index(&self, col: usize, row: usize) -> usize {
        row * self.width + col
    }

    fn clear_wide_partner(&mut self, col: usize, row: usize) {
        let idx = self.index(col, row);
        if self.cells[idx].continuation && col > 0 {
            let prev = &mut self.cells[idx - 1];
            prev.ch = ' ';
            prev.extra_len = 0;
            prev.fg = None;
            prev.modifiers = TextModifiers::NONE;
            prev.continuation = false;
        }
        if col + 1 < self.width && self.cells[idx + 1].continuation {
            let next = &mut self.cells[idx + 1];
            next.ch = ' ';
            next.extra_len = 0;
            next.fg = None;
            next.modifiers = TextModifiers::NONE;
            next.continuation = false;
        }
    }

    fn clear_cell_preserving_bg(&mut self, col: usize, row: usize) {
        self.clear_wide_partner(col, row);
        let idx = self.index(col, row);
        let cell = &mut self.cells[idx];
        cell.ch = ' ';
        cell.extra_len = 0;
        cell.fg = None;
        cell.modifiers = TextModifiers::NONE;
        cell.continuation = false;
    }

    fn sanitize_if_wide_part(&mut self, col: usize, row: usize) {
        let idx = self.index(col, row);
        let is_continuation = self.cells[idx].continuation;
        let is_leading = col + 1 < self.width && self.cells[idx + 1].continuation;
        if is_continuation || is_leading {
            self.clear_cell_preserving_bg(col, row);
        }
    }
}

fn resolve_overlay_bg(incoming: Option<Color>, existing: Option<Color>) -> Option<Color> {
    match incoming {
        None => existing,
        Some(c) if c.a == 0 => existing,
        Some(c) if c.a == 255 => Some(c),
        Some(c) => Some(c.blend_over(existing.unwrap_or(DEFAULT_CANVAS_BG))),
    }
}

fn resolve_fg_color(fg: Color, effective_bg: Option<Color>) -> Color {
    if fg.a == 255 {
        fg
    } else {
        fg.blend_over(effective_bg.unwrap_or(DEFAULT_CANVAS_BG))
    }
}

#[cfg(test)]
mod tests;
