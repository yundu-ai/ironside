//! 零 TTY 依赖的二维单元格内存画布（[`CellBuffer`]）与宽字符安全写入。

use ironside_style::Color;
use unicode_width::UnicodeWidthChar;

/// 单元格坐标系下的矩形区域（左上角 `(x, y)`，宽高以单元格为单位）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CellRect {
    pub x: usize,
    pub y: usize,
    pub width: usize,
    pub height: usize,
}

impl CellRect {
    /// 创建新的单元格矩形。
    pub const fn new(x: usize, y: usize, width: usize, height: usize) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// 右边界列索引（半开区间上界）。
    pub const fn right(&self) -> usize {
        self.x.saturating_add(self.width)
    }

    /// 下边界行索引（半开区间上界）。
    pub const fn bottom(&self) -> usize {
        self.y.saturating_add(self.height)
    }

    /// 判断单元格坐标 `(col, row)` 是否落在矩形内。
    pub const fn contains(&self, col: usize, row: usize) -> bool {
        col >= self.x && col < self.right() && row >= self.y && row < self.bottom()
    }

    /// 计算与另一矩形的交集；无重叠或面积为零时返回 `None`。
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

/// 终端画布中的单个单元格。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cell {
    pub ch: char,
    pub fg: Option<Color>,
    pub bg: Option<Color>,
    /// 是否为宽字符（显示宽度 2）的后半续格占位。
    pub continuation: bool,
}

impl Cell {
    /// 返回空白单元格（空格、无前后景色、非续格）。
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

/// 纯内存二维终端单元格画布。
///
/// 维护宽字符不变量：任意 `continuation == true` 的单元格左侧必然紧邻宽度为 2 的主字格；
/// 覆写或裁剪双宽字符的任一半格时自动清理另一半，避免残留半字花屏。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CellBuffer {
    width: usize,
    height: usize,
    cells: Vec<Cell>,
}

impl CellBuffer {
    /// 创建指定列数与行数的空白画布。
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

    /// 画布列数。
    pub const fn width(&self) -> usize {
        self.width
    }

    /// 画布行数。
    pub const fn height(&self) -> usize {
        self.height
    }

    /// 画布整体边界矩形。
    pub const fn bounds(&self) -> CellRect {
        CellRect::new(0, 0, self.width, self.height)
    }

    /// 清空全部单元格为空白。
    pub fn clear(&mut self) {
        self.cells.fill(Cell::blank());
    }

    /// 调整画布尺寸并重置全部单元格为空白。
    pub fn resize(&mut self, width: usize, height: usize) {
        let len = width
            .checked_mul(height)
            .expect("CellBuffer dimensions overflow");
        self.width = width;
        self.height = height;
        self.cells.clear();
        self.cells.resize(len, Cell::blank());
    }

    /// 读取 `(col, row)` 处的单元格引用；越界时返回 `None`。
    pub fn get(&self, col: usize, row: usize) -> Option<&Cell> {
        if col < self.width && row < self.height {
            Some(&self.cells[self.index(col, row)])
        } else {
            None
        }
    }

    /// 在 `(col, row)` 写入单个字符；越界或零宽字符会被安全忽略。
    ///
    /// 若覆写现有双宽字符的任一半格，自动清理其配对半格为空格。
    /// 若写入双宽字符且贴近右边界放不下整字，则不写入半字。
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

    /// 以背景色填充矩形（与画布边界及可选裁剪区求交），并清理边界处被截断的宽字符半格。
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

