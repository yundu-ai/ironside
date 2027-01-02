//! Backend-agnostic glyph-accurate rich-text paragraph layout protocol (ADR-0036).

mod fallback;
mod line_builder;
mod query;
mod spec;
#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::ops::Range;
use std::sync::{Arc, OnceLock, RwLock};

use crate::geometry::Point;
use crate::style::{FontWeight, Style};

use super::TextAlign;

pub use fallback::{FallbackTextLayoutEngine, FixedCellTextLayoutEngine};
pub use spec::{
    Affinity, BaseDirection, CaretRect, DEFAULT_LAYOUT_FONT_SIZE, DEFAULT_LINE_HEIGHT_RATIO,
    GlyphClusterBox, GlyphRunBox, HitTestResult, LineBox, ParagraphAlign, ParagraphLayout,
    ParagraphSpec, RichSpanSpec, SelectionRect, ShapedParagraph, TextLayoutAffinity, WrapMode,
};
use spec::{sanitize_positive, sanitize_ratio};

/// Alias for [`LineBox`] matching ADR-0036 terminology.
pub type LineMetrics = LineBox;
/// Alias for [`HitTestResult`] matching ADR-0036 terminology.
pub type TextHitResult = HitTestResult;
/// Alias for [`RichSpanSpec`] matching ADR-0036 terminology.
pub type ParagraphSpan = RichSpanSpec;

/// Inline placeholder box anchored inside a [`ParagraphSpec`] (e.g. inline icon, chip, or badge).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct InlineBox {
    pub id: u64,
    /// UTF-8 byte offset within the concatenated paragraph text where the box is anchored.
    pub byte_index: usize,
    pub width: f32,
    pub height: f32,
    /// Offset relative to the line baseline (positive moves upward).
    pub baseline_offset: f32,
}

impl From<TextAlign> for ParagraphAlign {
    fn from(value: TextAlign) -> Self {
        match value {
            TextAlign::Left => Self::Left,
            TextAlign::Center => Self::Center,
            TextAlign::Right => Self::Right,
            TextAlign::Justify => Self::Justify,
        }
    }
}

impl ParagraphSpec {
    /// Attaches inline placeholder boxes anchored within this paragraph.
    pub fn inline_boxes(mut self, boxes: Vec<InlineBox>) -> Self {
        self.inline_boxes = boxes;
        self
    }

    /// Constructs a plain-text [`ParagraphSpec`] inheriting typography fields from a widget [`Style`].
    pub fn from_style(
        text: impl Into<String>,
        style: Option<&Style>,
        max_width: Option<f32>,
    ) -> Self {
        let mut spec = Self::plain(text, DEFAULT_LAYOUT_FONT_SIZE);
        spec.apply_style(style, max_width);
        spec
    }

    /// Applies typography fields from an optional widget [`Style`] and layout width constraint.
    pub fn apply_style(&mut self, style: Option<&Style>, max_width: Option<f32>) {
        if let Some(s) = style {
            if let Some(fs) = s.font_size.filter(|v| v.is_finite() && *v > 0.0) {
                self.font_size = fs;
            }
            if s.font_family.is_some() {
                self.font_family = s.font_family.clone();
            }
            if let Some(weight) = s.font_weight {
                self.font_weight = weight;
            } else if s.text_modifiers.is_some_and(|m| m.bold) {
                self.font_weight = FontWeight::Bold;
            }
            if s.text_modifiers.is_some_and(|m| m.italic) {
                self.italic = true;
            }
            if let Some(lh) = s.line_height.filter(|v| v.is_finite() && *v > 0.5) {
                self.line_height_ratio = lh;
            }
            if let Some(ls) = s.letter_spacing.filter(|v| v.is_finite()) {
                self.letter_spacing = ls;
            }
            if let Some(align) = s.text_align {
                self.align = ParagraphAlign::from(align);
            }
        }
        if style.is_some_and(Style::is_single_line_text) {
            self.max_width = None;
            self.wrap = WrapMode::None;
            return;
        }
        self.max_width = max_width.filter(|w| w.is_finite() && *w > 0.0);
        if self.max_width.is_some() {
            if self.wrap == WrapMode::None {
                self.wrap = WrapMode::WordOrGlyph;
            }
        } else {
            self.wrap = WrapMode::None;
        }
    }
}

/// ADR-0036 provider interface shaping a [`ParagraphSpec`] into an immutable [`ShapedParagraph`].
///
/// Implemented automatically for every [`TextLayoutEngine`].
pub trait TextLayoutProvider: Send + Sync {
    fn shape_paragraph(&self, spec: &ParagraphSpec) -> Arc<ShapedParagraph>;

