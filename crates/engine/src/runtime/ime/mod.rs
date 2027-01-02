//! Read-only IME geometry and text-context snapshot extraction for focused editable widgets.

mod extract;
#[cfg(test)]
mod tests;

use ironside_core::geometry::Rect;
use ironside_core::types::WidgetId;
use ironside_core::widget::{Widget, WidgetKind, WidgetTree};

use crate::layout::{LayoutTree, TextMeasurer};

use super::Runtime;
use extract::{
    ImeCollector, find_caret_descendant, is_editable_widget, merge_adjacent_line_rects,
    translate_rect,
};

const FALLBACK_CARET_WIDTH: f32 = 2.0;
const FALLBACK_CARET_HEIGHT: f32 = 18.0;

/// Read-only snapshot of the currently focused editable text widget for native IME hosts
/// (iOS `UITextInput`, Android `InputConnection`, HarmonyOS `@kit.IMEKit`).
///
/// All geometry rectangles are in **logical viewport coordinates**, incorporating ancestor
/// container scroll offsets, four-sided safe-area insets, soft-keyboard avoidance, and elastic
/// overscroll (`Runtime::viewport_offset()`).
#[derive(Debug, Clone, PartialEq)]
pub struct ImeSnapshot {
    pub widget_id: WidgetId,
    pub control_rect: Rect<f32>,
    pub caret_rect: Rect<f32>,
    pub selection_rects: Vec<Rect<f32>>,
    pub text_before: String,
    pub text_after: String,
    pub selected_text: String,
    pub composing_text: String,
    selection_utf8_range: (usize, usize),
    composing_utf8_range: Option<(usize, usize)>,
}

impl ImeSnapshot {
    /// Concatenation of visible text before and after the caret.
    pub fn full_text(&self) -> String {
        let mut full = String::with_capacity(self.text_before.len() + self.text_after.len());
        full.push_str(&self.text_before);
        full.push_str(&self.text_after);
        full
    }

    /// Returns up to `max_chars` Unicode scalar values immediately preceding the caret.
    pub fn text_before_cursor(&self, max_chars: usize) -> &str {
        if max_chars == 0 || self.text_before.is_empty() {
            return "";
        }
        let start = self
            .text_before
            .char_indices()
            .rev()
            .nth(max_chars.saturating_sub(1))
            .map_or(0, |(idx, _)| idx);
        &self.text_before[start..]
    }

    /// Returns up to `max_chars` Unicode scalar values immediately following the caret.
    pub fn text_after_cursor(&self, max_chars: usize) -> &str {
        if max_chars == 0 || self.text_after.is_empty() {
            return "";
        }
        let end = self
            .text_after
            .char_indices()
            .nth(max_chars)
            .map_or(self.text_after.len(), |(idx, _)| idx);
        &self.text_after[..end]
    }

    /// Returns the active selected text slice, or `None` when the selection is collapsed.
    pub fn selected_text(&self) -> Option<&str> {
        (!self.selected_text.is_empty()).then_some(self.selected_text.as_str())
    }

    /// Returns the active inline IME preedit/composing slice, or `None` when not composing.
    pub fn composing_text(&self) -> Option<&str> {
        (!self.composing_text.is_empty()).then_some(self.composing_text.as_str())
    }

    /// Caret offset in UTF-16 code units within [`Self::full_text`].
    pub fn cursor_utf16_offset(&self) -> usize {
        self.text_before.encode_utf16().count()
    }

    /// Active selection `(start, end)` in UTF-16 code units within [`Self::full_text`].
    pub fn selection_utf16_range(&self) -> (usize, usize) {
        let full = self.full_text();
        let (s, e) = self.selection_utf8_range;
        let s = clamp_char_boundary(&full, s);
        let e = clamp_char_boundary(&full, e).max(s);
        (
            full[..s].encode_utf16().count(),
            full[..e].encode_utf16().count(),
        )
    }

    /// Active IME composing `(start, end)` in UTF-16 code units within [`Self::full_text`].
    pub fn composing_utf16_range(&self) -> Option<(usize, usize)> {
        let (s, e) = self.composing_utf8_range?;
        let full = self.full_text();
        let s = clamp_char_boundary(&full, s);
        let e = clamp_char_boundary(&full, e).max(s);
        (s < e).then(|| {
            (
                full[..s].encode_utf16().count(),
                full[..e].encode_utf16().count(),
            )
        })
    }
}

