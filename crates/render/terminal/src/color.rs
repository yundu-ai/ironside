//! Terminal color capability detection (16 / 256 / TrueColor), ANSI SGR style encoding,
//! DEC Mode 2026 synchronized output framing, and DECSCUSR hardware cursor shapes.

use std::fmt::Write as _;

use ironside_core::style::{CaretShape, Color, TextModifiers};

pub const ANSI_RESET: &str = "\x1b[0m";
/// DEC Mode 2026: Begin Synchronized Update (prevents mid-frame tearing on modern terminals).
pub const ANSI_BSU: &str = "\x1b[?2026h";
/// DEC Mode 2026: End Synchronized Update.
pub const ANSI_ESU: &str = "\x1b[?2026l";
/// DECSCUSR reset to terminal's default cursor style.
pub const ANSI_CURSOR_STYLE_RESET: &str = "\x1b[0 q";

/// Terminal color capability tier (ADR-005).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TerminalColorMode {
    /// Standard 16-color SGR codes (`30..=37, 90..=97` fg / `40..=47, 100..=107` bg).
    Ansi16,
    /// xterm 256-color palette (`38;5;{idx}` fg / `48;5;{idx}` bg).
    Ansi256,
    /// 24-bit RGB truecolor (`38;2;{r};{g};{b}` fg / `48;2;{r};{g};{b}` bg).
    TrueColor,
}

impl TerminalColorMode {
    /// Detects terminal color capability from the `COLORTERM` and `TERM` environment variables.
    pub fn detect_from_env() -> Self {
        let colorterm = std::env::var("COLORTERM").ok();
        let term = std::env::var("TERM").ok();
        Self::detect_from_vars(colorterm.as_deref(), term.as_deref())
    }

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

pub fn encode_fg(color: Color, mode: TerminalColorMode) -> String {
    encode_sgr(color, mode, false)
}

pub fn encode_bg(color: Color, mode: TerminalColorMode) -> String {
    encode_sgr(color, mode, true)
}

/// Encodes non-empty [`TextModifiers`] as an ANSI SGR sequence (empty string when none active).
pub fn encode_modifiers(modifiers: TextModifiers) -> String {
    if modifiers.is_empty() {
        return String::new();
    }
    let mut out = String::with_capacity(16);
    write_modifiers(&mut out, modifiers);
    out
}

/// Encodes a DECSCUSR escape sequence for a hardware terminal caret shape.
pub const fn encode_cursor_shape(shape: CaretShape) -> &'static str {
    match shape {
        CaretShape::Bar => "\x1b[5 q",
        CaretShape::Block => "\x1b[1 q",
        CaretShape::Underline => "\x1b[3 q",
    }
}

/// Writes minimal ANSI SGR transitions from `(active_fg, active_bg, active_mods)` to target style.
#[allow(clippy::too_many_arguments)]
pub(crate) fn write_sgr_transition(
    out: &mut String,
    active_fg: &mut Option<Color>,
    active_bg: &mut Option<Color>,
    active_mods: &mut TextModifiers,
    target_fg: Option<Color>,
    target_bg: Option<Color>,
    target_mods: TextModifiers,
    mode: TerminalColorMode,
) {
    if target_fg == *active_fg && target_bg == *active_bg && target_mods == *active_mods {
        return;
    }

    // Returning to completely unstyled default is always shortest with `\x1b[0m` (4 bytes).
    if target_fg.is_none() && target_bg.is_none() && target_mods.is_empty() {
        out.push_str(ANSI_RESET);
        *active_fg = None;
        *active_bg = None;
        *active_mods = TextModifiers::NONE;
        return;
    }

    // Emit granular SGR off-codes + newly enabled modifier codes in a single CSI sequence so
    // surviving colors/attributes are not unnecessarily reset and re-transmitted.
    let mut codes = [""; 13];
    let mut count = 0usize;
    let mut push_code = |code: &'static str| {
        codes[count] = code;
        count += 1;
    };

    // SGR 22 turns off both bold (1) and dim (2); clear both so a surviving partner is re-enabled.
    if (active_mods.bold && !target_mods.bold) || (active_mods.dim && !target_mods.dim) {
        push_code("22");
        active_mods.bold = false;
        active_mods.dim = false;
    }
    if active_mods.italic && !target_mods.italic {
        push_code("23");
        active_mods.italic = false;
    }
    if active_mods.underline && !target_mods.underline {
        push_code("24");
        active_mods.underline = false;
    }
    if active_mods.reverse && !target_mods.reverse {
        push_code("27");
        active_mods.reverse = false;
    }
    if active_mods.strikethrough && !target_mods.strikethrough {
        push_code("29");
        active_mods.strikethrough = false;
    }
    if active_fg.is_some() && target_fg.is_none() {
        push_code("39");
        *active_fg = None;
    }
    if active_bg.is_some() && target_bg.is_none() {
        push_code("49");
        *active_bg = None;
    }

    if target_mods.bold && !active_mods.bold {
        push_code("1");
    }
    if target_mods.dim && !active_mods.dim {
        push_code("2");
    }
    if target_mods.italic && !active_mods.italic {
        push_code("3");
    }
    if target_mods.underline && !active_mods.underline {
        push_code("4");
    }
    if target_mods.reverse && !active_mods.reverse {
        push_code("7");
    }
    if target_mods.strikethrough && !active_mods.strikethrough {
        push_code("9");
    }
    *active_mods = target_mods;

    if count > 0 {
        out.push_str("\x1b[");
        for (idx, code) in codes[..count].iter().enumerate() {
            if idx > 0 {
                out.push(';');
            }
            out.push_str(code);
        }
        out.push('m');
    }

    if target_fg != *active_fg {
        if let Some(fg) = target_fg {
            write_sgr_color(out, fg, mode, false);
        }
        *active_fg = target_fg;
    }
    if target_bg != *active_bg {
        if let Some(bg) = target_bg {
            write_sgr_color(out, bg, mode, true);
        }
        *active_bg = target_bg;
    }
}

