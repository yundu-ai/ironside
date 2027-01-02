//! Pure cross-platform modifier and virtual-key/keycode/keysym mappers for global hotkeys.

use crate::Modifiers;

/// Win32 `MOD_*` flag values exposed cross-platform for deterministic unit testing.
pub const WIN_MOD_ALT: u32 = 0x0001;
pub const WIN_MOD_CONTROL: u32 = 0x0002;
pub const WIN_MOD_SHIFT: u32 = 0x0004;
pub const WIN_MOD_WIN: u32 = 0x0008;
pub const WIN_MOD_NOREPEAT: u32 = 0x4000;

/// macOS Carbon `Events.h` modifier masks exposed cross-platform for unit testing.
pub const MACOS_CMD_KEY: u32 = 1 << 8;
pub const MACOS_SHIFT_KEY: u32 = 1 << 9;
pub const MACOS_OPTION_KEY: u32 = 1 << 11;
pub const MACOS_CONTROL_KEY: u32 = 1 << 12;

/// Linux X11 `ModMask` bit values exposed cross-platform for unit testing.
pub const X11_MOD_SHIFT: u16 = 1 << 0;
pub const X11_MOD_CONTROL: u16 = 1 << 2;
pub const X11_MOD_ALT: u16 = 1 << 3;
pub const X11_MOD_META: u16 = 1 << 6;

// macOS Carbon ANSI keycodes indexed by `(byte - b'A')`.
const MACOS_LETTER_KEYCODES: [u32; 26] = [
    0, 11, 8, 2, 14, 3, 5, 4, 34, 38, 40, 37, 46, 45, 31, 35, 12, 15, 1, 17, 32, 9, 13, 7, 16, 6,
];

// macOS Carbon ANSI keycodes indexed by `(byte - b'0')`.
const MACOS_DIGIT_KEYCODES: [u32; 10] = [29, 18, 19, 20, 21, 23, 22, 26, 28, 25];

// macOS Carbon `kVK_F1..=kVK_F12` indexed by `(n - 1)`.
const MACOS_FKEY_KEYCODES: [u32; 12] = [122, 120, 99, 118, 96, 97, 98, 100, 101, 109, 103, 111];

pub(super) fn normalize_key(key: &str) -> Result<String, String> {
    let trimmed = key.trim();
    if trimmed.is_empty() {
        return Err("hotkey key cannot be empty".to_string());
    }
    Ok(trimmed.to_ascii_uppercase())
}

fn parse_function_key(normalized: &str) -> Option<u32> {
    let digits = normalized.strip_prefix('F')?;
    let num: u32 = digits.parse().ok()?;
    (1..=12).contains(&num).then_some(num)
}

/// Maps [`Modifiers`] to Win32 `RegisterHotKey` `MOD_*` flags (including `MOD_NOREPEAT`).
pub const fn map_windows_modifiers(modifiers: Modifiers) -> u32 {
    let mut flags = WIN_MOD_NOREPEAT;
    if modifiers.alt {
        flags |= WIN_MOD_ALT;
    }
    if modifiers.ctrl {
        flags |= WIN_MOD_CONTROL;
    }
    if modifiers.shift {
        flags |= WIN_MOD_SHIFT;
    }
    if modifiers.meta {
        flags |= WIN_MOD_WIN;
    }
    flags
}

/// Maps a key name (e.g. `"K"`, `"Space"`, `"F9"`, `"ArrowUp"`) to a Win32 `VK_*` virtual key.
pub fn map_windows_virtual_key(key: &str) -> Result<u32, String> {
    let norm = normalize_key(key)?;
    if let [b] = norm.as_bytes()
        && (b.is_ascii_uppercase() || b.is_ascii_digit())
    {
        return Ok(u32::from(*b));
    }
    if let Some(f) = parse_function_key(&norm) {
        return Ok(0x70 + (f - 1));
    }
    match norm.as_str() {
        "BACKSPACE" => Ok(0x08),
        "TAB" => Ok(0x09),
        "ENTER" | "RETURN" => Ok(0x0D),
        "ESCAPE" | "ESC" => Ok(0x1B),
        "SPACE" => Ok(0x20),
        "PAGEUP" => Ok(0x21),
        "PAGEDOWN" => Ok(0x22),
        "END" => Ok(0x23),
        "HOME" => Ok(0x24),
        "LEFT" | "ARROWLEFT" => Ok(0x25),
        "UP" | "ARROWUP" => Ok(0x26),
        "RIGHT" | "ARROWRIGHT" => Ok(0x27),
        "DOWN" | "ARROWDOWN" => Ok(0x28),
        "DELETE" | "DEL" => Ok(0x2E),
        _ => Err(format!("unsupported Windows virtual key `{key}`")),
    }
}