impl Runtime {
    /// Extracts a read-only [`ImeSnapshot`] for the currently focused editable widget,
    /// computing caret and selection rectangles in logical viewport coordinates.
    pub fn ime_snapshot(
        &self,
        layout: &LayoutTree,
        measurer: &dyn TextMeasurer,
    ) -> Option<ImeSnapshot> {
        let focused_id = self.focused_widget?;
        let tree = self.widget_tree()?;
        let focused_widget = tree.get(focused_id)?;
        let control_geom = layout.geometry(focused_id)?;

        let caret_id = find_caret_descendant(tree, focused_id);
        let has_editable_role = is_editable_widget(tree, focused_id);
        if caret_id.is_none() && !has_editable_role {
            return None;
        }

        let control_tx = self.viewport_translation_for_node(tree, focused_id);
        let control_rect = translate_rect(control_geom.rect, control_tx);

        let caret_rect = if let Some(cid) = caret_id
            && let Some(cg) = layout.geometry(cid)
        {
            let ctx = self.viewport_translation_for_node(tree, cid);
            let mut r = translate_rect(cg.rect, ctx);
            if !r.width.is_finite() || r.width <= 0.0 {
                r.width = FALLBACK_CARET_WIDTH;
            }
            if !r.height.is_finite() || r.height <= 0.0 {
                r.height = FALLBACK_CARET_HEIGHT;
            }
            r
        } else {
            let pad = focused_widget
                .style()
                .and_then(|s| s.padding)
                .unwrap_or_default();
            let h = (control_rect.height - pad.top - pad.bottom).clamp(14.0, 24.0);
            Rect::new(
                control_rect.x + pad.left,
                control_rect.y + pad.top,
                FALLBACK_CARET_WIDTH,
                h,
            )
        };

        let semantic_empty = focused_widget
            .semantics()
            .and_then(|s| s.value.as_deref())
            .is_some_and(str::is_empty);

        let mut collector =
            ImeCollector::new(self, tree, layout, measurer, caret_id, semantic_empty);
        collector.visit(focused_id, None, 0, 1);

        // Fallback to semantic value when an editable widget renders no caret/text children yet.
        if caret_id.is_none()
            && collector.text_before.is_empty()
            && collector.text_after.is_empty()
            && let Some(val) = focused_widget.semantics().and_then(|s| s.value.as_deref())
        {
            collector.text_before.push_str(val);
        }

        let mut full =
            String::with_capacity(collector.text_before.len() + collector.text_after.len());
        full.push_str(&collector.text_before);
        full.push_str(&collector.text_after);

        let (selection_utf8_range, selected_text) = match collector.sel_range {
            Some((s, e)) if s < e && e <= full.len() => ((s, e), full[s..e].to_string()),
            _ => {
                let c = collector.text_before.len();
                ((c, c), String::new())
            }
        };
        let (composing_utf8_range, composing_text) = match collector.comp_range {
            Some((s, e)) if s < e && e <= full.len() => (Some((s, e)), full[s..e].to_string()),
            _ => (None, String::new()),
        };

        merge_adjacent_line_rects(&mut collector.selection_rects);

        Some(ImeSnapshot {
            widget_id: focused_id,
            control_rect,
            caret_rect,
            selection_rects: collector.selection_rects,
            text_before: collector.text_before,
            text_after: collector.text_after,
            selected_text,
            composing_text,
            selection_utf8_range,
            composing_utf8_range,
        })
    }

    /// Computes `(dx, dy)` transforming `node_id`'s layout rect into logical viewport coordinates.
    pub(crate) fn viewport_translation_for_node(
        &self,
        tree: &WidgetTree,
        node_id: WidgetId,
    ) -> (f32, f32) {
        let mut scroll_x = 0.0_f32;
        let mut scroll_y = 0.0_f32;
        let mut under_overlay = false;
        let mut cur = tree.get(node_id).and_then(Widget::parent);
        while let Some(anc_id) = cur {
            let Some(anc) = tree.get(anc_id) else {
                break;
            };
            if matches!(anc.kind(), WidgetKind::Overlay(_)) {
                under_overlay = true;
                break;
            }
            if anc.style().is_some_and(|s| {
                s.effective_overflow_x().is_scrollable() || s.effective_overflow_y().is_scrollable()
            }) {
                let off = self.scroll_offset(anc_id);
                scroll_x += off.x;
                scroll_y += off.y;
            }
            cur = anc.parent();
        }
        if under_overlay {
            (-scroll_x, -scroll_y)
        } else {
            (
                self.viewport_offset.0 - scroll_x,
                self.viewport_offset.1 - scroll_y,
            )
        }
    }
}

fn clamp_char_boundary(s: &str, mut byte_idx: usize) -> usize {
    byte_idx = byte_idx.min(s.len());
    while byte_idx > 0 && !s.is_char_boundary(byte_idx) {
        byte_idx -= 1;
    }
    byte_idx
}
