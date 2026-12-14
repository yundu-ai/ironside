//! 终端三档颜色模式（16 色 / 256 色 / TrueColor）探测与 ANSI SGR 转义码编码。

use ironside_core::style::Color;

/// ANSI 样式复位序列。
pub const ANSI_RESET: &str = "\x1b[0m";

/// 终端色彩能力档位（ADR-005）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalColorMode {
    /// 标准 16 色（`30..=37, 90..=97` / `40..=47, 100..=107`）。
    Ansi16,
    /// xterm 256 色扩展色板（`38;5;{idx}` / `48;5;{idx}`）。
    Ansi256,
    /// 24-bit RGB 真彩色（`38;2;{r};{g};{b}` / `48;2;{r};{g};{b}`）。
    TrueColor,
}

impl TerminalColorMode {
    /// 读取进程环境变量 `COLORTERM` 与 `TERM` 自动探测终端色彩能力。
    pub fn detect_from_env() -> Self {
        let colorterm = std::env::var("COLORTERM").ok();
        let term = std::env::var("TERM").ok();
        Self::detect_from_vars(colorterm.as_deref(), term.as_deref())
    }

    /// 基于给定的 `COLORTERM` / `TERM` 字符串纯函数探测终端色彩能力。
    pub fn detect_from_vars(colorterm: Option<&str>, term: Option<&str>) -> Self {
        if let Some(ct) = colorterm {
            let lower = ct.to_ascii_lowercase();
            if lower.contains("truecolor") || lower.contains("24bit") {
                return Self::TrueColor;
            }
        }

        if let Some(t) = term {
            let lower = t.to_ascii_lowercase();
            if lower.contains("256color") {
                return Self::Ansi256;
            }
        }

        Self::Ansi16
    }
}

/// 将颜色编码为目标模式的前景色 ANSI SGR 转义序列。
pub fn encode_fg(color: Color, mode: TerminalColorMode) -> String {
    match mode {
        TerminalColorMode::TrueColor => {
            format!("\x1b[38;2;{};{};{}m", color.r, color.g, color.b)
        }
        TerminalColorMode::Ansi256 => {
            let idx = rgb_to_ansi256(color.r, color.g, color.b);
            format!("\x1b[38;5;{idx}m")
        }
        TerminalColorMode::Ansi16 => {
            let code = rgb_to_ansi16_fg(color.r, color.g, color.b);
            format!("\x1b[{code}m")
        }
    }
}

/// 将颜色编码为目标模式的背景色 ANSI SGR 转义序列。
pub fn encode_bg(color: Color, mode: TerminalColorMode) -> String {
    match mode {
        TerminalColorMode::TrueColor => {
            format!("\x1b[48;2;{};{};{}m", color.r, color.g, color.b)
        }
        TerminalColorMode::Ansi256 => {
            let idx = rgb_to_ansi256(color.r, color.g, color.b);
            format!("\x1b[48;5;{idx}m")
        }
        TerminalColorMode::Ansi16 => {
            // ANSI 16 background SGR codes are always fg + 10 (40..=47, 100..=107).
            let code = rgb_to_ansi16_fg(color.r, color.g, color.b) + 10;
            format!("\x1b[{code}m")
        }
    }
}

/// xterm 6×6×6 color cube channel levels.
const ANSI256_CUBE_LEVELS: [u8; 6] = [0, 95, 135, 175, 215, 255];

fn rgb_to_ansi256(r: u8, g: u8, b: u8) -> u8 {
    let ri = nearest_cube_index(r);
    let gi = nearest_cube_index(g);
    let bi = nearest_cube_index(b);
    let cube_idx = 16 + 36 * ri + 6 * gi + bi;
    let cube_dist = color_dist_sq(
        (r, g, b),
        (
            ANSI256_CUBE_LEVELS[ri as usize],
            ANSI256_CUBE_LEVELS[gi as usize],
            ANSI256_CUBE_LEVELS[bi as usize],
        ),
    );

    let avg = (u16::from(r) + u16::from(g) + u16::from(b)) / 3;
    let gray_step = ((i32::from(avg) - 8 + 5).max(0) / 10).min(23) as u8;
    let gray_level = 8 + 10 * gray_step;
    let gray_dist = color_dist_sq((r, g, b), (gray_level, gray_level, gray_level));

    if gray_dist < cube_dist {
        232 + gray_step
    } else {
        cube_idx
    }
}

