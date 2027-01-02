//! Subtree walker and [`ShapedParagraph`]-backed caret/selection rectangle extraction for
//! [`super::ImeSnapshot`] (ADR-0036).

use std::ops::Range;
use std::sync::Arc;

use ironside_core::geometry::Rect;
use ironside_core::rich_text::TextSpan;
use ironside_core::semantic::SemanticRole;
use ironside_core::style::{CursorShape, FlexDirection, FontWeight, LayoutMode, Style};
#[cfg(test)]
use ironside_core::text::TextLayoutAffinity;
use ironside_core::text::{
    DEFAULT_LAYOUT_FONT_SIZE, DEFAULT_LINE_HEIGHT_RATIO, ParagraphSpec, ShapedParagraph,
};
use ironside_core::theme::ThemeTokens;
use ironside_core::types::WidgetId;
use ironside_core::widget::{WidgetKind, WidgetTree};

use crate::layout::{LayoutTree, TextMeasurer, shape_paragraph_for_measurer};

use super::super::Runtime;

pub(super) struct ImeCollector<'a> {
    runtime: &'a Runtime,
    tree: &'a WidgetTree,
    layout: &'a LayoutTree,
    measurer: &'a dyn TextMeasurer,
    caret_id: Option<WidgetId>,
    semantic_empty: bool,
    seen_caret: bool,
    pub(super) text_before: String,
    pub(super) text_after: String,
    pub(super) selection_rects: Vec<Rect<f32>>,
    pub(super) sel_range: Option<(usize, usize)>,
    pub(super) comp_range: Option<(usize, usize)>,
}

impl<'a> ImeCollector<'a> {
    pub(super) fn new(
        runtime: &'a Runtime,
        tree: &'a WidgetTree,
        layout: &'a LayoutTree,
        measurer: &'a dyn TextMeasurer,
        caret_id: Option<WidgetId>,
        semantic_empty: bool,
    ) -> Self {
        Self {
            runtime,
            tree,
            layout,
            measurer,
            caret_id,
            semantic_empty,
            seen_caret: false,
            text_before: String::new(),
            text_after: String::new(),
            selection_rects: Vec::new(),
            sel_range: None,
            comp_range: None,
        }
    }

    fn current_byte_len(&self) -> usize {
        self.text_before.len() + self.text_after.len()
    }

    fn push_text(&mut self, text: &str) {
        if self.seen_caret {
            self.text_after.push_str(text);
        } else {
            self.text_before.push_str(text);
        }
    }

    fn record_selection(&mut self, start: usize, end: usize) {
        if start >= end {
            return;
        }
        self.sel_range = Some(match self.sel_range {
            Some((s, e)) => (s.min(start), e.max(end)),
            None => (start, end),
        });
    }

    fn record_composing(&mut self, start: usize, end: usize) {
        if start >= end {
            return;
        }
        self.comp_range = Some(match self.comp_range {
            Some((s, e)) => (s.min(start), e.max(end)),
            None => (start, end),
        });
    }

    pub(super) fn visit(
        &mut self,
        id: WidgetId,
        parent_dir: Option<FlexDirection>,
        sibling_idx: usize,
        sibling_count: usize,
    ) {
        if self.caret_id == Some(id) {
            self.seen_caret = true;
            return;
        }
        let Some(widget) = self.tree.get(id) else {
            return;
        };
        match widget.kind() {
            WidgetKind::Component => {
                let children = widget.children();
                for (idx, &child_id) in children.iter().enumerate() {
                    self.visit(child_id, parent_dir, idx, children.len());
                }
            }
            WidgetKind::Container => {
                let dir = container_flex_direction(widget.style());
                let is_col = dir == Some(FlexDirection::Column);
                let children = widget.children();
                for (idx, &child_id) in children.iter().enumerate() {
                    if is_col && idx > 0 {
                        self.push_text("\n");
                    }
                    self.visit(child_id, dir, idx, children.len());
                }
            }
            WidgetKind::Text(text) => {
                if self.is_decorative_or_placeholder(
                    text,
                    widget.style(),
                    parent_dir,
                    sibling_idx,
                    sibling_count,
                ) {
                    return;
                }
                self.push_text(text);
            }
            WidgetKind::RichText(spans) => {
                let tx = self.runtime.viewport_translation_for_node(self.tree, id);
                if let Some(geom) = self.layout.geometry(id) {
                    collect_rich_text_selection_rects(
                        spans,
                        translate_rect(geom.rect, tx),
                        widget.style(),
                        self.measurer,
                        &mut self.selection_rects,
                    );
                }
                for span in spans {
                    if span.text.is_empty() {
                        continue;
                    }
                    let start = self.current_byte_len();
                    self.push_text(&span.text);
                    let end = self.current_byte_len();
                    if span.style.background_color.is_some_and(|bg| bg.a > 0) {
                        self.record_selection(start, end);
                    }
                    if span.style.underline {
                        self.record_composing(start, end);
                    }
                }
            }
            _ => {}
        }
    }