    /// 从 `(col, row)` 起在单行写入字符串，返回游标推进的列数。
    ///
    /// - 宽度 0 的控制/组合字符会被跳过；
    /// - `bg` 为 `None` 时保留目标单元格原有背景色；
    /// - 宽字符（宽度 2）需要连续两列同时位于画布与 `clip` 内，否则整字截断并停止本行写入。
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
                        // Wide char straddles the left clip boundary; leave blank space instead of half-glyph.
                        self.clear_cell_preserving_bg(next_col, row);
                    }
                    cursor = cursor.saturating_add(2);
                }
                _ => {}
            }
        }

        cursor - col
    }

    /// 导出纯文本视图：按行以 `'\n'` 拼接，跳过 `continuation == true` 的续格占位。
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

    /// Cleans the paired cell when `(col, row)` is about to be overwritten and currently
    /// holds either half of a wide character.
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

    /// Clears `(col, row)` to a blank space (preserving its background color) and
    /// sanitizes its wide-character partner if `(col, row)` held either half of a wide glyph.
    fn clear_cell_preserving_bg(&mut self, col: usize, row: usize) {
        self.clear_wide_partner(col, row);
        let idx = self.index(col, row);
        let cell = &mut self.cells[idx];
        cell.ch = ' ';
        cell.fg = None;
        cell.continuation = false;
    }

    /// If `(col, row)` currently holds either half of a wide character, resets both
    /// `(col, row)` and its paired half to spaces (preserving background colors).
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
mod tests {
    use super::*;

    // ========================================================================
    // Slice 1: 创建、clear、resize、越界安全、ASCII 写入与纯文本导出
    // ========================================================================

    #[test]
    fn cell_rect_geometry_and_intersection() {
        let a = CellRect::new(2, 3, 6, 4);
        assert_eq!(a.right(), 8);
        assert_eq!(a.bottom(), 7);
        assert!(a.contains(2, 3));
        assert!(a.contains(7, 6));
        assert!(!a.contains(1, 3));
        assert!(!a.contains(8, 3));
        assert!(!a.contains(2, 7));

        let b = CellRect::new(5, 5, 10, 10);
        assert_eq!(a.intersect(&b), Some(CellRect::new(5, 5, 3, 2)));

        let disjoint = CellRect::new(8, 3, 2, 2);
        assert_eq!(a.intersect(&disjoint), None);

        let empty = CellRect::new(3, 4, 0, 2);
        assert_eq!(a.intersect(&empty), None);
        assert!(!empty.contains(3, 4));
    }

    #[test]
    fn buffer_creation_clear_resize_and_oob_safety() {
        let mut buf = CellBuffer::new(5, 2);
        assert_eq!(buf.width(), 5);
        assert_eq!(buf.height(), 2);
        assert_eq!(buf.bounds(), CellRect::new(0, 0, 5, 2));
        assert_eq!(buf.get(0, 0), Some(&Cell::blank()));
        assert_eq!(buf.get(5, 0), None);
        assert_eq!(buf.get(0, 2), None);

        // Out-of-bounds writes must be silently ignored.
        buf.set_cell(5, 0, 'X', None, None);
        buf.set_cell(0, 2, 'Y', None, None);
        assert_eq!(buf.write_str(5, 0, "abc", None, None, None), 0);
        assert_eq!(buf.write_str(0, 2, "abc", None, None, None), 0);

        let fg = Some(Color::rgb(255, 255, 255));
        let bg = Some(Color::rgb(10, 20, 30));
        let advanced = buf.write_str(0, 0, "hello", fg, bg, None);
        assert_eq!(advanced, 5);
        assert_eq!(buf.write_str(1, 1, "ok", fg, None, None), 2);
        assert_eq!(buf.to_plain_text(), "hello\n ok  ");
        assert_eq!(
            buf.get(0, 0),
            Some(&Cell {
                ch: 'h',
                fg,
                bg,
                continuation: false,
            })
        );

        buf.clear();
        assert_eq!(buf.to_plain_text(), "     \n     ");
        assert_eq!(buf.get(0, 0), Some(&Cell::blank()));

        buf.set_cell(0, 0, 'Z', fg, bg);
        buf.resize(3, 1);
        assert_eq!(buf.width(), 3);
        assert_eq!(buf.height(), 1);
        assert_eq!(buf.to_plain_text(), "   ");
        assert_eq!(buf.get(0, 0), Some(&Cell::blank()));

        // Growing resize also yields a clean blank grid, and zero-sized buffers never panic.
        buf.set_cell(0, 0, 'Q', fg, bg);
        buf.resize(4, 2);
        assert_eq!(buf.to_plain_text(), "    \n    ");

        let mut empty = CellBuffer::new(0, 0);
        empty.set_cell(0, 0, 'A', None, None);
        empty.fill_rect(CellRect::new(0, 0, 2, 2), Color::black(), None);
        assert_eq!(empty.write_str(0, 0, "abc", None, None, None), 0);
        assert_eq!(empty.to_plain_text(), "");
    }

