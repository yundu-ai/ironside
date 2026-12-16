//! TTY-free 2D terminal cell buffer with wide-character integrity invariants.

use ironside_core::style::Color;
use unicode_width::UnicodeWidthChar;

/// Rectangle in terminal cell coordinates with top-left origin `(x, y)` and cell-unit dimensions.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellRect {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

impl CellRect {
    pub const fn new(x: usize, y: usize, width: usize, height: usize) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Exclusive right column index (half-open bound).
    pub const fn right(&self) -> usize {
        self.x.saturating_add(self.width)
    }

    /// Exclusive bottom row index (half-open bound).
    pub const fn bottom(&self) -> usize {
        self.y.saturating_add(self.height)
    }

    pub const fn contains(&self, col: usize, row: usize) -> bool {
        col >= self.x && col < self.right() && row >= self.y && row < self.bottom()
    }

    /// Returns the overlapping rectangle, or `None` when disjoint or zero-area.
    pub const fn intersect(&self, other: &Self) -> Option<Self> {
        let left = if self.x > other.x { self.x } else { other.x };
        let top = if self.y > other.y { self.y } else { other.y };
        let right = if self.right() < other.right() {
            self.right()
        } else {
            other.right()
        };
        let bottom = if self.bottom() < other.bottom() {
            self.bottom()
        } else {
            other.bottom()
        };

        if left < right && top < bottom {
            Some(Self {
                x: left,
                y: top,
                width: right - left,
                height: bottom - top,
            })
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: Option<Color>,
    pub bg: Option<Color>,
    /// Marks the trailing half of a 2-column wide character.
    pub continuation: bool,
}

impl Cell {
    pub const fn blank() -> Self {
        Self {
            ch: ' ',
            fg: None,
            bg: None,
            continuation: false,
        }
    }
}

impl Default for Cell {
    fn default() -> Self {
        Self::blank()
    }
}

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

    pub fn get(&self, col: usize, row: usize) -> Option<&Cell> {
        if col < self.width && row < self.height {
            Some(&self.cells[self.index(col, row)])
        } else {
            None
        }
    }

    /// Writes a single character at `(col, row)`, ignoring out-of-bounds or zero-width input.
    ///
    /// Overwriting either half of an existing wide character clears its partner; a wide character
    /// that cannot fit before the right edge is dropped rather than written partially.
    pub fn set_cell(
        &mut self,
        col: usize,
        row: usize,
        ch: char,
        fg: Option<Color>,
        bg: Option<Color>,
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
                self.cells[idx] = Cell {
                    ch,
                    fg,
                    bg,
                    continuation: false,
                };
            }
            2 => match col.checked_add(1) {
                Some(next_col) if next_col < self.width => {
                    self.clear_wide_partner(col, row);
                    self.clear_wide_partner(next_col, row);
                    let idx = self.index(col, row);
                    self.cells[idx] = Cell {
                        ch,
                        fg,
                        bg,
                        continuation: false,
                    };
                    self.cells[idx + 1] = Cell {
                        ch: ' ',
                        fg: None,
                        bg,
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

    /// Fills `rect` intersected with buffer bounds and `clip`, clearing orphaned wide-char halves on both edges.
    pub fn fill_rect(&mut self, rect: CellRect, bg: Color, clip: Option<CellRect>) {
        let Some(mut area) = rect.intersect(&self.bounds()) else {
            return;
        };
        if let Some(clip_rect) = clip {
            let Some(clipped) = area.intersect(&clip_rect) else {
                return;
            };
            area = clipped;
        }

        let fill_cell = Cell {
            ch: ' ',
            fg: None,
            bg: Some(bg),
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
    }

    /// Writes `text` on a single row starting at `(col, row)` and returns columns advanced.
    ///
    /// Skips zero-width characters, preserves existing cell backgrounds when `bg` is `None`, and
    /// stops cleanly when a 2-column wide character cannot fit completely within bounds and `clip`.
    pub fn write_str(
        &mut self,
        col: usize,
        row: usize,
        text: &str,
        fg: Option<Color>,
        bg: Option<Color>,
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

        for ch in text.chars() {
            let char_width = UnicodeWidthChar::width(ch).unwrap_or(0);
            if char_width == 0 {
                continue;
            }
            if cursor >= effective_clip.right() {
                break;
            }

            match char_width {
                1 => {
                    if cursor >= effective_clip.x {
                        self.clear_wide_partner(cursor, row);
                        let idx = self.index(cursor, row);
                        let effective_bg = bg.or(self.cells[idx].bg);
                        self.cells[idx] = Cell {
                            ch,
                            fg,
                            bg: effective_bg,
                            continuation: false,
                        };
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
                        let effective_bg = bg.or(self.cells[idx].bg);
                        self.cells[idx] = Cell {
                            ch,
                            fg,
                            bg: effective_bg,
                            continuation: false,
                        };
                        self.cells[idx + 1] = Cell {
                            ch: ' ',
                            fg: None,
                            bg: effective_bg,
                            continuation: true,
                        };
                    } else if next_col == effective_clip.x {
                        // Wide char straddles the left clip boundary; clear the visible cell instead of leaving a half-glyph.
                        self.clear_cell_preserving_bg(next_col, row);
                    }
                    cursor = cursor.saturating_add(2);
                }
                _ => {}
            }
        }

        cursor - col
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
                    out.push(cell.ch);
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
            prev.fg = None;
            prev.continuation = false;
        }
        if col + 1 < self.width && self.cells[idx + 1].continuation {
            let next = &mut self.cells[idx + 1];
            next.ch = ' ';
            next.fg = None;
            next.continuation = false;
        }
    }

    fn clear_cell_preserving_bg(&mut self, col: usize, row: usize) {
        self.clear_wide_partner(col, row);
        let idx = self.index(col, row);
        let cell = &mut self.cells[idx];
        cell.ch = ' ';
        cell.fg = None;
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

#[cfg(test)]
mod tests;
