//! 消费统一 [`RenderScene`] 的终端渲染器（[`TerminalRenderer`]）。

use ironside_geometry::{Point, Rect};
use ironside_render::Renderer;
use ironside_scene::{DrawCall, RenderScene};
use ironside_style::{Border, BorderStyle, Color};
use unicode_width::UnicodeWidthChar;

use crate::cell::{CellBuffer, CellRect};
use crate::color::{ANSI_RESET, TerminalColorMode, encode_bg, encode_fg};

/// 基于纯内存 [`CellBuffer`] 的终端渲染器。
#[derive(Debug, Clone)]
pub struct TerminalRenderer {
    buffer: CellBuffer,
    color_mode: TerminalColorMode,
    diagnostic_mode: bool,
    diagnostics: Vec<String>,
}

impl TerminalRenderer {
    /// 创建指定行列尺寸的终端渲染器（默认 [`TerminalColorMode::TrueColor`]，关闭诊断模式）。
    pub fn new(width: usize, height: usize) -> Self {
        Self {
            buffer: CellBuffer::new(width, height),
            color_mode: TerminalColorMode::TrueColor,
            diagnostic_mode: false,
            diagnostics: Vec::new(),
        }
    }

    /// 按当前进程环境变量自动探测颜色模式创建终端渲染器。
    pub fn from_env(width: usize, height: usize) -> Self {
        Self::new(width, height).with_color_mode(TerminalColorMode::detect_from_env())
    }

    /// 显式设置颜色编码档位。
    pub fn with_color_mode(mut self, mode: TerminalColorMode) -> Self {
        self.color_mode = mode;
        self
    }

    /// 开启或关闭开发期降级诊断记录。
    pub fn with_diagnostics(mut self, enabled: bool) -> Self {
        self.diagnostic_mode = enabled;
        self
    }

    /// 调整画布尺寸并清空旧帧内容。
    pub fn resize(&mut self, width: usize, height: usize) {
        self.buffer.resize(width, height);
    }

    /// 当前颜色编码模式。
    pub const fn color_mode(&self) -> TerminalColorMode {
        self.color_mode
    }

    /// 获取底层只读 [`CellBuffer`]。
    pub fn buffer(&self) -> &CellBuffer {
        &self.buffer
    }

    /// 获取最近一帧渲染记录的降级诊断列表。
    pub fn diagnostics(&self) -> &[String] {
        &self.diagnostics
    }

    /// 导出无转义码的纯文本帧视图。
    pub fn to_plain_text(&self) -> String {
        self.buffer.to_plain_text()
    }

    /// 导出带 ANSI SGR 颜色转义码的完整终端帧字符串。
    ///
    /// 每行独立追踪 `(fg, bg)` 状态以避免冗余转义码，跳过宽字符续格占位，
    /// 并在行末存在激活颜色时输出 [`ANSI_RESET`] 防止串色。
    pub fn to_ansi_string(&self) -> String {
        let width = self.buffer.width();
        let height = self.buffer.height();
        let mut out = String::with_capacity(width.saturating_mul(height) + height);

        for row in 0..height {
            if row > 0 {
                out.push('\n');
            }
            let mut active_fg: Option<Color> = None;
            let mut active_bg: Option<Color> = None;

            for col in 0..width {
                let Some(cell) = self.buffer.get(col, row) else {
                    continue;
                };
                if cell.continuation {
                    continue;
                }

                if cell.fg != active_fg || cell.bg != active_bg {
                    let fg_cleared = active_fg.is_some() && cell.fg.is_none();
                    let bg_cleared = active_bg.is_some() && cell.bg.is_none();
                    if fg_cleared || bg_cleared {
                        out.push_str(ANSI_RESET);
                        active_fg = None;
                        active_bg = None;
                    }
                    if cell.fg != active_fg {
                        if let Some(fg) = cell.fg {
                            out.push_str(&encode_fg(fg, self.color_mode));
                        }
                        active_fg = cell.fg;
                    }
                    if cell.bg != active_bg {
                        if let Some(bg) = cell.bg {
                            out.push_str(&encode_bg(bg, self.color_mode));
                        }
                        active_bg = cell.bg;
                    }
                }

                out.push(cell.ch);
            }

            if active_fg.is_some() || active_bg.is_some() {
                out.push_str(ANSI_RESET);
            }
        }

        out
    }