    #[test]
    fn write_str_preserves_existing_background_when_bg_is_none() {
        let mut buf = CellBuffer::new(6, 1);
        let panel_bg = Color::rgb(30, 40, 50);
        let text_fg = Color::rgb(240, 240, 240);

        buf.fill_rect(CellRect::new(0, 0, 6, 1), panel_bg, None);
        buf.write_str(1, 0, "Hi", Some(text_fg), None, None);

        assert_eq!(buf.to_plain_text(), " Hi   ");
        assert_eq!(buf.get(1, 0).unwrap().bg, Some(panel_bg));
        assert_eq!(buf.get(1, 0).unwrap().fg, Some(text_fg));
        assert_eq!(buf.get(2, 0).unwrap().bg, Some(panel_bg));
    }

    // ========================================================================
    // Slice 2: 中文宽字符对齐、边界截断与覆写半格清理
    // ========================================================================

    #[test]
    fn cjk_wide_chars_occupy_two_columns_and_roundtrip_plain_text() {
        let mut buf = CellBuffer::new(10, 2);
        let fg = Some(Color::rgb(255, 255, 255));
        let bg = Some(Color::rgb(0, 64, 128));

        // Row 0: "买牛奶" (3 * 2 = 6 cols)
        let advanced = buf.write_str(0, 0, "买牛奶", fg, bg, None);
        assert_eq!(advanced, 6);
        assert_eq!(buf.get(0, 0).unwrap().ch, '买');
        assert!(!buf.get(0, 0).unwrap().continuation);
        assert!(buf.get(1, 0).unwrap().continuation);
        assert_eq!(buf.get(1, 0).unwrap().bg, bg);
        assert_eq!(buf.get(2, 0).unwrap().ch, '牛');
        assert!(buf.get(3, 0).unwrap().continuation);
        assert_eq!(buf.get(4, 0).unwrap().ch, '奶');
        assert!(buf.get(5, 0).unwrap().continuation);
        assert_eq!(buf.get(6, 0).unwrap().ch, ' ');

        // Row 1: mixed ASCII + CJK ("A中B文!" = 1 + 2 + 1 + 2 + 1 = 7 cols)
        let mixed = buf.write_str(0, 1, "A中B文!", fg, None, None);
        assert_eq!(mixed, 7);
        assert_eq!(buf.get(0, 1).unwrap().ch, 'A');
        assert_eq!(buf.get(1, 1).unwrap().ch, '中');
        assert!(buf.get(2, 1).unwrap().continuation);
        assert_eq!(buf.get(3, 1).unwrap().ch, 'B');
        assert_eq!(buf.get(4, 1).unwrap().ch, '文');
        assert!(buf.get(5, 1).unwrap().continuation);
        assert_eq!(buf.get(6, 1).unwrap().ch, '!');

        assert_eq!(buf.to_plain_text(), "买牛奶    \nA中B文!   ");
    }