/// Maps [`Modifiers`] to macOS Carbon `RegisterEventHotKey` modifier flags.
pub const fn map_macos_modifiers(modifiers: Modifiers) -> u32 {
    let mut flags = 0u32;
    if modifiers.meta {
        flags |= MACOS_CMD_KEY;
    }
    if modifiers.shift {
        flags |= MACOS_SHIFT_KEY;
    }
    if modifiers.alt {
        flags |= MACOS_OPTION_KEY;
    }
    if modifiers.ctrl {
        flags |= MACOS_CONTROL_KEY;
    }
    flags
}

/// Maps a key name to its macOS ANSI Carbon virtual keycode (`kVK_*`).
pub fn map_macos_keycode(key: &str) -> Result<u32, String> {
    let norm = normalize_key(key)?;
    if let [b] = norm.as_bytes() {
        if b.is_ascii_uppercase() {
            return Ok(MACOS_LETTER_KEYCODES[usize::from(b - b'A')]);
        }
        if b.is_ascii_digit() {
            return Ok(MACOS_DIGIT_KEYCODES[usize::from(b - b'0')]);
        }
    }
    if let Some(f) = parse_function_key(&norm) {
        return Ok(MACOS_FKEY_KEYCODES[(f - 1) as usize]);
    }
    match norm.as_str() {
        "ENTER" | "RETURN" => Ok(36),
        "TAB" => Ok(48),
        "SPACE" => Ok(49),
        "BACKSPACE" => Ok(51),
        "ESCAPE" | "ESC" => Ok(53),
        "HOME" => Ok(115),
        "PAGEUP" => Ok(116),
        "DELETE" | "DEL" => Ok(117),
        "END" => Ok(119),
        "PAGEDOWN" => Ok(121),
        "LEFT" | "ARROWLEFT" => Ok(123),
        "RIGHT" | "ARROWRIGHT" => Ok(124),
        "DOWN" | "ARROWDOWN" => Ok(125),
        "UP" | "ARROWUP" => Ok(126),
        _ => Err(format!("unsupported macOS virtual keycode `{key}`")),
    }
}

/// Maps [`Modifiers`] to Linux X11 `ModMask` bits (`Shift`, `Control`, `Mod1`=Alt, `Mod4`=Meta).
pub const fn map_x11_modifiers(modifiers: Modifiers) -> u16 {
    let mut flags = 0u16;
    if modifiers.shift {
        flags |= X11_MOD_SHIFT;
    }
    if modifiers.ctrl {
        flags |= X11_MOD_CONTROL;
    }
    if modifiers.alt {
        flags |= X11_MOD_ALT;
    }
    if modifiers.meta {
        flags |= X11_MOD_META;
    }
    flags
}

/// Maps a key name to its X11 keysym value.
pub fn map_x11_keysym(key: &str) -> Result<u32, String> {
    let norm = normalize_key(key)?;
    if let [b] = norm.as_bytes() {
        if b.is_ascii_uppercase() {
            return Ok(u32::from(b.to_ascii_lowercase()));
        }
        if b.is_ascii_digit() {
            return Ok(u32::from(*b));
        }
    }
    if let Some(f) = parse_function_key(&norm) {
        return Ok(0xffbe + (f - 1));
    }
    match norm.as_str() {
        "SPACE" => Ok(0x0020),
        "BACKSPACE" => Ok(0xff08),
        "TAB" => Ok(0xff09),
        "ENTER" | "RETURN" => Ok(0xff0d),
        "ESCAPE" | "ESC" => Ok(0xff1b),
        "HOME" => Ok(0xff50),
        "LEFT" | "ARROWLEFT" => Ok(0xff51),
        "UP" | "ARROWUP" => Ok(0xff52),
        "RIGHT" | "ARROWRIGHT" => Ok(0xff53),
        "DOWN" | "ARROWDOWN" => Ok(0xff54),
        "PAGEUP" => Ok(0xff55),
        "PAGEDOWN" => Ok(0xff56),
        "END" => Ok(0xff57),
        "DELETE" | "DEL" => Ok(0xffff),
        _ => Err(format!("unsupported X11 keysym `{key}`")),
    }
}
