use crate::style::{Color, FontWeight};

#[derive(Debug, Clone, PartialEq)]
pub struct TextStyle {
    pub font_size: f32,
    pub font_family: String,
    pub color: Color,
    pub font_weight: FontWeight,
    pub text_align: TextAlign,
    pub line_height: f32,
}

impl Default for TextStyle {
    fn default() -> Self {
        Self {
            font_size: 14.0,
            font_family: "sans-serif".to_string(),
            color: Color::rgb(0, 0, 0),
            font_weight: FontWeight::Normal,
            text_align: TextAlign::Left,
            line_height: 1.5,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum TextAlign {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TextMetrics {
    pub width: f32,
    pub height: f32,
    pub baseline: f32,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct EditSnapshot {
    text: String,
    cursor_position: usize,
    selection_start: usize,
    selection_end: usize,
}

/// UTF-8 safe editable text buffer with selection, word/line navigation, undo/redo, and IME preedit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEditor {
    pub text: String,
    pub selection_start: usize,
    pub selection_end: usize,
    pub cursor_position: usize,
    pub preedit: Option<String>,
    pub preedit_cursor: Option<(usize, usize)>,
    undo_stack: Vec<EditSnapshot>,
    redo_stack: Vec<EditSnapshot>,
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
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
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
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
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
    }

    pub fn insert(&mut self, incoming: &str) {
        if incoming.is_empty() {
            return;
        }
        self.push_undo();
        self.delete_selection_inner();
        let pos = self.clamp_boundary(self.cursor_position);
        self.text.insert_str(pos, incoming);
        self.cursor_position = pos + incoming.len();
        self.collapse_selection();
    }

    /// Backward delete (Backspace): deletes selection if active, otherwise previous character.
    pub fn delete(&mut self) {
        self.delete_backward();
    }

    pub fn delete_backward(&mut self) {
        if self.has_selection() {
            self.push_undo();
            self.delete_selection_inner();
            return;
        }
        let pos = self.clamp_boundary(self.cursor_position);
        if pos == 0 {
            return;
        }
        let prev = prev_char_boundary(&self.text, pos);
        self.push_undo();
        self.text.replace_range(prev..pos, "");
        self.cursor_position = prev;
        self.collapse_selection();
    }

    pub fn delete_forward(&mut self) {
        if self.has_selection() {
            self.push_undo();
            self.delete_selection_inner();
            return;
        }
        let pos = self.clamp_boundary(self.cursor_position);
        if pos >= self.text.len() {
            return;
        }
        let next = next_char_boundary(&self.text, pos);
        self.push_undo();
        self.text.replace_range(pos..next, "");
        self.cursor_position = pos;
        self.collapse_selection();
    }

    pub fn delete_word_backward(&mut self) {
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
        let pos = self.clamp_boundary(self.cursor_position);
        if !extend_selection && self.has_selection() {
            let (start, _) = self.selection_range();
            self.cursor_position = start;
            self.collapse_selection();
            return;
        }
        let target = prev_char_boundary(&self.text, pos);
        self.move_cursor_to(target, extend_selection);
    }

    pub fn move_right(&mut self, extend_selection: bool) {
        let pos = self.clamp_boundary(self.cursor_position);
        if !extend_selection && self.has_selection() {
            let (_, end) = self.selection_range();
            self.cursor_position = end;
            self.collapse_selection();
            return;
        }
        let target = next_char_boundary(&self.text, pos);
        self.move_cursor_to(target, extend_selection);
    }

    pub fn move_word_left(&mut self, extend_selection: bool) {
        let pos = self.clamp_boundary(self.cursor_position);
        let target = prev_word_boundary(&self.text, pos);
        self.move_cursor_to(target, extend_selection);
    }

    pub fn move_word_right(&mut self, extend_selection: bool) {
        let pos = self.clamp_boundary(self.cursor_position);
        let target = next_word_boundary(&self.text, pos);
        self.move_cursor_to(target, extend_selection);
    }

    pub fn move_line_start(&mut self, extend_selection: bool) {
        let pos = self.clamp_boundary(self.cursor_position);
        let line_start = self.text[..pos].rfind('\n').map_or(0, |i| i + 1);
        self.move_cursor_to(line_start, extend_selection);
    }

    pub fn move_line_end(&mut self, extend_selection: bool) {
        let pos = self.clamp_boundary(self.cursor_position);
        let line_end = self.text[pos..]
            .find('\n')
            .map_or(self.text.len(), |i| pos + i);
        self.move_cursor_to(line_end, extend_selection);
    }

    pub fn move_up(&mut self, extend_selection: bool) {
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
        let Some(prev) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(self.snapshot());
        self.restore(prev);
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(self.snapshot());
        self.restore(next);
        true
    }

    pub fn set_preedit(&mut self, text: String, cursor: Option<(usize, usize)>) {
        if text.is_empty() {
            self.preedit = None;
            self.preedit_cursor = None;
        } else {
            self.preedit = Some(text);
            self.preedit_cursor = cursor;
        }
    }

    pub fn clear_preedit(&mut self) {
        self.preedit = None;
        self.preedit_cursor = None;
    }

    pub fn commit_ime(&mut self, committed: &str) {
        self.clear_preedit();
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

    fn collapse_selection(&mut self) {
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

    fn clamp_boundary(&self, mut pos: usize) -> usize {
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

    fn push_undo(&mut self) {
        self.undo_stack.push(self.snapshot());
        self.redo_stack.clear();
    }
}

impl Default for TextEditor {
    fn default() -> Self {
        Self::new()
    }
}

fn prev_char_boundary(s: &str, pos: usize) -> usize {
    if pos == 0 {
        return 0;
    }
    let mut i = pos - 1;
    while i > 0 && !s.is_char_boundary(i) {
        i -= 1;
    }
    i
}

fn next_char_boundary(s: &str, pos: usize) -> usize {
    if pos >= s.len() {
        return s.len();
    }
    let mut i = pos + 1;
    while i < s.len() && !s.is_char_boundary(i) {
        i += 1;
    }
    i
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn prev_word_boundary(s: &str, mut pos: usize) -> usize {
    while pos > 0 {
        let prev = prev_char_boundary(s, pos);
        if s[prev..pos].chars().next().is_some_and(is_word_char) {
            break;
        }
        pos = prev;
    }
    while pos > 0 {
        let prev = prev_char_boundary(s, pos);
        if !s[prev..pos].chars().next().is_some_and(is_word_char) {
            break;
        }
        pos = prev;
    }
    pos
}

fn next_word_boundary(s: &str, mut pos: usize) -> usize {
    while pos < s.len() {
        let next = next_char_boundary(s, pos);
        if !s[pos..next].chars().next().is_some_and(is_word_char) {
            break;
        }
        pos = next;
    }
    while pos < s.len() {
        let next = next_char_boundary(s, pos);
        if s[pos..next].chars().next().is_some_and(is_word_char) {
            break;
        }
        pos = next;
    }
    pos
}

fn byte_offset_for_char_col(s: &str, line_start: usize, line_end: usize, col: usize) -> usize {
    let mut offset = line_start;
    for (idx, ch) in s[line_start..line_end].chars().enumerate() {
        if idx == col {
            return offset;
        }
        offset += ch.len_utf8();
    }
    line_end
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_text_editor_insert() {
        let mut editor = TextEditor::new();
        editor.insert("Hello");
        assert_eq!(editor.text, "Hello");
        assert_eq!(editor.cursor_position, 5);
    }

    #[test]
    fn test_text_editor_delete() {
        let mut editor = TextEditor::new();
        editor.insert("Hello");
        editor.delete();
        assert_eq!(editor.text, "Hell");
    }
}