    fn is_decorative_or_placeholder(
        &self,
        text: &str,
        style: Option<&Style>,
        parent_dir: Option<FlexDirection>,
        sibling_idx: usize,
        sibling_count: usize,
    ) -> bool {
        // Decorative `SemanticTextInput` / `TodoInput` prompt (`"❯ "`).
        if !self.seen_caret
            && parent_dir == Some(FlexDirection::Row)
            && sibling_idx == 0
            && text == "❯ "
            && style.and_then(|s| s.font_weight) == Some(FontWeight::Bold)
        {
            return true;
        }
        // Decorative `CodeEditor` line-number gutter.
        if parent_dir == Some(FlexDirection::Row)
            && sibling_idx == 0
            && sibling_count == 2
            && style.and_then(|s| s.font_family.as_deref()) == Some("monospace")
            && style.and_then(|s| s.width).is_some()
            && !text.trim().is_empty()
            && text.trim().chars().all(|c| c.is_ascii_digit())
        {
            return true;
        }
        // Placeholder hint shown only when the input buffer is empty.
        if self.seen_caret && self.text_before.is_empty() && self.text_after.is_empty() {
            if self.semantic_empty {
                return true;
            }
            if style.and_then(|s| s.text_modifiers).is_some_and(|m| m.dim) {
                return true;
            }
            if let Some(color) = style.and_then(|s| s.color)
                && (color == ThemeTokens::dark().text_muted
                    || color == ThemeTokens::light().text_muted)
            {
                return true;
            }
        }
        false
    }
}

pub(super) fn find_caret_descendant(tree: &WidgetTree, root_id: WidgetId) -> Option<WidgetId> {
    let widget = tree.get(root_id)?;
    if widget.style().and_then(|s| s.caret_shape).is_some() {
        return Some(root_id);
    }
    for &child_id in widget.children() {
        if let Some(found) = find_caret_descendant(tree, child_id) {
            return Some(found);
        }
    }
    None
}

pub(super) fn is_editable_widget(tree: &WidgetTree, root_id: WidgetId) -> bool {
    let Some(widget) = tree.get(root_id) else {
        return false;
    };
    if widget.style().and_then(|s| s.cursor) == Some(CursorShape::Text) {
        return true;
    }
    if widget.semantics().is_some_and(|sem| {
        matches!(
            sem.role,
            SemanticRole::TextInput | SemanticRole::TextArea | SemanticRole::Combobox
        )
    }) {
        return true;
    }
    matches!(widget.kind(), WidgetKind::Component)
        && widget
            .children()
            .iter()
            .any(|&child| is_editable_widget(tree, child))
}

fn container_flex_direction(style: Option<&Style>) -> Option<FlexDirection> {
    match style.and_then(|s| s.layout.as_ref()) {
        Some(LayoutMode::Flex(flex)) => Some(flex.direction),
        _ => None,
    }
}

pub(super) fn translate_rect(rect: Rect<f32>, (dx, dy): (f32, f32)) -> Rect<f32> {
    Rect::new(rect.x + dx, rect.y + dy, rect.width, rect.height)
}

fn content_box_metrics(rect: Rect<f32>, style: Option<&Style>) -> (f32, f32, Option<f32>) {
    let padding = style.and_then(|s| s.padding);
    let left_x = rect.x + padding.map_or(0.0, |p| p.left);
    let top_y = rect.y + padding.map_or(0.0, |p| p.top);
    let inner_w = (rect.width - padding.map_or(0.0, |p| p.left + p.right)).max(0.0);
    let max_width = (inner_w > 0.0).then_some(inner_w + 0.5);
    (left_x, top_y, max_width)
}