fn color_dist_sq(a: (u8, u8, u8), b: (u8, u8, u8)) -> i32 {
    let dr = i32::from(a.0) - i32::from(b.0);
    let dg = i32::from(a.1) - i32::from(b.1);
    let db = i32::from(a.2) - i32::from(b.2);
    dr * dr + dg * dg + db * db
}

fn nearest_cube_index(value: u8) -> u8 {
    let mut best_idx = 0u8;
    let mut best_dist = u16::MAX;
    for (idx, &level) in ANSI256_CUBE_LEVELS.iter().enumerate() {
        let dist = u16::from(value.abs_diff(level));
        if dist < best_dist {
            best_dist = dist;
            best_idx = idx as u8;
        }
    }
    best_idx
}

/// Standard and bright ANSI 16 palette: `(fg_sgr_code, r, g, b)`.
const ANSI16_PALETTE: [(u8, u8, u8, u8); 16] = [
    (30, 0, 0, 0),       // Black
    (31, 128, 0, 0),     // Red
    (32, 0, 128, 0),     // Green
    (33, 128, 128, 0),   // Yellow
    (34, 0, 0, 128),     // Blue
    (35, 128, 0, 128),   // Magenta
    (36, 0, 128, 128),   // Cyan
    (37, 192, 192, 192), // White (light gray)
    (90, 128, 128, 128), // Bright Black (dark gray)
    (91, 255, 0, 0),     // Bright Red
    (92, 0, 255, 0),     // Bright Green
    (93, 255, 255, 0),   // Bright Yellow
    (94, 0, 0, 255),     // Bright Blue
    (95, 255, 0, 255),   // Bright Magenta
    (96, 0, 255, 255),   // Bright Cyan
    (97, 255, 255, 255), // Bright White
];