fn write_modifiers(out: &mut String, modifiers: TextModifiers) {
    if modifiers.is_empty() {
        return;
    }
    out.push_str("\x1b[");
    let mut first = true;
    for (flag, code) in [
        (modifiers.bold, "1"),
        (modifiers.dim, "2"),
        (modifiers.italic, "3"),
        (modifiers.underline, "4"),
        (modifiers.reverse, "7"),
        (modifiers.strikethrough, "9"),
    ] {
        if flag {
            if !first {
                out.push(';');
            }
            out.push_str(code);
            first = false;
        }
    }
    out.push('m');
}

fn encode_sgr(color: Color, mode: TerminalColorMode, bg: bool) -> String {
    let mut out = String::with_capacity(20);
    write_sgr_color(&mut out, color, mode, bg);
    out
}

fn write_sgr_color(out: &mut String, color: Color, mode: TerminalColorMode, bg: bool) {
    let prefix = if bg { 48 } else { 38 };
    match mode {
        TerminalColorMode::TrueColor => {
            let _ = write!(out, "\x1b[{prefix};2;{};{};{}m", color.r, color.g, color.b);
        }
        TerminalColorMode::Ansi256 => {
            let idx = rgb_to_ansi256(color.r, color.g, color.b);
            let _ = write!(out, "\x1b[{prefix};5;{idx}m");
        }
        TerminalColorMode::Ansi16 => {
            // ANSI 16 background SGR codes are always fg + 10 (40..=47, 100..=107).
            let code = rgb_to_ansi16_fg(color.r, color.g, color.b) + if bg { 10 } else { 0 };
            let _ = write!(out, "\x1b[{code}m");
        }
    }
}

// xterm 6x6x6 color cube channel levels (indices 16..=231).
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

// Standard (30..=37) and bright (90..=97) ANSI 16 palette entries: (fg_sgr_code, r, g, b).
const ANSI16_PALETTE: [(u8, u8, u8, u8); 16] = [
    (30, 0, 0, 0),
    (31, 128, 0, 0),
    (32, 0, 128, 0),
    (33, 128, 128, 0),
    (34, 0, 0, 128),
    (35, 128, 0, 128),
    (36, 0, 128, 128),
    (37, 192, 192, 192),
    (90, 128, 128, 128),
    (91, 255, 0, 0),
    (92, 0, 255, 0),
    (93, 255, 255, 0),
    (94, 0, 0, 255),
    (95, 255, 0, 255),
    (96, 0, 255, 255),
    (97, 255, 255, 255),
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
    fn encode_modifiers_and_cursor_shapes() {
        assert_eq!(encode_modifiers(TextModifiers::NONE), "");
        assert_eq!(encode_modifiers(TextModifiers::BOLD), "\x1b[1m");
        assert_eq!(
            encode_modifiers(
                TextModifiers::BOLD
                    .union(TextModifiers::ITALIC)
                    .union(TextModifiers::UNDERLINE)
            ),
            "\x1b[1;3;4m"
        );
        assert_eq!(
            encode_modifiers(
                TextModifiers::DIM
                    .union(TextModifiers::REVERSE)
                    .union(TextModifiers::STRIKETHROUGH)
            ),
            "\x1b[2;7;9m"
        );
        assert_eq!(encode_cursor_shape(CaretShape::Bar), "\x1b[5 q");
        assert_eq!(encode_cursor_shape(CaretShape::Block), "\x1b[1 q");
        assert_eq!(encode_cursor_shape(CaretShape::Underline), "\x1b[3 q");
    }

    #[test]
    fn encode_ansi256_grayscale_and_color_cube() {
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