    fn metrics_fingerprint(&self) -> Option<u64> {
        None
    }
}

impl<T: TextLayoutEngine + ?Sized> TextLayoutProvider for T {
    fn shape_paragraph(&self, spec: &ParagraphSpec) -> Arc<ShapedParagraph> {
        self.layout_paragraph(spec)
    }

    fn metrics_fingerprint(&self) -> Option<u64> {
        TextLayoutEngine::metrics_fingerprint(self)
    }
}

/// Backend-agnostic rich-text paragraph layout engine implemented by GPU, Software, Terminal,
/// and deterministic fallback backends.
pub trait TextLayoutEngine: Send + Sync {
    /// Shapes and lays out `spec` into an immutable, `Arc`-shared [`ParagraphLayout`].
    fn layout_paragraph(&self, spec: &ParagraphSpec) -> Arc<ParagraphLayout>;

    /// Optional metrics fingerprint for cache invalidation when font sets change.
    fn metrics_fingerprint(&self) -> Option<u64> {
        None
    }

    fn hit_test_point(&self, layout: &ParagraphLayout, point: Point<f32>) -> HitTestResult {
        layout.hit_test_point(point)
    }

    fn caret_rect(
        &self,
        layout: &ParagraphLayout,
        byte_offset: usize,
        affinity: TextLayoutAffinity,
    ) -> CaretRect {
        layout.caret_rect(byte_offset, affinity)
    }

    fn selection_rects(&self, layout: &ParagraphLayout, range: Range<usize>) -> Vec<SelectionRect> {
        layout.selection_rects(range)
    }

    fn move_vertically(
        &self,
        layout: &ParagraphLayout,
        byte_offset: usize,
        preferred_x: f32,
        delta_lines: i32,
    ) -> usize {
        layout.move_vertically(byte_offset, preferred_x, delta_lines)
    }
}

static GLOBAL_TEXT_LAYOUT_ENGINE: OnceLock<RwLock<Option<Arc<dyn TextLayoutEngine>>>> =
    OnceLock::new();

thread_local! {
    static SCOPED_TEXT_LAYOUT_ENGINE: RefCell<Option<Arc<dyn TextLayoutEngine>>> =
        const { RefCell::new(None) };
}

fn global_engine_slot() -> &'static RwLock<Option<Arc<dyn TextLayoutEngine>>> {
    GLOBAL_TEXT_LAYOUT_ENGINE.get_or_init(|| RwLock::new(None))
}

/// Returns the active [`TextLayoutEngine`], checking thread-local scope override first,
/// then the process-wide registered engine, and finally [`FallbackTextLayoutEngine`].
pub fn active_text_layout_engine() -> Arc<dyn TextLayoutEngine> {
    if let Some(scoped) = SCOPED_TEXT_LAYOUT_ENGINE.with(|cell| cell.borrow().clone()) {
        return scoped;
    }
    if let Ok(guard) = global_engine_slot().read()
        && let Some(engine) = guard.as_ref()
    {
        return Arc::clone(engine);
    }
    Arc::new(FallbackTextLayoutEngine::new())
}

/// Registers the process-wide active [`TextLayoutEngine`] (e.g. GPU or Terminal backend).
pub fn set_active_text_layout_engine(engine: Arc<dyn TextLayoutEngine>) {
    if let Ok(mut guard) = global_engine_slot().write() {
        *guard = Some(engine);
    }
}

/// Clears the process-wide active [`TextLayoutEngine`], restoring [`FallbackTextLayoutEngine`].
pub fn reset_active_text_layout_engine() {
    if let Ok(mut guard) = global_engine_slot().write() {
        *guard = None;
    }
}

/// Runs `f` with a thread-local [`TextLayoutEngine`] override, automatically restoring the
/// previous thread-local binding on exit (including panics).
pub fn with_scoped_text_layout_engine<R>(
    engine: Arc<dyn TextLayoutEngine>,
    f: impl FnOnce() -> R,
) -> R {
    struct Guard {
        prev: Option<Arc<dyn TextLayoutEngine>>,
    }
    impl Drop for Guard {
        fn drop(&mut self) {
            SCOPED_TEXT_LAYOUT_ENGINE.with(|cell| {
                *cell.borrow_mut() = self.prev.take();
            });
        }
    }
    let prev = SCOPED_TEXT_LAYOUT_ENGINE.with(|cell| cell.borrow_mut().replace(engine));
    let _guard = Guard { prev };
    f()
}