    fn render_rectangle(
        &mut self,
        rect: Rect<f32>,
        color: Color,
        border: Option<Border>,
        active_clip: CellRect,
    ) {
        let Some(logical) = LogicalRect::from_rect(rect) else {
            return;
        };

        if color.a > 0 {
            if let Some(fill_area) = logical.intersect_cell_rect(active_clip) {
                self.buffer.fill_rect(fill_area, color, Some(active_clip));
            }
        }

        if let Some(border) = border {
            if border.width.is_finite() && border.width > 0.0 && border.color.a > 0 {
                self.draw_border(logical, border, active_clip);
            }
        }
    }

    fn draw_border(&mut self, logical: LogicalRect, border: Border, clip: CellRect) {
        let glyphs = BorderGlyphs::for_style(border.style);
        let width = logical.right.saturating_sub(logical.left);
        let height = logical.bottom.saturating_sub(logical.top);
        let last_x = logical.right - 1;
        let last_y = logical.bottom - 1;

        let clip_left = clip.x as i64;
        let clip_right = clip.right() as i64;
        let clip_top = clip.y as i64;
        let clip_bottom = clip.bottom() as i64;

        if width == 1 && height == 1 {
            self.draw_border_cell(logical.left, logical.top, '□', border.color, clip);
            return;
        }
        if width == 1 {
            let y_start = logical.top.max(clip_top);
            let y_end = logical.bottom.min(clip_bottom);
            for y in y_start..y_end {
                self.draw_border_cell(logical.left, y, glyphs.vertical, border.color, clip);
            }
            return;
        }
        if height == 1 {
            let x_start = logical.left.max(clip_left);
            let x_end = logical.right.min(clip_right);
            for x in x_start..x_end {
                self.draw_border_cell(x, logical.top, glyphs.horizontal, border.color, clip);
            }
            return;
        }

        self.draw_border_cell(
            logical.left,
            logical.top,
            glyphs.top_left,
            border.color,
            clip,
        );
        self.draw_border_cell(last_x, logical.top, glyphs.top_right, border.color, clip);
        self.draw_border_cell(logical.left, last_y, glyphs.bottom_left, border.color, clip);
        self.draw_border_cell(last_x, last_y, glyphs.bottom_right, border.color, clip);

        let inner_x_start = (logical.left + 1).max(clip_left);
        let inner_x_end = last_x.min(clip_right);
        if inner_x_start < inner_x_end {
            if logical.top >= clip_top && logical.top < clip_bottom {
                for x in inner_x_start..inner_x_end {
                    self.draw_border_cell(x, logical.top, glyphs.horizontal, border.color, clip);
                }
            }
            if last_y >= clip_top && last_y < clip_bottom {
                for x in inner_x_start..inner_x_end {
                    self.draw_border_cell(x, last_y, glyphs.horizontal, border.color, clip);
                }
            }
        }

        let inner_y_start = (logical.top + 1).max(clip_top);
        let inner_y_end = last_y.min(clip_bottom);
        if inner_y_start < inner_y_end {
            if logical.left >= clip_left && logical.left < clip_right {
                for y in inner_y_start..inner_y_end {
                    self.draw_border_cell(logical.left, y, glyphs.vertical, border.color, clip);
                }
            }
            if last_x >= clip_left && last_x < clip_right {
                for y in inner_y_start..inner_y_end {
                    self.draw_border_cell(last_x, y, glyphs.vertical, border.color, clip);
                }
            }
        }
    }

    fn draw_border_cell(&mut self, x: i64, y: i64, ch: char, fg: Color, clip: CellRect) {
        let (Ok(col), Ok(row)) = (usize::try_from(x), usize::try_from(y)) else {
            return;
        };
        if !clip.contains(col, row) {
            return;
        }
        let existing_bg = self.buffer.get(col, row).and_then(|cell| cell.bg);
        self.buffer.set_cell(col, row, ch, Some(fg), existing_bg);
    }

