//! 零 TTY 依赖的二维单元格内存画布（[`CellBuffer`]）与宽字符安全写入。

use ironside_core::style::Color;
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
mod tests;
