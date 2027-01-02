//! UTF-16 offset conversion and range-replacement helpers for [`TextEditor`] and
//! [`TextEditorModel`] (ADR-0050).

use super::editor::{CoalesceOp, TextEditor};
use super::model::TextEditorModel;

/// Converts a UTF-16 code-unit offset within `text` into a valid UTF-8 byte offset.
///
/// Offsets past the end clamp to `text.len()`, and offsets landing in the middle of a surrogate
/// pair snap cleanly to the start of that scalar value.
pub fn utf16_offset_to_byte_offset(text: &str, utf16_offset: usize) -> usize {
    if utf16_offset == 0 {
        return 0;
    }
    let mut consumed_u16 = 0usize;
    for (byte_idx, ch) in text.char_indices() {
        let ch_u16 = ch.len_utf16();
        if consumed_u16 + ch_u16 > utf16_offset {
            return byte_idx;
        }
        consumed_u16 += ch_u16;
        if consumed_u16 == utf16_offset {
            return byte_idx + ch.len_utf8();
        }
    }
    text.len()
}

/// Converts a UTF-8 byte offset within `text` (clamped to a char boundary) into a UTF-16
/// code-unit offset.
pub fn byte_offset_to_utf16_offset(text: &str, mut byte_offset: usize) -> usize {
    byte_offset = byte_offset.min(text.len());
    while byte_offset > 0 && !text.is_char_boundary(byte_offset) {
        byte_offset -= 1;
    }
    text[..byte_offset].encode_utf16().count()
}

impl TextEditor {
    /// Replaces the exact UTF-8 byte range `byte_start..byte_end` with `replacement` as a single
    /// undoable edit, preserving text on both sides regardless of the prior caret location.
    pub fn replace_byte_range(&mut self, byte_start: usize, byte_end: usize, replacement: &str) {
        let a = self.clamp_boundary(byte_start);
        let b = self.clamp_boundary(byte_end);
        let (start, end) = if a <= b { (a, b) } else { (b, a) };

        self.clear_preedit();
        self.push_undo();
        self.text.replace_range(start..end, replacement);
        self.cursor_position = start + replacement.len();
        self.collapse_selection();
        self.last_op = CoalesceOp::None;
    }

    /// Replaces the exact UTF-16 code-unit range `start_utf16..end_utf16` with `replacement`,
    /// preserving text on both sides regardless of the prior caret location.
    pub fn replace_utf16_range(&mut self, start_utf16: usize, end_utf16: usize, replacement: &str) {
        let (u0, u1) = if start_utf16 <= end_utf16 {
            (start_utf16, end_utf16)
        } else {
            (end_utf16, start_utf16)
        };
        let b0 = utf16_offset_to_byte_offset(&self.text, u0);
        let b1 = utf16_offset_to_byte_offset(&self.text, u1);
        self.replace_byte_range(b0, b1, replacement);
    }

    /// Sets the active selection from UTF-16 code-unit offsets and moves the caret to `end_utf16`.
    pub fn set_selection_utf16_range(&mut self, start_utf16: usize, end_utf16: usize) {
        let (u0, u1) = if start_utf16 <= end_utf16 {
            (start_utf16, end_utf16)
        } else {
            (end_utf16, start_utf16)
        };
        let b0 = utf16_offset_to_byte_offset(&self.text, u0);
        let b1 = utf16_offset_to_byte_offset(&self.text, u1);
        self.selection_start = b0;
        self.selection_end = b1;
        self.cursor_position = b1;
        self.last_op = CoalesceOp::None;
    }
}

impl TextEditorModel {
    /// Replaces a UTF-16 range as an atomic undoable edit.
    pub fn replace_utf16_range(&mut self, start_utf16: usize, end_utf16: usize, replacement: &str) {
        self.checkpoint();
        self.editor_mut()
            .replace_utf16_range(start_utf16, end_utf16, replacement);
    }
}
