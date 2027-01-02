//! Production multiline text editing model with time-windowed undo coalescing, isolated IME
//! preedit overlay, BiDi visual geometry mapping, and EditLease concurrency arbitration (ADR-0033).

use crate::geometry::Rect;

use super::bidi::{logical_to_visual_x, selection_visual_spans, visual_x_to_logical};
use super::editor::TextEditor;

/// Default time window (ms) within which consecutive single-character edits coalesce into one undo step.
pub const DEFAULT_UNDO_COALESCE_WINDOW_MS: u64 = 500;

/// Error returned when an external actor attempts to mutate text held under another active EditLease.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextLeaseConflict {
    pub requested_by: String,
    pub active_holder: String,
}

/// High-level multiline text editing model wrapping [`TextEditor`] with time-based undo windows,
/// strict IME preedit isolation, BiDi visual rect queries, and EditLease arbitration.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextEditorModel {
    inner: TextEditor,
    undo_window_ms: u64,
    last_edit_ms: Option<u64>,
}

impl Default for TextEditorModel {
    fn default() -> Self {
        Self::new()
    }
}

impl TextEditorModel {
    pub fn new() -> Self {
        Self {
            inner: TextEditor::new(),
            undo_window_ms: DEFAULT_UNDO_COALESCE_WINDOW_MS,
            last_edit_ms: None,
        }
    }

    pub fn with_text(text: impl Into<String>) -> Self {
        Self {
            inner: TextEditor::with_text(text),
            undo_window_ms: DEFAULT_UNDO_COALESCE_WINDOW_MS,
            last_edit_ms: None,
        }
    }

    pub fn text(&self) -> &str {
        &self.inner.text
    }

    pub fn editor(&self) -> &TextEditor {
        &self.inner
    }

    pub fn editor_mut(&mut self) -> &mut TextEditor {
        &mut self.inner
    }

    pub fn cursor_byte(&self) -> usize {
        self.inner.cursor_position
    }

    pub fn selection_range(&self) -> (usize, usize) {
        self.inner.selection_range()
    }

    pub fn preedit(&self) -> Option<&str> {
        self.inner.preedit.as_deref()
    }

    /// Forces the next edit to start a fresh undo transaction without disturbing selection.
    pub fn checkpoint(&mut self) {
        self.last_edit_ms = None;
        self.inner.break_undo_coalesce();
    }

    /// Inserts text at monotonic timestamp `now_ms`, breaking undo coalescing when the time window
    /// expires or on whitespace/newline boundaries.
    pub fn insert_at_ms(&mut self, incoming: &str, now_ms: u64) {
        if incoming.is_empty() {
            return;
        }
        let expired = self
            .last_edit_ms
            .is_some_and(|prev| now_ms.saturating_sub(prev) > self.undo_window_ms);
        if expired {
            self.checkpoint();
        }
        self.inner.insert(incoming);
        self.last_edit_ms = Some(now_ms);
    }

    /// Deletes one extended grapheme cluster backward at `now_ms`.
    pub fn delete_backward_at_ms(&mut self, now_ms: u64) {
        let expired = self
            .last_edit_ms
            .is_some_and(|prev| now_ms.saturating_sub(prev) > self.undo_window_ms);
        if expired {
            self.checkpoint();
        }
        self.inner.delete_backward();
        self.last_edit_ms = Some(now_ms);
    }

    /// Deletes one extended grapheme cluster forward.
    pub fn delete_forward(&mut self) {
        self.last_edit_ms = None;
        self.inner.delete_forward();
    }

    /// Updates the isolated IME preedit overlay without touching the committed document or undo stack.
    pub fn set_preedit(&mut self, text: impl Into<String>, cursor: Option<(usize, usize)>) {
        let text = text.into();
        if text.is_empty() {
            self.inner.preedit = None;
            self.inner.preedit_cursor = None;
        } else {
            self.inner.preedit = Some(text);
            self.inner.preedit_cursor = cursor;
        }
    }

    /// Clears the active IME preedit overlay without mutating the committed document or undo stack.
    pub fn cancel_preedit(&mut self) {
        self.inner.preedit = None;
        self.inner.preedit_cursor = None;
    }

    /// Atomically commits `committed` (or the current preedit buffer if `None`) into the document as
    /// a single undoable transaction and clears the preedit overlay.
    pub fn commit_preedit(&mut self, committed: Option<&str>, now_ms: u64) {
        let to_insert = match committed {
            Some(s) => s.to_string(),
            None => self.inner.preedit.take().unwrap_or_default(),
        };
        self.inner.preedit = None;
        self.inner.preedit_cursor = None;
        if !to_insert.is_empty() {
            self.checkpoint();
            self.inner.insert(&to_insert);
            self.last_edit_ms = Some(now_ms);
        }
    }