    #[test]
    fn cjk_truncated_cleanly_at_buffer_and_clip_right_edges() {
        // Buffer width = 5: "买牛" fits (4 cols), "奶" needs cols 4..6 -> truncated cleanly.
        let mut buf = CellBuffer::new(5, 1);
        let advanced = buf.write_str(0, 0, "买牛奶!", None, None, None);
        assert_eq!(advanced, 4);
        assert_eq!(buf.to_plain_text(), "买牛 ");
        assert_eq!(buf.get(4, 0), Some(&Cell::blank()));

        // Clip right edge = col 5 (cols 2..5, width 3): "买" fits at 2..4, "牛" truncated at col 4.
        let mut clipped = CellBuffer::new(8, 1);
        let panel_bg = Color::rgb(15, 25, 35);
        let stale_fg = Color::rgb(200, 10, 10);
        clipped.fill_rect(CellRect::new(0, 0, 8, 1), panel_bg, None);
        clipped.write_str(0, 0, "01234567", Some(stale_fg), None, None);
        let clip = CellRect::new(2, 0, 3, 1);
        let written = clipped.write_str(2, 0, "买牛奶", None, None, Some(clip));
        assert_eq!(written, 2);
        assert_eq!(clipped.get(2, 0).unwrap().ch, '买');
        assert!(clipped.get(3, 0).unwrap().continuation);
        // Col 4 must be cleared to space (no stale '4' or stale fg) while keeping panel_bg;
        // col 5 outside clip must remain completely untouched.
        assert_eq!(clipped.get(4, 0).unwrap().ch, ' ');
        assert_eq!(clipped.get(4, 0).unwrap().fg, None);
        assert_eq!(clipped.get(4, 0).unwrap().bg, Some(panel_bg));
        assert!(!clipped.get(4, 0).unwrap().continuation);
        assert_eq!(clipped.get(5, 0).unwrap().ch, '5');
        assert_eq!(clipped.get(5, 0).unwrap().fg, Some(stale_fg));
        assert_eq!(clipped.to_plain_text(), "01买 567");
    }

    #[test]
    fn overwriting_either_half_of_wide_char_sanitizes_its_partner() {
        // Overwriting continuation cell clears the leading half.
        let mut buf = CellBuffer::new(6, 1);
        let bg = Color::rgb(12, 34, 56);
        buf.fill_rect(CellRect::new(0, 0, 6, 1), bg, None);
        buf.write_str(0, 0, "中文", None, None, None);

        buf.set_cell(1, 0, 'X', None, Some(bg));
        assert_eq!(buf.get(0, 0).unwrap().ch, ' ');
        assert!(!buf.get(0, 0).unwrap().continuation);
        assert_eq!(buf.get(0, 0).unwrap().bg, Some(bg));
        assert_eq!(buf.get(1, 0).unwrap().ch, 'X');
        assert_eq!(buf.to_plain_text(), " X文  ");

        // Overwriting leading half clears the continuation cell.
        buf.write_str(0, 0, "中文", None, None, None);
        buf.set_cell(2, 0, 'Y', None, Some(bg));
        assert_eq!(buf.get(2, 0).unwrap().ch, 'Y');
        assert_eq!(buf.get(3, 0).unwrap().ch, ' ');
        assert!(!buf.get(3, 0).unwrap().continuation);
        assert_eq!(buf.to_plain_text(), "中Y   ");

        // Overwriting with another wide char straddling both existing wide chars cleans both ends.
        buf.write_str(0, 0, "中文", None, None, None);
        buf.write_str(1, 0, "好", None, None, None);
        assert_eq!(buf.get(0, 0).unwrap().ch, ' ');
        assert_eq!(buf.get(1, 0).unwrap().ch, '好');
        assert!(buf.get(2, 0).unwrap().continuation);
        assert_eq!(buf.get(3, 0).unwrap().ch, ' ');
        assert!(!buf.get(3, 0).unwrap().continuation);
        assert_eq!(buf.to_plain_text(), " 好   ");
    }

    #[test]
    fn wide_char_truncated_at_edge_sanitizes_previous_wide_char_half() {
        let mut buf = CellBuffer::new(4, 1);
        buf.write_str(2, 0, "好", None, None, None);
        assert_eq!(buf.to_plain_text(), "  好");

        // Attempting to write a wide char at col 3 (the continuation of '好') cannot fit,
        // and must cleanly sanitize the pre-existing wide char at cols 2..4.
        let advanced = buf.write_str(3, 0, "中", None, None, None);
        assert_eq!(advanced, 0);
        assert_eq!(buf.to_plain_text(), "    ");
        assert!(!buf.get(2, 0).unwrap().continuation);
        assert!(!buf.get(3, 0).unwrap().continuation);
    }

