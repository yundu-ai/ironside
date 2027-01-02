//! Read-only bidirectional IME geometry and text-context queries on [`AppController`].

use ironside_core::geometry::Rect;
pub use ironside_engine::runtime::ImeSnapshot;
use ironside_render_gpu::CosmicTextMeasurer;
use serde::{Deserialize, Serialize};

use super::super::AppController;

/// Serializable logical-pixel rectangle DTO exported through mobile/HarmonyOS C-FFI.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ImeRectDto {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl From<Rect<f32>> for ImeRectDto {
    fn from(rect: Rect<f32>) -> Self {
        Self {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        }
    }
}

/// Serializable read-only IME snapshot DTO consumed by iOS `UITextInput`, Android
/// `InputConnection`, and HarmonyOS `@kit.IMEKit`.
///
/// `text_before` and `text_after` form a bounded UTF-16 window starting at `window_start_utf16`
/// within the full document. `cursor_utf16_offset`, `selection_utf16_start`,
/// `selection_utf16_end`, `composing_utf16_start`, and `composing_utf16_end` are full-document
/// UTF-16 code-unit offsets; callers indexing into `text_before + text_after` MUST subtract
/// `window_start_utf16` and clamp to `0..=window_utf16_len`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ImeTextContextDto {
    pub caret_rect: ImeRectDto,
    pub control_rect: ImeRectDto,
    pub selection_rects: Vec<ImeRectDto>,
    pub text_before: String,
    pub text_after: String,
    pub selected_text: Option<String>,
    pub composing_text: Option<String>,
    pub window_start_utf16: usize,
    pub cursor_utf16_offset: usize,
    pub selection_utf16_start: usize,
    pub selection_utf16_end: usize,
    pub composing_utf16_start: Option<usize>,
    pub composing_utf16_end: Option<usize>,
}

impl AppController {
    /// Captures a read-only [`ImeSnapshot`] for the currently focused editable control in logical
    /// viewport coordinates (including ancestor scroll, safe-area insets, keyboard avoidance, and
    /// elastic overscroll). Returns `None` when no editable widget is focused.
    pub fn ime_snapshot(&self) -> Option<ImeSnapshot> {
        let app = self.app.as_ref()?;
        let measurer = self
            .mobile
            .text_measurer
            .get_or_init(CosmicTextMeasurer::new);
        app.runtime().ime_snapshot(app.layout(), measurer)
    }

    /// Returns the focused editable control's caret rectangle in logical viewport coordinates.
    pub fn ime_caret_rect(&self) -> Option<Rect<f32>> {
        self.ime_snapshot().map(|snap| snap.caret_rect)
    }

    /// Returns active text selection rectangles in logical viewport coordinates.
    pub fn ime_selection_rects(&self) -> Vec<Rect<f32>> {
        self.ime_snapshot()
            .map(|snap| snap.selection_rects)
            .unwrap_or_default()
    }

    /// Returns up to `max_chars` characters immediately before the caret, if an editable widget is
    /// focused.
    pub fn ime_text_before_cursor(&self, max_chars: usize) -> Option<String> {
        self.ime_snapshot()
            .map(|snap| snap.text_before_cursor(max_chars).to_string())
    }

    /// Returns up to `max_chars` characters immediately after the caret, if an editable widget is
    /// focused.
    pub fn ime_text_after_cursor(&self, max_chars: usize) -> Option<String> {
        self.ime_snapshot()
            .map(|snap| snap.text_after_cursor(max_chars).to_string())
    }

    /// Returns the currently selected text slice, or `None` when no editable control has a
    /// non-empty selection.
    pub fn ime_selected_text(&self) -> Option<String> {
        self.ime_snapshot()
            .and_then(|snap| snap.selected_text().map(str::to_string))
    }

    /// Builds a serializable [`ImeTextContextDto`] capping surrounding text slices to
    /// `max_before_chars` / `max_after_chars`.
    pub fn ime_text_context_dto(
        &self,
        max_before_chars: usize,
        max_after_chars: usize,
    ) -> Option<ImeTextContextDto> {
        let snap = self.ime_snapshot()?;
        let text_before = snap.text_before_cursor(max_before_chars).to_string();
        let text_after = snap.text_after_cursor(max_after_chars).to_string();
        let cursor_utf16_offset = snap.cursor_utf16_offset();
        let window_start_utf16 =
            cursor_utf16_offset.saturating_sub(text_before.encode_utf16().count());
        let (selection_utf16_start, selection_utf16_end) = snap.selection_utf16_range();
        let (composing_utf16_start, composing_utf16_end) = match snap.composing_utf16_range() {
            Some((start, end)) => (Some(start), Some(end)),
            None => (None, None),
        };
        Some(ImeTextContextDto {
            caret_rect: ImeRectDto::from(snap.caret_rect),
            control_rect: ImeRectDto::from(snap.control_rect),
            selection_rects: snap
                .selection_rects
                .iter()
                .copied()
                .map(ImeRectDto::from)
                .collect(),
            text_before,
            text_after,
            selected_text: snap.selected_text().map(str::to_string),
            composing_text: snap.composing_text().map(str::to_string),
            window_start_utf16,
            cursor_utf16_offset,
            selection_utf16_start,
            selection_utf16_end,
            composing_utf16_start,
            composing_utf16_end,
        })
    }
}
