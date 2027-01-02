//! Runtime-owned text caret blinking (CSS UI 4 `caret-animation: auto`) and glyph-accurate
//! IME caret / selection geometry acquisition backed by [`TextLayoutEngine`] (ADR-0036).
//!
//! Like a browser user agent, the runtime, not each control, owns the caret's blink phase: the
//! caret is shown at once when focus arrives or the user types, then toggles every
//! [`CARET_BLINK_INTERVAL`] while the focused widget asks for a caret. The phase lives in a
//! signal that the focused widget's build reads, so a toggle rebuilds only that widget.

use std::cell::Cell;
use std::ops::Range;
use std::time::Duration;

use ironside_core::geometry::Rect;
use ironside_core::style::{FlexDirection, LayoutMode, Style};
use ironside_core::text::{
    DEFAULT_LAYOUT_FONT_SIZE, DEFAULT_LINE_HEIGHT_RATIO, ParagraphLayout, ParagraphSpec,
    RichSpanSpec, TextLayoutAffinity, TextLayoutEngine, WrapMode,
};
use ironside_core::theme::ThemeTokens;
use ironside_core::types::WidgetId;
use ironside_core::widget::{WidgetKind, WidgetTree};
use ironside_reactivity::Signal;

use crate::layout::LayoutTree;

use super::Runtime;

/// Half period of the caret blink: the caret is visible for one interval, hidden for the next.
///
/// Chromium and WebKit blink at 500 ms; Windows' default `GetCaretBlinkTime` is 530 ms.
pub const CARET_BLINK_INTERVAL: Duration = Duration::from_millis(500);

pub(crate) struct CaretBlink {
    visible: Signal<bool>,
    epoch: Cell<Duration>,
    restart_pending: Cell<bool>,
    active: Cell<bool>,
}

impl Default for CaretBlink {
    fn default() -> Self {
        Self {
            visible: Signal::new(true),
            epoch: Cell::new(Duration::ZERO),
            restart_pending: Cell::new(false),
            active: Cell::new(false),
        }
    }
}

impl CaretBlink {
    /// Current phase; call inside a tracked build so the widget rebuilds when it toggles.
    pub(crate) fn tracked_visible(&self) -> bool {
        self.visible.get()
    }

    /// Records that the focused widget draws a caret, which keeps the blink running.
    pub(crate) fn mark_active(&self) {
        self.active.set(true);
    }

    /// Shows the caret now and restarts the blink cycle from the next clock reading.
    ///
    /// `keep_active` is `false` on a focus change: the newly focused widget re-arms the blink by
    /// asking for a caret when it rebuilds.
    pub(crate) fn restart(&self, keep_active: bool) {
        self.restart_pending.set(true);
        if !keep_active {
            self.active.set(false);
        }
        if !self.visible.get() {
            self.visible.set(true);
        }
    }

    /// Updates the phase for `now`; returns `true` when it toggled.
    pub(crate) fn advance(&self, now: Duration) -> bool {
        if self.restart_pending.replace(false) {
            self.epoch.set(now);
        }
        let visible = !self.active.get() || phase(now.saturating_sub(self.epoch.get())) % 2 == 0;
        if visible == self.visible.get() {
            return false;
        }
        self.visible.set(visible);
        true
    }

    /// Next instant the phase toggles, or `None` while no focused widget draws a caret.
    pub(crate) fn next_deadline(&self, now: Duration) -> Option<Duration> {
        if !self.active.get() {
            return None;
        }
        if self.restart_pending.get() {
            return Some(now + CARET_BLINK_INTERVAL);
        }
        let epoch = self.epoch.get();
        let next = phase(now.saturating_sub(epoch)) + 1;
        Some(epoch + CARET_BLINK_INTERVAL * u32::try_from(next).unwrap_or(u32::MAX))
    }
}

fn phase(elapsed: Duration) -> u128 {
    elapsed.as_nanos() / CARET_BLINK_INTERVAL.as_nanos()
}

impl Runtime {
    /// Translates a glyph-accurate [`ParagraphLayout::caret_rect`] inside `node_id`'s content box
    /// into logical viewport coordinates (accounting for padding, ancestor scrolls, and
    /// `viewport_offset`).
    pub fn caret_rect_from_paragraph(
        &self,
        node_id: WidgetId,
        layout: &LayoutTree,
        paragraph: &ParagraphLayout,
        byte_offset: usize,
        affinity: TextLayoutAffinity,
    ) -> Option<Rect<f32>> {
        let tree = self.widget_tree()?;
        let origin = self.content_origin_in_viewport(tree, layout, node_id)?;
        let local = paragraph.caret_rect(byte_offset, affinity).rect;
        Some(Rect::new(
            origin.0 + local.x,
            origin.1 + local.y,
            local.width.max(1.0),
            local.height.max(1.0),
        ))
    }