    #[test]
    fn fill_rect_cleans_orphaned_wide_char_halves_along_both_edges() {
        let mut buf = CellBuffer::new(6, 1);
        buf.write_str(0, 0, "买牛奶", None, None, None);
        assert_eq!(buf.to_plain_text(), "买牛奶");

        // Fill cols 1..5: cuts across '买' (0..2) on the left and '奶' (4..6) on the right.
        let fill_bg = Color::rgb(80, 80, 80);
        buf.fill_rect(CellRect::new(1, 0, 4, 1), fill_bg, None);

        assert_eq!(buf.to_plain_text(), "      ");
        for col in 0..6 {
            assert!(!buf.get(col, 0).unwrap().continuation);
        }
        assert_eq!(buf.get(0, 0).unwrap().bg, None);
        assert_eq!(buf.get(1, 0).unwrap().bg, Some(fill_bg));
        assert_eq!(buf.get(4, 0).unwrap().bg, Some(fill_bg));
        assert_eq!(buf.get(5, 0).unwrap().bg, None);

        // Clipped fill_rect only paints within the intersection of rect and clip.
        let clip_bg = Color::rgb(10, 20, 30);
        buf.fill_rect(
            CellRect::new(0, 0, 6, 1),
            clip_bg,
            Some(CellRect::new(2, 0, 2, 1)),
        );
        assert_eq!(buf.get(1, 0).unwrap().bg, Some(fill_bg));
        assert_eq!(buf.get(2, 0).unwrap().bg, Some(clip_bg));
        assert_eq!(buf.get(3, 0).unwrap().bg, Some(clip_bg));
        assert_eq!(buf.get(4, 0).unwrap().bg, Some(fill_bg));
    }

    #[test]
    fn set_cell_handles_wide_and_zero_width_chars_safely() {
        let mut buf = CellBuffer::new(3, 1);
        buf.set_cell(0, 0, '中', None, None);
        assert_eq!(buf.to_plain_text(), "中 ");
        assert!(buf.get(1, 0).unwrap().continuation);

        // Wide char at last column does not fit and is ignored without leaving half-glyphs.
        buf.set_cell(2, 0, '文', None, None);
        assert_eq!(buf.to_plain_text(), "中 ");
        assert!(!buf.get(2, 0).unwrap().continuation);

        // Zero-width control char is ignored.
        buf.set_cell(0, 0, '\n', None, None);
        assert_eq!(buf.to_plain_text(), "中 ");
    }

    #[test]
    fn write_str_skips_zero_width_and_handles_left_clip_wide_char() {
        let mut buf = CellBuffer::new(6, 1);
        // Zero-width control & combining chars are skipped safely.
        let adv = buf.write_str(0, 0, "a\0\u{0301}b", None, None, None);
        assert_eq!(adv, 2);
        assert_eq!(buf.to_plain_text(), "ab    ");

        // Wide char straddling left clip boundary (col 0..2 vs clip 1..5) leaves blank space
        // inside clip instead of stale '1' or half-glyph, without touching col 0 or col 5.
        buf.clear();
        buf.write_str(0, 0, "012345", None, None, None);
        let clip = CellRect::new(1, 0, 4, 1);
        let written = buf.write_str(0, 0, "买牛奶", None, None, Some(clip));
        assert_eq!(written, 4);
        assert_eq!(buf.get(0, 0).unwrap().ch, '0');
        assert_eq!(buf.get(1, 0).unwrap().ch, ' ');
        assert_eq!(buf.get(2, 0).unwrap().ch, '牛');
        assert!(buf.get(3, 0).unwrap().continuation);
        assert_eq!(buf.get(4, 0).unwrap().ch, ' ');
        assert_eq!(buf.get(5, 0).unwrap().ch, '5');
        assert_eq!(buf.to_plain_text(), "0 牛 5");
    }
}
