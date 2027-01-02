//! Fundamental cell geometry and styled cell value types for [`super::CellBuffer`].

use ironside_core::style::{Color, TextModifiers};

use super::grapheme::cell_grapheme_width;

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
    /// Inline trailing combining marks / variation selectors / ZWJ scalars preserving grapheme clusters.
    pub extra: [char; 6],
    /// Number of valid scalars stored in [`Self::extra`] (`0..=6`).
    pub extra_len: u8,
    pub fg: Option<Color>,
    pub bg: Option<Color>,
    pub modifiers: TextModifiers,
    /// Marks the trailing half of a 2-column wide character.
    pub continuation: bool,
}

impl Cell {
    pub const fn blank() -> Self {
        Self {
            ch: ' ',
            extra: ['\0'; 6],
            extra_len: 0,
            fg: None,
            bg: None,
            modifiers: TextModifiers::NONE,
            continuation: false,
        }
    }

    pub fn push_combining(&mut self, ch: char) {
        let len = usize::from(self.extra_len);
        if len < self.extra.len() {
            self.extra[len] = ch;
            self.extra_len += 1;
        }
    }

    pub fn write_grapheme(&self, out: &mut String) {
        out.push(self.ch);
        for &c in &self.extra[..usize::from(self.extra_len)] {
            out.push(c);
        }
    }

    /// Returns the terminal column display width (`0`, `1`, or `2`) of this cell's grapheme cluster.
    pub fn display_width(&self) -> usize {
        if self.continuation {
            0
        } else {
            cell_grapheme_width(self.ch, &self.extra[..usize::from(self.extra_len)])
        }
    }

    pub(crate) fn from_grapheme(
        cluster: &str,
        fg: Option<Color>,
        bg: Option<Color>,
        modifiers: TextModifiers,
    ) -> Self {
        let mut chars = cluster.chars();
        let ch = chars.next().unwrap_or(' ');
        let mut cell = Self {
            ch,
            extra: ['\0'; 6],
            extra_len: 0,
            fg,
            bg,
            modifiers,
            continuation: false,
        };
        for extra_ch in chars {
            cell.push_combining(extra_ch);
        }
        cell
    }
}

impl Default for Cell {
    fn default() -> Self {
        Self::blank()
    }
}

/// A single changed cell emitted by [`super::CellBuffer::diff`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellPatch {
    pub col: usize,
    pub row: usize,
    pub cell: Cell,
}