pub(super) fn shape_rich_text_paragraph(
    spans: &[TextSpan],
    style: Option<&Style>,
    max_width: Option<f32>,
    measurer: &dyn TextMeasurer,
) -> Arc<ShapedParagraph> {
    let base_font_size = style
        .and_then(|s| s.font_size)
        .filter(|v| v.is_finite() && *v > 0.0)
        .unwrap_or(DEFAULT_LAYOUT_FONT_SIZE);
    let mut spec = ParagraphSpec::from_rich_spans(spans, base_font_size);
    spec.line_height_ratio = DEFAULT_LINE_HEIGHT_RATIO;
    spec.apply_style(style, max_width);
    shape_paragraph_for_measurer(&spec, Some(measurer))
}

#[cfg(test)]
pub(super) fn caret_rect_in_rich_text(
    spans: &[TextSpan],
    rect: Rect<f32>,
    style: Option<&Style>,
    byte_offset: usize,
    affinity: TextLayoutAffinity,
    measurer: &dyn TextMeasurer,
) -> Rect<f32> {
    let (left_x, top_y, max_width) = content_box_metrics(rect, style);
    let paragraph = shape_rich_text_paragraph(spans, style, max_width, measurer);
    let local = paragraph.caret_rect(byte_offset, affinity).rect;
    Rect::new(
        left_x + local.x,
        top_y + local.y,
        local.width.max(1.0),
        local.height.max(1.0),
    )
}

#[cfg(test)]
pub(super) fn selection_rects_in_rich_text(
    spans: &[TextSpan],
    rect: Rect<f32>,
    style: Option<&Style>,
    range: Range<usize>,
    measurer: &dyn TextMeasurer,
) -> Vec<Rect<f32>> {
    let (left_x, top_y, max_width) = content_box_metrics(rect, style);
    let paragraph = shape_rich_text_paragraph(spans, style, max_width, measurer);
    paragraph
        .selection_rects(range)
        .into_iter()
        .map(|seg| {
            Rect::new(
                left_x + seg.rect.x,
                top_y + seg.rect.y,
                seg.rect.width,
                seg.rect.height,
            )
        })
        .collect()
}

fn collect_rich_text_selection_rects(
    spans: &[TextSpan],
    rect: Rect<f32>,
    style: Option<&Style>,
    measurer: &dyn TextMeasurer,
    out: &mut Vec<Rect<f32>>,
) {
    let mut selected_ranges: Vec<Range<usize>> = Vec::new();
    let mut byte_pos = 0usize;
    for span in spans {
        let next = byte_pos + span.text.len();
        if next > byte_pos && span.style.background_color.is_some_and(|bg| bg.a > 0) {
            if let Some(last) = selected_ranges.last_mut()
                && last.end == byte_pos
            {
                last.end = next;
            } else {
                selected_ranges.push(byte_pos..next);
            }
        }
        byte_pos = next;
    }
    if selected_ranges.is_empty() {
        return;
    }

    let (left_x, top_y, max_width) = content_box_metrics(rect, style);
    let paragraph = shape_rich_text_paragraph(spans, style, max_width, measurer);
    for range in selected_ranges {
        for seg in paragraph.selection_rects(range) {
            if seg.rect.width > 0.0 && seg.rect.height > 0.0 {
                out.push(Rect::new(
                    left_x + seg.rect.x,
                    top_y + seg.rect.y,
                    seg.rect.width,
                    seg.rect.height,
                ));
            }
        }
    }
}

pub(super) fn merge_adjacent_line_rects(rects: &mut Vec<Rect<f32>>) {
    if rects.len() <= 1 {
        return;
    }
    let mut merged: Vec<Rect<f32>> = Vec::with_capacity(rects.len());
    for rect in rects.drain(..) {
        if let Some(last) = merged.last_mut()
            && (last.y - rect.y).abs() <= 1.0
            && (last.height - rect.height).abs() <= 1.0
            && (rect.x - (last.x + last.width)).abs() <= 1.5
        {
            let right = (last.x + last.width).max(rect.x + rect.width);
            last.width = right - last.x;
        } else {
            merged.push(rect);
        }
    }
    *rects = merged;
}