    fn render_text(
        &mut self,
        position: Point<f32>,
        text: &str,
        color: Color,
        active_clip: CellRect,
    ) {
        if !position.x.is_finite() || !position.y.is_finite() || text.is_empty() || color.a == 0 {
            return;
        }

        let start_col = position.x.floor() as i64;
        if start_col >= active_clip.right() as i64 {
            return;
        }

        let base_row = position.y.floor() as i64;
        let clip_top = active_clip.y as i64;
        let clip_bottom = active_clip.bottom() as i64;
        let fg = Some(color);

        for (line_idx, raw_line) in text.split('\n').enumerate() {
            let row_i = base_row.saturating_add(line_idx as i64);
            if row_i >= clip_bottom {
                break;
            }
            if row_i < clip_top {
                continue;
            }
            let Ok(row) = usize::try_from(row_i) else {
                continue;
            };
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            self.write_line_at(start_col, row, line, fg, active_clip);
        }
    }

    fn write_line_at(
        &mut self,
        start_col: i64,
        row: usize,
        line: &str,
        fg: Option<Color>,
        active_clip: CellRect,
    ) {
        if start_col >= 0 {
            if let Ok(col) = usize::try_from(start_col) {
                self.buffer
                    .write_str(col, row, line, fg, None, Some(active_clip));
            }
            return;
        }

        let mut cursor = start_col;
        let mut rest_start = line.len();
        for (byte_idx, ch) in line.char_indices() {
            let char_width = UnicodeWidthChar::width(ch).unwrap_or(0) as i64;
            if char_width == 0 {
                continue;
            }
            if cursor >= 0 {
                rest_start = byte_idx;
                break;
            }
            let next = cursor.saturating_add(char_width);
            if next > 0 {
                // Wide char straddles column 0; leave blank space instead of half-glyph.
                if active_clip.contains(0, row) {
                    self.buffer
                        .write_str(0, row, " ", None, None, Some(active_clip));
                }
                cursor = next;
                rest_start = byte_idx + ch.len_utf8();
                break;
            }
            cursor = next;
        }

        if cursor >= 0 && rest_start < line.len() {
            if let Ok(col) = usize::try_from(cursor) {
                self.buffer
                    .write_str(col, row, &line[rest_start..], fg, None, Some(active_clip));
            }
        }
    }
}

impl Renderer for TerminalRenderer {
    fn render(&mut self, scene: &RenderScene) {
        self.buffer.clear();
        self.diagnostics.clear();

        if !scene.transforms.is_empty() && self.diagnostic_mode {
            self.diagnostics.push(format!(
                "TerminalRenderer does not support Transform ({} transform op(s) ignored)",
                scene.transforms.len()
            ));
        }

        let initial_clip =
            (self.buffer.width() > 0 && self.buffer.height() > 0).then(|| self.buffer.bounds());
        let mut clip_stack = vec![initial_clip];

        for call in &scene.draw_calls {
            let active_clip = clip_stack.last().copied().flatten();
            match call {
                DrawCall::PushClip(clip) => {
                    if clip.corner_radius.is_finite()
                        && clip.corner_radius > 0.0
                        && self.diagnostic_mode
                    {
                        self.diagnostics.push(format!(
                            "clip corner_radius ({}) degraded to rectangular clip in TerminalRenderer",
                            clip.corner_radius
                        ));
                    }
                    let next_clip = active_clip.and_then(|current| {
                        LogicalRect::from_rect(clip.rect)
                            .and_then(|logical| logical.intersect_cell_rect(current))
                    });
                    clip_stack.push(next_clip);
                }
                DrawCall::PopClip => {
                    if clip_stack.len() > 1 {
                        clip_stack.pop();
                    }
                }
                DrawCall::Rectangle {
                    rect,
                    color,
                    corner_radius,
                    border,
                } => {
                    if corner_radius.is_finite() && *corner_radius > 0.0 && self.diagnostic_mode {
                        self.diagnostics.push(format!(
                            "TerminalRenderer degraded corner_radius ({corner_radius}) to square corners"
                        ));
                    }
                    if let Some(clip) = active_clip {
                        self.render_rectangle(*rect, *color, *border, clip);
                    }
                }
                DrawCall::Text {
                    position,
                    text,
                    color,
                    ..
                } => {
                    if let Some(clip) = active_clip {
                        self.render_text(*position, text, *color, clip);
                    }
                }
                DrawCall::Image { image_id, .. } => {
                    if self.diagnostic_mode {
                        self.diagnostics.push(format!(
                            "TerminalRenderer does not support Image (image_id={}) and ignored it",
                            image_id.0
                        ));
                    }
                }
                DrawCall::Path { path, .. } => {
                    if self.diagnostic_mode {
                        self.diagnostics.push(format!(
                            "TerminalRenderer does not support Path ({} op(s)) and ignored it",
                            path.len()
                        ));
                    }
                }
            }
        }
    }