    /// Translates multi-line / BiDi [`ParagraphLayout::selection_rects`] inside `node_id`'s content
    /// box into logical viewport coordinates.
    pub fn selection_rects_from_paragraph(
        &self,
        node_id: WidgetId,
        layout: &LayoutTree,
        paragraph: &ParagraphLayout,
        range: Range<usize>,
    ) -> Vec<Rect<f32>> {
        let Some(tree) = self.widget_tree() else {
            return Vec::new();
        };
        let Some(origin) = self.content_origin_in_viewport(tree, layout, node_id) else {
            return Vec::new();
        };
        paragraph
            .selection_rects(range)
            .into_iter()
            .map(|seg| {
                Rect::new(
                    origin.0 + seg.rect.x,
                    origin.1 + seg.rect.y,
                    seg.rect.width,
                    seg.rect.height,
                )
            })
            .collect()
    }

    /// Queries the glyph-accurate IME caret rectangle in logical viewport coordinates for the
    /// currently focused editable widget using `text_engine` instead of fixed-width estimation.
    pub fn ime_caret_rect_with_layout(
        &self,
        layout: &LayoutTree,
        text_engine: &dyn TextLayoutEngine,
    ) -> Option<Rect<f32>> {
        let extracted = self.extract_focused_paragraph(layout, text_engine)?;
        let local = extracted
            .paragraph
            .caret_rect(extracted.cursor_byte, TextLayoutAffinity::Downstream)
            .rect;
        Some(Rect::new(
            extracted.origin.0 + local.x,
            extracted.origin.1 + local.y,
            local.width.max(1.0),
            local.height.max(1.0),
        ))
    }

    /// Queries glyph-accurate, BiDi-aware IME selection highlight rectangles in logical viewport
    /// coordinates for the currently focused editable widget using `text_engine`.
    pub fn ime_selection_rects_with_layout(
        &self,
        layout: &LayoutTree,
        text_engine: &dyn TextLayoutEngine,
    ) -> Vec<Rect<f32>> {
        let Some(extracted) = self.extract_focused_paragraph(layout, text_engine) else {
            return Vec::new();
        };
        let Some((sel_start, sel_end)) = extracted.selection_range else {
            return Vec::new();
        };
        extracted
            .paragraph
            .selection_rects(sel_start..sel_end)
            .into_iter()
            .map(|seg| {
                Rect::new(
                    extracted.origin.0 + seg.rect.x,
                    extracted.origin.1 + seg.rect.y,
                    seg.rect.width,
                    seg.rect.height,
                )
            })
            .collect()
    }

    fn content_origin_in_viewport(
        &self,
        tree: &WidgetTree,
        layout: &LayoutTree,
        node_id: WidgetId,
    ) -> Option<(f32, f32)> {
        let widget = tree.get(node_id)?;
        let geom = layout.geometry(node_id)?;
        let pad = widget.style().and_then(|s| s.padding).unwrap_or_default();
        let (dx, dy) = self.viewport_translation_for_node(tree, node_id);
        Some((geom.rect.x + pad.left + dx, geom.rect.y + pad.top + dy))
    }

    fn extract_focused_paragraph(
        &self,
        layout: &LayoutTree,
        text_engine: &dyn TextLayoutEngine,
    ) -> Option<FocusedParagraphLayout> {
        let focused_id = self.focused_widget?;
        let tree = self.widget_tree()?;
        let caret_id = find_caret_node(tree, focused_id)?;
        let content_root = resolve_styled_container(tree, focused_id);
        let origin = self.content_origin_in_viewport(tree, layout, content_root)?;
        let root_style = tree.get(content_root).and_then(|w| w.style());
        let line_gap = match root_style.and_then(|s| s.layout.as_ref()) {
            Some(LayoutMode::Flex(flex)) if flex.direction == FlexDirection::Column => flex.gap,
            _ => 0.0,
        };
        let semantic_empty = tree
            .get(focused_id)
            .and_then(|w| w.semantics())
            .and_then(|s| s.value.as_deref())
            .is_some_and(str::is_empty);

        let mut collector = FocusedTextCollector {
            tree,
            caret_id,
            semantic_empty,
            seen_caret: false,
            cursor_byte: 0,
            total_bytes: 0,
            spans: Vec::new(),
            selection_range: None,
            base_font_size: DEFAULT_LAYOUT_FONT_SIZE,
            base_font_family: None,
            line_height_ratio: DEFAULT_LINE_HEIGHT_RATIO,
        };
        collector.visit(focused_id, None, 0, 1);

        let spec = ParagraphSpec {
            spans: collector.spans,
            font_size: collector.base_font_size,
            font_family: collector.base_font_family,
            line_height_ratio: collector.line_height_ratio,
            wrap: WrapMode::None,
            line_gap,
            ..ParagraphSpec::default()
        };
        let paragraph = text_engine.layout_paragraph(&spec);
        Some(FocusedParagraphLayout {
            origin,
            paragraph,
            cursor_byte: collector.cursor_byte,
            selection_range: collector.selection_range,
        })
    }
}

