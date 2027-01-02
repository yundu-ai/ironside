//! UTF-8 and grapheme-safe editable text buffer with bounded undo coalescing and IME preedit.

use std::collections::VecDeque;

use super::boundaries::{
    byte_offset_for_char_col, next_grapheme_boundary, next_word_boundary, prev_grapheme_boundary,
    prev_word_boundary, word_range_at,
};

const MAX_UNDO_SNAPSHOTS: usize = 256;

#[derive(Debug, Clone, PartialEq, Eq)]
struct EditSnapshot {
    text: String,
    cursor_position: usize,
    selection_start: usize,
    selection_end: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CoalesceOp {
    None,
    Insert(usize),
    DeleteBackward(usize),
}

/// UTF-8 safe editable text buffer with selection, word/line navigation, bounded undo/redo,
/// mouse hit helpers, and IME preedit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEditor {
    pub text: String,
    pub selection_start: usize,
    pub selection_end: usize,
    pub cursor_position: usize,
    pub preedit: Option<String>,
    pub preedit_cursor: Option<(usize, usize)>,
    undo_stack: VecDeque<EditSnapshot>,
    redo_stack: Vec<EditSnapshot>,
    pub(super) last_op: CoalesceOp,
}

impl TextEditor {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            selection_start: 0,
            selection_end: 0,
            cursor_position: 0,
            preedit: None,
            preedit_cursor: None,
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
            last_op: CoalesceOp::None,
        }
    }

    pub fn with_text(text: impl Into<String>) -> Self {
        let text = text.into();
        let len = text.len();
        Self {
            text,
            selection_start: len,
            selection_end: len,
            cursor_position: len,
            preedit: None,
            preedit_cursor: None,
            undo_stack: VecDeque::new(),
            redo_stack: Vec::new(),
            last_op: CoalesceOp::None,
        }
    }

    /// Returns normalized `(start, end)` byte range of the active selection.
    pub fn selection_range(&self) -> (usize, usize) {
        let a = self.clamp_boundary(self.selection_start);
        let b = self.clamp_boundary(self.selection_end);
        if a <= b { (a, b) } else { (b, a) }
    }

    pub fn has_selection(&self) -> bool {
        let (start, end) = self.selection_range();
        start != end
    }

    pub fn selected_text(&self) -> Option<&str> {
        let (start, end) = self.selection_range();
        (start != end).then(|| &self.text[start..end])
    }

    pub fn select_all(&mut self) {
        self.selection_start = 0;
        self.selection_end = self.text.len();
        self.cursor_position = self.text.len();
        self.last_op = CoalesceOp::None;
    }

    /// Breaks undo coalescing so the next edit starts a fresh undo transaction without disturbing
    /// the current caret or selection range.
    pub fn break_undo_coalesce(&mut self) {
        self.last_op = CoalesceOp::None;
    }

    /// Moves the caret to `byte_index` (clamped to a valid UTF-8 boundary), optionally extending
    /// selection from the current anchor.
    pub fn set_cursor_at_byte(&mut self, byte_index: usize, extend_selection: bool) {
        self.last_op = CoalesceOp::None;
        self.move_cursor_to(byte_index, extend_selection);
    }

    /// Selects the word or token surrounding `byte_index` (e.g. on double-click).
    pub fn select_word_at_byte(&mut self, byte_index: usize) {
        let (start, end) = word_range_at(&self.text, byte_index);
        self.selection_start = start;
        self.selection_end = end;
        self.cursor_position = end;
        self.last_op = CoalesceOp::None;
    }

    /// Converts a Unicode scalar index into a UTF-8 byte offset within `self.text`.
    pub fn byte_index_for_char_index(&self, char_idx: usize) -> usize {
        self.text
            .char_indices()
            .nth(char_idx)
            .map_or(self.text.len(), |(b, _)| b)
    }

    pub fn insert(&mut self, incoming: &str) {
        if incoming.is_empty() {
            return;
        }
        let pos = self.clamp_boundary(self.cursor_position);
        let single_word_char = incoming.chars().count() == 1
            && incoming
                .chars()
                .next()
                .is_some_and(|c| !c.is_whitespace() && !c.is_control());
        let coalesce =
            !self.has_selection() && single_word_char && self.last_op == CoalesceOp::Insert(pos);
        if !coalesce {
            self.push_undo();
        } else {
            self.redo_stack.clear();
        }
        self.delete_selection_inner();
        let insert_pos = self.clamp_boundary(self.cursor_position);
        self.text.insert_str(insert_pos, incoming);
        self.cursor_position = insert_pos + incoming.len();
        self.collapse_selection();
        self.last_op = if single_word_char {
            CoalesceOp::Insert(self.cursor_position)
        } else {
            CoalesceOp::None
        };
    }

    /// Backward delete (Backspace): deletes selection if active, otherwise previous grapheme.
    pub fn delete(&mut self) {
        self.delete_backward();
    }

    pub fn delete_backward(&mut self) {
        if self.has_selection() {
            self.push_undo();
            self.delete_selection_inner();
            self.last_op = CoalesceOp::None;
            return;
        }
        let pos = self.clamp_boundary(self.cursor_position);
        if pos == 0 {
            return;
        }
        let prev = prev_grapheme_boundary(&self.text, pos);
        if self.last_op != CoalesceOp::DeleteBackward(pos) {
            self.push_undo();
        } else {
            self.redo_stack.clear();
        }
        self.text.replace_range(prev..pos, "");
        self.cursor_position = prev;
        self.collapse_selection();
        self.last_op = CoalesceOp::DeleteBackward(prev);
    }

    pub fn delete_forward(&mut self) {
        self.last_op = CoalesceOp::None;
        if self.has_selection() {
            self.push_undo();
            self.delete_selection_inner();
            return;
        }
        let pos = self.clamp_boundary(self.cursor_position);
        if pos >= self.text.len() {
            return;
        }
        let next = next_grapheme_boundary(&self.text, pos);
        self.push_undo();
        self.text.replace_range(pos..next, "");
        self.cursor_position = pos;
        self.collapse_selection();
    }

    pub fn delete_word_backward(&mut self) {
        self.last_op = CoalesceOp::None;
        if self.has_selection() {
            self.delete_backward();
            return;
        }
        let pos = self.clamp_boundary(self.cursor_position);
        let prev = prev_word_boundary(&self.text, pos);
        if prev == pos {
            return;
        }
        self.push_undo();
        self.text.replace_range(prev..pos, "");
        self.cursor_position = prev;
        self.collapse_selection();
    }

    pub fn delete_word_forward(&mut self) {
        self.last_op = CoalesceOp::None;
        if self.has_selection() {
            self.delete_forward();
            return;
        }
        let pos = self.clamp_boundary(self.cursor_position);
        let next = next_word_boundary(&self.text, pos);
        if next == pos {
            return;
        }
        self.push_undo();
        self.text.replace_range(pos..next, "");
        self.cursor_position = pos;
        self.collapse_selection();
    }

    pub fn move_left(&mut self, extend_selection: bool) {
        self.last_op = CoalesceOp::None;
        let pos = self.clamp_boundary(self.cursor_position);
        if !extend_selection && self.has_selection() {
            let (start, _) = self.selection_range();
            self.cursor_position = start;
            self.collapse_selection();
            return;
        }
        let target = prev_grapheme_boundary(&self.text, pos);
        self.move_cursor_to(target, extend_selection);
    }

    pub fn move_right(&mut self, extend_selection: bool) {
        self.last_op = CoalesceOp::None;
        let pos = self.clamp_boundary(self.cursor_position);
        if !extend_selection && self.has_selection() {
            let (_, end) = self.selection_range();
            self.cursor_position = end;
            self.collapse_selection();
            return;
        }
        let target = next_grapheme_boundary(&self.text, pos);
        self.move_cursor_to(target, extend_selection);
    }

    pub fn move_word_left(&mut self, extend_selection: bool) {
        self.last_op = CoalesceOp::None;
        let pos = self.clamp_boundary(self.cursor_position);
        let target = prev_word_boundary(&self.text, pos);
        self.move_cursor_to(target, extend_selection);
    }

    pub fn move_word_right(&mut self, extend_selection: bool) {
        self.last_op = CoalesceOp::None;
        let pos = self.clamp_boundary(self.cursor_position);
        let target = next_word_boundary(&self.text, pos);
        self.move_cursor_to(target, extend_selection);
    }

    pub fn move_line_start(&mut self, extend_selection: bool) {
        self.last_op = CoalesceOp::None;
        let pos = self.clamp_boundary(self.cursor_position);
        let line_start = self.text[..pos].rfind('\n').map_or(0, |i| i + 1);
        self.move_cursor_to(line_start, extend_selection);
    }

    pub fn move_line_end(&mut self, extend_selection: bool) {
        self.last_op = CoalesceOp::None;
        let pos = self.clamp_boundary(self.cursor_position);
        let line_end = self.text[pos..]
            .find('\n')
            .map_or(self.text.len(), |i| pos + i);
        self.move_cursor_to(line_end, extend_selection);
    }

    pub fn move_up(&mut self, extend_selection: bool) {
        self.last_op = CoalesceOp::None;
        let pos = self.clamp_boundary(self.cursor_position);
        let cur_line_start = self.text[..pos].rfind('\n').map_or(0, |i| i + 1);
        if cur_line_start == 0 {
            self.move_cursor_to(0, extend_selection);
            return;
        }
        let col_chars = self.text[cur_line_start..pos].chars().count();
        let prev_line_end = cur_line_start - 1;
        let prev_line_start = self.text[..prev_line_end].rfind('\n').map_or(0, |i| i + 1);
        let target =
            byte_offset_for_char_col(&self.text, prev_line_start, prev_line_end, col_chars);
        self.move_cursor_to(target, extend_selection);
    }

    pub fn move_down(&mut self, extend_selection: bool) {
        self.last_op = CoalesceOp::None;
        let pos = self.clamp_boundary(self.cursor_position);
        let cur_line_start = self.text[..pos].rfind('\n').map_or(0, |i| i + 1);
        let Some(rel_nl) = self.text[pos..].find('\n') else {
            self.move_cursor_to(self.text.len(), extend_selection);
            return;
        };
        let col_chars = self.text[cur_line_start..pos].chars().count();
        let next_line_start = pos + rel_nl + 1;
        let next_line_end = self.text[next_line_start..]
            .find('\n')
            .map_or(self.text.len(), |i| next_line_start + i);
        let target =
            byte_offset_for_char_col(&self.text, next_line_start, next_line_end, col_chars);
        self.move_cursor_to(target, extend_selection);
    }

    pub fn undo(&mut self) -> bool {
        self.last_op = CoalesceOp::None;
        let Some(prev) = self.undo_stack.pop_back() else {
            return false;
        };
        self.redo_stack.push(self.snapshot());
        self.restore(prev);
        true
    }

    pub fn redo(&mut self) -> bool {
        self.last_op = CoalesceOp::None;
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.push_undo_snapshot(self.snapshot());
        self.restore(next);
        true
    }

    pub fn set_preedit(&mut self, text: String, cursor: Option<(usize, usize)>) {
        if text.is_empty() {
            self.preedit = None;
            self.preedit_cursor = None;
        } else {
            let clamped = cursor.map(|(start, end)| {
                let clamp = |idx: usize| -> usize {
                    let mut i = idx.min(text.len());
                    while i > 0 && !text.is_char_boundary(i) {
                        i -= 1;
                    }
                    i
                };
                let s = clamp(start);
                let e = clamp(end).max(s);
                (s, e)
            });
            self.preedit = Some(text);
            self.preedit_cursor = clamped;
        }
    }

    pub fn clear_preedit(&mut self) {
        self.preedit = None;
        self.preedit_cursor = None;
    }

    pub fn commit_ime(&mut self, committed: &str) {
        self.clear_preedit();
        self.last_op = CoalesceOp::None;
        self.insert(committed);
    }

    /// Returns visible display string (masked with `'•'` in password mode, including active IME preedit).
    pub fn display_text(&self, password: bool) -> String {
        let mut out = if password {
            "•".repeat(self.text.chars().count())
        } else {
            self.text.clone()
        };
        if let Some(pre) = &self.preedit {
            let pos = if password {
                let char_idx = self.text[..self.clamp_boundary(self.cursor_position)]
                    .chars()
                    .count();
                char_idx * '•'.len_utf8()
            } else {
                self.clamp_boundary(self.cursor_position)
            };
            out.insert_str(pos.min(out.len()), pre);
        }
        out
    }

    /// Returns the current number of stored undo snapshots (bounded to `256`).
    pub fn undo_len(&self) -> usize {
        self.undo_stack.len()
    }

    fn move_cursor_to(&mut self, target: usize, extend_selection: bool) {
        let clamped = self.clamp_boundary(target);
        if extend_selection {
            self.selection_end = clamped;
            self.cursor_position = clamped;
        } else {
            self.cursor_position = clamped;
            self.collapse_selection();
        }
    }

    pub(super) fn collapse_selection(&mut self) {
        self.selection_start = self.cursor_position;
        self.selection_end = self.cursor_position;
    }

    fn delete_selection_inner(&mut self) {
        let (start, end) = self.selection_range();
        if start != end {
            self.text.replace_range(start..end, "");
            self.cursor_position = start;
            self.collapse_selection();
        }
    }

    pub(super) fn clamp_boundary(&self, mut pos: usize) -> usize {
        pos = pos.min(self.text.len());
        while pos > 0 && !self.text.is_char_boundary(pos) {
            pos -= 1;
        }
        pos
    }

    fn snapshot(&self) -> EditSnapshot {
        EditSnapshot {
            text: self.text.clone(),
            cursor_position: self.cursor_position,
            selection_start: self.selection_start,
            selection_end: self.selection_end,
        }
    }

    fn restore(&mut self, snap: EditSnapshot) {
        self.text = snap.text;
        self.cursor_position = snap.cursor_position;
        self.selection_start = snap.selection_start;
        self.selection_end = snap.selection_end;
        self.clear_preedit();
    }

    pub(super) fn push_undo(&mut self) {
        self.push_undo_snapshot(self.snapshot());
        self.redo_stack.clear();
    }

    fn push_undo_snapshot(&mut self, snap: EditSnapshot) {
        if self.undo_stack.len() >= MAX_UNDO_SNAPSHOTS {
            self.undo_stack.pop_front();
        }
        self.undo_stack.push_back(snap);
    }
}

impl Default for TextEditor {
    fn default() -> Self {
        Self::new()
    }
}
