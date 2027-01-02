//! X11 coordinate clamping and keysym/UTF-8 editing helpers.

use ironside_core::geometry::Rect;

pub(super) fn sanitize_scale(scale_factor: f32) -> f32 {
    if scale_factor.is_finite() && scale_factor > 0.0 {
        scale_factor
    } else {
        1.0
    }
}

/// Converts a logical rectangle into X11 physical coordinates, clamping width and height to `>= 1`
/// so the X server never rejects `CreateWindow` / `ConfigureWindow` with `BadValue`.
pub fn logical_to_x11_rect(rect: Rect<f32>, scale_factor: f32) -> (i16, i16, u16, u16) {
    let scale = f64::from(sanitize_scale(scale_factor));
    let coord = |v: f32| -> i16 {
        if !v.is_finite() {
            return 0;
        }
        (f64::from(v) * scale)
            .round()
            .clamp(f64::from(i16::MIN), f64::from(i16::MAX)) as i16
    };
    let extent = |v: f32| -> u16 {
        if !v.is_finite() {
            return 1;
        }
        (f64::from(v) * scale)
            .round()
            .clamp(1.0, f64::from(u16::MAX)) as u16
    };
    (
        coord(rect.x),
        coord(rect.y),
        extent(rect.width),
        extent(rect.height),
    )
}

/// Normalized keyboard editing and navigation operations handled by X11 child-window controls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum X11KeyInput {
    Text(String),
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Return,
    Home,
    End,
}

/// Maps an X11 keysym into an [`X11KeyInput`] editing/navigation operation.
pub fn map_keysym_to_input(keysym: u32) -> Option<X11KeyInput> {
    match keysym {
        0xff08 => Some(X11KeyInput::Backspace),
        0xffff => Some(X11KeyInput::Delete),
        0xff51 => Some(X11KeyInput::Left),
        0xff52 => Some(X11KeyInput::Up),
        0xff53 => Some(X11KeyInput::Right),
        0xff54 => Some(X11KeyInput::Down),
        0xff0d | 0xff8d => Some(X11KeyInput::Return),
        0xff50 => Some(X11KeyInput::Home),
        0xff57 => Some(X11KeyInput::End),
        0x0020..=0x007e | 0x00a0..=0x00ff => {
            char::from_u32(keysym).map(|ch| X11KeyInput::Text(ch.to_string()))
        }
        0x0100_0000..=0x0110_ffff => {
            let scalar = keysym - 0x0100_0000;
            char::from_u32(scalar)
                .filter(|ch| !ch.is_control())
                .map(|ch| X11KeyInput::Text(ch.to_string()))
        }
        _ => None,
    }
}

fn clamp_char_boundary(text: &str, idx: usize) -> usize {
    let mut pos = idx.min(text.len());
    while pos > 0 && !text.is_char_boundary(pos) {
        pos -= 1;
    }
    pos
}

/// Applies an [`X11KeyInput`] to a UTF-8 buffer and byte-offset caret, returning whether text changed.
pub fn apply_key_input(text: &mut String, caret: &mut usize, input: &X11KeyInput) -> bool {
    *caret = clamp_char_boundary(text, *caret);
    match input {
        X11KeyInput::Text(fragment) => {
            let clean: String = fragment.chars().filter(|ch| !ch.is_control()).collect();
            if clean.is_empty() {
                return false;
            }
            text.insert_str(*caret, &clean);
            *caret += clean.len();
            true
        }
        X11KeyInput::Backspace => {
            if *caret == 0 {
                return false;
            }
            let prev = text[..*caret]
                .char_indices()
                .next_back()
                .map(|(idx, _)| idx)
                .unwrap_or(0);
            text.replace_range(prev..*caret, "");
            *caret = prev;
            true
        }
        X11KeyInput::Delete => {
            if *caret >= text.len() {
                return false;
            }
            let next_len = text[*caret..]
                .chars()
                .next()
                .map(char::len_utf8)
                .unwrap_or(0);
            if next_len == 0 {
                return false;
            }
            text.replace_range(*caret..(*caret + next_len), "");
            true
        }
        X11KeyInput::Left => {
            if *caret > 0 {
                *caret = text[..*caret]
                    .char_indices()
                    .next_back()
                    .map(|(idx, _)| idx)
                    .unwrap_or(0);
            }
            false
        }
        X11KeyInput::Right => {
            if *caret < text.len()
                && let Some(ch) = text[*caret..].chars().next()
            {
                *caret += ch.len_utf8();
            }
            false
        }
        X11KeyInput::Home => {
            *caret = 0;
            false
        }
        X11KeyInput::End => {
            *caret = text.len();
            false
        }
        X11KeyInput::Up | X11KeyInput::Down | X11KeyInput::Return => false,
    }
}

/// Encodes UTF-8 display text into X11 `Char2b` big-endian `(byte1, byte2)` codepoint pairs for
/// `image_text16`, preserving all BMP Unicode characters (ASCII, Latin accents, CJK, symbols).
///
/// Control characters are omitted and non-BMP astral scalars (> `U+FFFF`) map to `U+FFFD`
/// (`[0xFF, 0xFD]`) while the full UTF-8 string remains intact in the editing buffer.
pub fn encode_x11_char2b_pairs(text: &str) -> Vec<[u8; 2]> {
    text.chars()
        .filter(|ch| !ch.is_control())
        .take(200)
        .map(|ch| {
            let cp = u32::from(ch);
            if cp <= 0xFFFF {
                [(cp >> 8) as u8, (cp & 0xff) as u8]
            } else {
                [0xFF, 0xFD]
            }
        })
        .collect()
}