    pub fn undo(&mut self) -> bool {
        self.last_edit_ms = None;
        self.inner.undo()
    }

    pub fn redo(&mut self) -> bool {
        self.last_edit_ms = None;
        self.inner.redo()
    }

    /// Returns the display string with any active IME preedit spliced at the caret (read-only).
    pub fn display_text_with_preedit(&self) -> String {
        let Some(preedit) = self.inner.preedit.as_deref() else {
            return self.inner.text.clone();
        };
        let pos = self.inner.cursor_position.min(self.inner.text.len());
        let mut out = String::with_capacity(self.inner.text.len() + preedit.len());
        out.push_str(&self.inner.text[..pos]);
        out.push_str(preedit);
        out.push_str(&self.inner.text[pos..]);
        out
    }

    /// Applies an external/Agent range replacement only when the caller holds the active EditLease
    /// (or when no conflicting lease is active).
    pub fn apply_leased_replace(
        &mut self,
        caller: &str,
        active_lease_owner: Option<&str>,
        byte_start: usize,
        byte_end: usize,
        replacement: &str,
        now_ms: u64,
    ) -> Result<(), TextLeaseConflict> {
        if let Some(holder) = active_lease_owner
            && holder != caller
        {
            return Err(TextLeaseConflict {
                requested_by: caller.to_string(),
                active_holder: holder.to_string(),
            });
        }
        self.checkpoint();
        let len = self.inner.text.len();
        let s = byte_start.min(len);
        let e = byte_end.min(len).max(s);
        self.inner.set_cursor_at_byte(s, false);
        self.inner.set_cursor_at_byte(e, true);
        if replacement.is_empty() {
            self.inner.delete_backward();
        } else {
            self.inner.insert(replacement);
        }
        self.last_edit_ms = Some(now_ms);
        Ok(())
    }

    /// Computes the BiDi-aware visual caret rectangle `(x, y, 2, line_height)`.
    pub fn caret_visual_rect(&self, line_height: f32, base_advance: f32) -> Rect<f32> {
        let (line_idx, line_slice, col_byte) = self.line_info_for_byte(self.inner.cursor_position);
        let x = logical_to_visual_x(line_slice, col_byte, base_advance);
        Rect::new(x, line_idx as f32 * line_height, 2.0, line_height)
    }

    /// Computes BiDi-aware visual highlight rectangles for the current selection across lines.
    pub fn selection_visual_rects(&self, line_height: f32, base_advance: f32) -> Vec<Rect<f32>> {
        let (sel_start, sel_end) = self.inner.selection_range();
        if sel_start == sel_end {
            return Vec::new();
        }
        let mut rects = Vec::new();
        let mut line_start = 0usize;
        for (line_idx, line_slice) in self.inner.text.split('\n').enumerate() {
            let line_end = line_start + line_slice.len();
            if sel_end > line_start && sel_start < line_end {
                let ls = sel_start.saturating_sub(line_start);
                let le = sel_end.min(line_end).saturating_sub(line_start);
                for (x0, x1) in selection_visual_spans(line_slice, ls, le, base_advance) {
                    rects.push(Rect::new(
                        x0,
                        line_idx as f32 * line_height,
                        x1 - x0,
                        line_height,
                    ));
                }
            }
            line_start = line_end + 1;
        }
        rects
    }

    /// Maps a visual `(x, y)` hit point to the nearest grapheme-aligned logical UTF-8 byte offset.
    pub fn hit_test_visual(&self, x: f32, y: f32, line_height: f32, base_advance: f32) -> usize {
        let lines: Vec<&str> = self.inner.text.split('\n').collect();
        if lines.is_empty() {
            return 0;
        }
        let line_idx = if line_height > 0.0 && y > 0.0 {
            ((y / line_height).floor() as usize).min(lines.len() - 1)
        } else {
            0
        };
        let mut line_byte_start = 0usize;
        for line in &lines[..line_idx] {
            line_byte_start += line.len() + 1;
        }
        let col = visual_x_to_logical(lines[line_idx], x, base_advance);
        (line_byte_start + col).min(self.inner.text.len())
    }

    fn line_info_for_byte(&self, byte_pos: usize) -> (usize, &str, usize) {
        let target = byte_pos.min(self.inner.text.len());
        let mut line_start = 0usize;
        let mut last = (0usize, "", 0usize);
        for (idx, line) in self.inner.text.split('\n').enumerate() {
            let line_end = line_start + line.len();
            if target <= line_end {
                return (idx, line, target.saturating_sub(line_start));
            }
            last = (idx, line, line.len());
            line_start = line_end + 1;
        }
        last
    }
}