struct FocusedParagraphLayout {
    origin: (f32, f32),
    paragraph: std::sync::Arc<ParagraphLayout>,
    cursor_byte: usize,
    selection_range: Option<(usize, usize)>,
}

struct FocusedTextCollector<'a> {
    tree: &'a WidgetTree,
    caret_id: WidgetId,
    semantic_empty: bool,
    seen_caret: bool,
    cursor_byte: usize,
    total_bytes: usize,
    spans: Vec<RichSpanSpec>,
    selection_range: Option<(usize, usize)>,
    base_font_size: f32,
    base_font_family: Option<String>,
    line_height_ratio: f32,
}

impl FocusedTextCollector<'_> {
    fn record_style(&mut self, style: Option<&Style>) {
        if let Some(fs) = style
            .and_then(|s| s.font_size)
            .filter(|v| v.is_finite() && *v > 0.0)
        {
            self.base_font_size = fs;
        }
        if self.base_font_family.is_none()
            && let Some(fam) = style.and_then(|s| s.font_family.clone())
        {
            self.base_font_family = Some(fam);
        }
        if let Some(lh) = style
            .and_then(|s| s.line_height)
            .filter(|v| v.is_finite() && *v > 0.5)
        {
            self.line_height_ratio = lh;
        }
    }

    fn push_span(&mut self, span: RichSpanSpec, selected: bool) {
        let start = self.total_bytes;
        let len = span.text.len();
        self.total_bytes += len;
        if !self.seen_caret {
            self.cursor_byte = self.total_bytes;
        }
        if selected && len > 0 {
            let end = self.total_bytes;
            self.selection_range = Some(match self.selection_range {
                Some((s, e)) => (s.min(start), e.max(end)),
                None => (start, end),
            });
        }
        self.spans.push(span);
    }

    fn visit(
        &mut self,
        id: WidgetId,
        parent_dir: Option<FlexDirection>,
        sibling_idx: usize,
        sibling_count: usize,
    ) {
        if id == self.caret_id {
            self.seen_caret = true;
            return;
        }
        let Some(widget) = self.tree.get(id) else {
            return;
        };
        match widget.kind() {
            WidgetKind::Component => {
                let children = widget.children();
                for (i, &c) in children.iter().enumerate() {
                    self.visit(c, parent_dir, i, children.len());
                }
            }
            WidgetKind::Container => {
                let dir = match widget.style().and_then(|s| s.layout.as_ref()) {
                    Some(LayoutMode::Flex(flex)) => Some(flex.direction),
                    _ => None,
                };
                let is_col = dir == Some(FlexDirection::Column);
                let children = widget.children();
                for (i, &c) in children.iter().enumerate() {
                    if is_col && i > 0 {
                        self.push_span(RichSpanSpec::plain("\n"), false);
                    }
                    self.visit(c, dir, i, children.len());
                }
            }
            WidgetKind::Text(text) => {
                if is_skip_text(
                    text,
                    widget.style(),
                    parent_dir,
                    sibling_idx,
                    sibling_count,
                    self.seen_caret,
                    self.total_bytes == 0,
                    self.semantic_empty,
                ) {
                    return;
                }
                self.record_style(widget.style());
                self.push_span(RichSpanSpec::plain(text.clone()), false);
            }
            WidgetKind::RichText(spans) => {
                self.record_style(widget.style());
                for span in spans {
                    if span.text.is_empty() {
                        continue;
                    }
                    let selected = span.style.background_color.is_some_and(|bg| bg.a > 0);
                    self.push_span(RichSpanSpec::from_text_span(span), selected);
                }
            }
            _ => {}
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn is_skip_text(
    text: &str,
    style: Option<&Style>,
    parent_dir: Option<FlexDirection>,
    sibling_idx: usize,
    sibling_count: usize,
    seen_caret: bool,
    empty_before: bool,
    semantic_empty: bool,
) -> bool {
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
    if seen_caret && empty_before {
        if semantic_empty || style.and_then(|s| s.text_modifiers).is_some_and(|m| m.dim) {
            return true;
        }
        if let Some(color) = style.and_then(|s| s.color)
            && (color == ThemeTokens::dark().text_muted || color == ThemeTokens::light().text_muted)
        {
            return true;
        }
    }
    false
}

fn find_caret_node(tree: &WidgetTree, root_id: WidgetId) -> Option<WidgetId> {
    let w = tree.get(root_id)?;
    if w.style().and_then(|s| s.caret_shape).is_some() {
        return Some(root_id);
    }
    for &child in w.children() {
        if let Some(found) = find_caret_node(tree, child) {
            return Some(found);
        }
    }
    None
}

fn resolve_styled_container(tree: &WidgetTree, root_id: WidgetId) -> WidgetId {
    let Some(w) = tree.get(root_id) else {
        return root_id;
    };
    if matches!(w.kind(), WidgetKind::Component)
        && let Some(&first) = w.children().first()
    {
        return first;
    }
    root_id
}