fn rgb_to_ansi16_fg(r: u8, g: u8, b: u8) -> u8 {
    let mut best_code = 30u8;
    let mut best_dist = u32::MAX;
    for &(code, pr, pg, pb) in &ANSI16_PALETTE {
        let dr = i32::from(r) - i32::from(pr);
        let dg = i32::from(g) - i32::from(pg);
        let db = i32::from(b) - i32::from(pb);
        let dist = (dr * dr + dg * dg + db * db) as u32;
        if dist < best_dist {
            best_dist = dist;
            best_code = code;
        }
    }
    best_code
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_from_vars_selects_expected_color_mode() {
        assert_eq!(
            TerminalColorMode::detect_from_vars(Some("truecolor"), None),
            TerminalColorMode::TrueColor
        );
        assert_eq!(
            TerminalColorMode::detect_from_vars(Some("24bit"), Some("xterm")),
            TerminalColorMode::TrueColor
        );
        assert_eq!(
            TerminalColorMode::detect_from_vars(Some("TrueColor"), Some("xterm-256color")),
            TerminalColorMode::TrueColor
        );
        assert_eq!(
            TerminalColorMode::detect_from_vars(Some("24BIT"), None),
            TerminalColorMode::TrueColor
        );
        assert_eq!(
            TerminalColorMode::detect_from_vars(None, Some("xterm-256color")),
            TerminalColorMode::Ansi256
        );
        assert_eq!(
            TerminalColorMode::detect_from_vars(Some(""), Some("tmux-256color")),
            TerminalColorMode::Ansi256
        );
        assert_eq!(
            TerminalColorMode::detect_from_vars(None, Some("xterm")),
            TerminalColorMode::Ansi16
        );
        assert_eq!(
            TerminalColorMode::detect_from_vars(None, None),
            TerminalColorMode::Ansi16
        );

        // Smoke check that reading ambient process env does not panic.
        let _ = TerminalColorMode::detect_from_env();
    }

    #[test]
    fn encode_truecolor_fg_and_bg() {
        let c = Color::rgb(12, 180, 245);
        assert_eq!(
            encode_fg(c, TerminalColorMode::TrueColor),
            "\x1b[38;2;12;180;245m"
        );
        assert_eq!(
            encode_bg(c, TerminalColorMode::TrueColor),
            "\x1b[48;2;12;180;245m"
        );
        assert_eq!(ANSI_RESET, "\x1b[0m");
    }

    #[test]
    fn encode_ansi256_grayscale_and_color_cube() {
        // Grayscale extremes & ramp
        assert_eq!(
            encode_fg(Color::black(), TerminalColorMode::Ansi256),
            "\x1b[38;5;16m"
        );
        assert_eq!(
            encode_bg(Color::white(), TerminalColorMode::Ansi256),
            "\x1b[48;5;231m"
        );
        assert_eq!(
            encode_fg(Color::rgb(8, 8, 8), TerminalColorMode::Ansi256),
            "\x1b[38;5;232m"
        );
        assert_eq!(
            encode_fg(Color::rgb(128, 128, 128), TerminalColorMode::Ansi256),
            "\x1b[38;5;244m"
        );
        assert_eq!(
            encode_bg(Color::rgb(238, 238, 238), TerminalColorMode::Ansi256),
            "\x1b[48;5;255m"
        );

        // 6x6x6 color cube primaries & interior point
        assert_eq!(
            encode_fg(Color::rgb(255, 0, 0), TerminalColorMode::Ansi256),
            "\x1b[38;5;196m"
        );
        assert_eq!(
            encode_bg(Color::rgb(0, 255, 0), TerminalColorMode::Ansi256),
            "\x1b[48;5;46m"
        );
        assert_eq!(
            encode_fg(Color::rgb(0, 0, 255), TerminalColorMode::Ansi256),
            "\x1b[38;5;21m"
        );
        assert_eq!(
            encode_fg(Color::rgb(95, 135, 175), TerminalColorMode::Ansi256),
            "\x1b[38;5;67m"
        );
    }

    #[test]
    fn encode_ansi16_standard_and_bright_colors() {
        assert_eq!(
            encode_fg(Color::black(), TerminalColorMode::Ansi16),
            "\x1b[30m"
        );
        assert_eq!(
            encode_bg(Color::black(), TerminalColorMode::Ansi16),
            "\x1b[40m"
        );
        assert_eq!(
            encode_fg(Color::rgb(128, 0, 0), TerminalColorMode::Ansi16),
            "\x1b[31m"
        );
        assert_eq!(
            encode_bg(Color::rgb(128, 0, 0), TerminalColorMode::Ansi16),
            "\x1b[41m"
        );
        assert_eq!(
            encode_fg(Color::rgb(245, 20, 15), TerminalColorMode::Ansi16),
            "\x1b[91m"
        );
        assert_eq!(
            encode_bg(Color::rgb(245, 20, 15), TerminalColorMode::Ansi16),
            "\x1b[101m"
        );
        assert_eq!(
            encode_fg(Color::rgb(128, 128, 128), TerminalColorMode::Ansi16),
            "\x1b[90m"
        );
        assert_eq!(
            encode_fg(Color::rgb(192, 192, 192), TerminalColorMode::Ansi16),
            "\x1b[37m"
        );
        assert_eq!(
            encode_fg(Color::white(), TerminalColorMode::Ansi16),
            "\x1b[97m"
        );
        assert_eq!(
            encode_bg(Color::white(), TerminalColorMode::Ansi16),
            "\x1b[107m"
        );
    }
}