    fn name(&self) -> &'static str {
        "TerminalRenderer"
    }

    fn supports(&self, feature: &str) -> bool {
        match feature {
            "text" | "container" | "flex_layout" | "stack_layout" | "clip" | "color_16"
            | "keyboard" | "mouse" | "scroll" => true,
            "color_256" => matches!(
                self.color_mode,
                TerminalColorMode::Ansi256 | TerminalColorMode::TrueColor
            ),
            "truecolor" => self.color_mode == TerminalColorMode::TrueColor,
            _ => false,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct LogicalRect {
    left: i64,
    top: i64,
    right: i64,
    bottom: i64,
}

impl LogicalRect {
    fn from_rect(rect: Rect<f32>) -> Option<Self> {
        let right_f = rect.x + rect.width;
        let bottom_f = rect.y + rect.height;
        if !rect.x.is_finite()
            || !rect.y.is_finite()
            || !rect.width.is_finite()
            || !rect.height.is_finite()
            || !right_f.is_finite()
            || !bottom_f.is_finite()
            || rect.width <= 0.0
            || rect.height <= 0.0
        {
            return None;
        }
        let left = rect.x.floor() as i64;
        let top = rect.y.floor() as i64;
        let right = right_f.floor() as i64;
        let bottom = bottom_f.floor() as i64;
        if left < right && top < bottom {
            Some(Self {
                left,
                top,
                right,
                bottom,
            })
        } else {
            None
        }
    }

    fn intersect_cell_rect(self, clip: CellRect) -> Option<CellRect> {
        let clip_left = i64::try_from(clip.x).ok()?;
        let clip_top = i64::try_from(clip.y).ok()?;
        let clip_right = i64::try_from(clip.right()).ok()?;
        let clip_bottom = i64::try_from(clip.bottom()).ok()?;

        let left = self.left.max(clip_left);
        let top = self.top.max(clip_top);
        let right = self.right.min(clip_right);
        let bottom = self.bottom.min(clip_bottom);

        if left < right && top < bottom {
            Some(CellRect::new(
                left as usize,
                top as usize,
                (right - left) as usize,
                (bottom - top) as usize,
            ))
        } else {
            None
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct BorderGlyphs {
    top_left: char,
    top_right: char,
    bottom_left: char,
    bottom_right: char,
    horizontal: char,
    vertical: char,
}

impl BorderGlyphs {
    const fn for_style(style: BorderStyle) -> Self {
        match style {
            BorderStyle::Solid => Self {
                top_left: '┌',
                top_right: '┐',
                bottom_left: '└',
                bottom_right: '┘',
                horizontal: '─',
                vertical: '│',
            },
            BorderStyle::Dashed => Self {
                top_left: '┌',
                top_right: '┐',
                bottom_left: '└',
                bottom_right: '┘',
                horizontal: '┄',
                vertical: '┆',
            },
            BorderStyle::Dotted => Self {
                top_left: '┌',
                top_right: '┐',
                bottom_left: '└',
                bottom_right: '┘',
                horizontal: '┈',
                vertical: '┊',
            },
        }
    }
}
