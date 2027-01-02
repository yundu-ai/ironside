use std::sync::Arc;

use ironside_core::geometry::Size;
use ironside_core::rich_text::{TextSpan, rich_text_plain};
use ironside_core::style::Style;
pub use ironside_core::text::{
    FallbackTextLayoutEngine, FixedCellTextLayoutEngine, ParagraphLayout, ParagraphSpec,
    RichSpanSpec, ShapedParagraph, TextLayoutAffinity, TextLayoutEngine, TextLayoutProvider,
    WrapMode, active_text_layout_engine, reset_active_text_layout_engine,
    set_active_text_layout_engine, with_scoped_text_layout_engine,
};

/// Measures text in logical coordinates, decoupling layout from concrete font or terminal backends.
pub trait TextMeasurer {
    fn measure(&self, text: &str, style: Option<&Style>, max_width: Option<f32>) -> Size<f32>;

    /// Measures a multi-style inline rich text paragraph with per-span bold/italic/monospace/size
    /// attributes so Taffy layout matches multi-span shaping & line-wrapping height 1:1.
    fn measure_rich_text(
        &self,
        spans: &[TextSpan],
        style: Option<&Style>,
        max_width: Option<f32>,
    ) -> Size<f32> {
        self.measure(&rich_text_plain(spans), style, max_width)
    }

    /// Optional metrics fingerprint used by `LayoutTree` to retain or invalidate cached text
    /// measurements across computes. Defaults to `None` (remeasure every pass).
    fn metrics_fingerprint(&self) -> Option<u64> {
        None
    }

    /// Optionally exposes an underlying glyph-accurate [`TextLayoutEngine`] sharing the same
    /// font or terminal cell metrics.
    fn as_text_layout_engine(&self) -> Option<&dyn TextLayoutEngine> {
        None
    }
}

/// Shapes `spec` using the currently active [`TextLayoutEngine`] (thread-local scoped override,
/// then process-wide registered backend such as GPU or Terminal, else [`FallbackTextLayoutEngine`]).
pub fn shape_paragraph(spec: &ParagraphSpec) -> Arc<ShapedParagraph> {
    active_text_layout_engine().layout_paragraph(spec)
}

/// Shapes `spec` preferring any registered/scoped [`TextLayoutEngine`], then an explicit
/// `measurer`'s [`TextMeasurer::as_text_layout_engine`], and finally [`FallbackTextLayoutEngine`].
pub fn shape_paragraph_for_measurer(
    spec: &ParagraphSpec,
    measurer: Option<&dyn TextMeasurer>,
) -> Arc<ShapedParagraph> {
    let active = active_text_layout_engine();
    let fallback_fp = TextLayoutEngine::metrics_fingerprint(&FallbackTextLayoutEngine::new());
    if TextLayoutEngine::metrics_fingerprint(active.as_ref()) != fallback_fp {
        return active.layout_paragraph(spec);
    }
    if let Some(engine) = measurer.and_then(TextMeasurer::as_text_layout_engine) {
        return engine.layout_paragraph(spec);
    }
    active.layout_paragraph(spec)
}

/// Adapts any [`TextLayoutEngine`] (or the dynamically active global/scoped engine) to
/// [`TextMeasurer`] so `LayoutTree`, `SceneBuilder`, and interactive widgets share identical
/// glyph geometry.
#[derive(Clone, Default)]
pub struct TextLayoutMeasurer {
    engine: Option<Arc<dyn TextLayoutEngine>>,
}

impl TextLayoutMeasurer {
    /// Creates a measurer backed by an explicit [`TextLayoutEngine`].
    pub fn new(engine: Arc<dyn TextLayoutEngine>) -> Self {
        Self {
            engine: Some(engine),
        }
    }

    /// Creates a measurer that dynamically resolves [`active_text_layout_engine`] on each call.
    pub fn active() -> Self {
        Self { engine: None }
    }

    fn resolve_engine(&self) -> Arc<dyn TextLayoutEngine> {
        self.engine
            .as_ref()
            .map(Arc::clone)
            .unwrap_or_else(active_text_layout_engine)
    }
}

impl TextLayoutEngine for TextLayoutMeasurer {
    fn metrics_fingerprint(&self) -> Option<u64> {
        TextLayoutEngine::metrics_fingerprint(self.resolve_engine().as_ref())
    }

    fn layout_paragraph(&self, spec: &ParagraphSpec) -> Arc<ParagraphLayout> {
        self.resolve_engine().layout_paragraph(spec)
    }
}

impl TextMeasurer for TextLayoutMeasurer {
    fn metrics_fingerprint(&self) -> Option<u64> {
        TextLayoutEngine::metrics_fingerprint(self.resolve_engine().as_ref())
    }

    fn measure(&self, text: &str, style: Option<&Style>, max_width: Option<f32>) -> Size<f32> {
        if text.is_empty() {
            return Size::zero();
        }
        let spec = ParagraphSpec::from_style(text, style, max_width);
        self.resolve_engine().layout_paragraph(&spec).size()
    }

    fn as_text_layout_engine(&self) -> Option<&dyn TextLayoutEngine> {
        self.engine.as_deref()
    }
}

const DEFAULT_CHAR_WIDTH_RATIO: f32 = 0.6;
const DEFAULT_LINE_HEIGHT_RATIO: f32 = 1.5;
pub(crate) const DEFAULT_FONT_SIZE: f32 = 14.0;

/// Truncates a single line of `text` to fit within `max_width` using `measurer`, appending `'…'`
/// when truncation occurs.
pub fn truncate_with_ellipsis(
    text: &str,
    max_width: f32,
    font_size: f32,
    letter_spacing: f32,
    measurer: &dyn TextMeasurer,
) -> String {
    let single_line = text.lines().next().unwrap_or("");
    if !max_width.is_finite() || max_width <= 0.0 || single_line.is_empty() {
        return String::new();
    }
    let spacing = if letter_spacing.is_finite() {
        letter_spacing.max(0.0)
    } else {
        0.0
    };
    let measure_style = Style {
        font_size: Some(font_size),
        ..Style::default()
    };
    let width_of = |s: &str| -> f32 {
        let base = measurer.measure(s, Some(&measure_style), None).width;
        let count = s.chars().count();
        base + spacing * count.saturating_sub(1) as f32
    };
    if width_of(single_line) <= max_width {
        return single_line.to_string();
    }
    let ellipsis = "…";
    if width_of(ellipsis) > max_width {
        return String::new();
    }
    // Binary search over UTF-8 char boundary offsets to avoid O(N^2) measurement calls.
    let mut boundaries: Vec<usize> = single_line.char_indices().map(|(i, _)| i).collect();
    boundaries.push(single_line.len());
    let mut lo = 0usize;
    let mut hi = boundaries.len() - 1;
    let mut best_end = 0usize;
    let mut probe = String::with_capacity(single_line.len() + ellipsis.len());
    while lo <= hi {
        let mid = lo + (hi - lo) / 2;
        let end = boundaries[mid];
        probe.clear();
        probe.push_str(&single_line[..end]);
        probe.push_str(ellipsis);
        if width_of(&probe) <= max_width {
            best_end = end;
            lo = mid + 1;
        } else {
            if mid == 0 {
                break;
            }
            hi = mid - 1;
        }
    }
    let mut out = String::with_capacity(best_end + ellipsis.len());
    out.push_str(&single_line[..best_end]);
    out.push_str(ellipsis);
    out
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum MetricsMode {
    Proportional,
    Fixed { char_width: f32, line_height: f32 },
}

/// Decorator scaling measured text font sizes by an [`AccessibilityPreferences`] `font_scale`
/// (`0.8x..=2.0x`) so elastic layouts grow cleanly under Dynamic Type without clipping (ADR-0040).
pub struct ScaledTextMeasurer<'a> {
    inner: &'a dyn TextMeasurer,
    font_scale: f32,
}

impl<'a> ScaledTextMeasurer<'a> {
    pub fn new(inner: &'a dyn TextMeasurer, font_scale: f32) -> Self {
        let clamped = if font_scale.is_finite() {
            font_scale.clamp(
                ironside_core::a11y::FONT_SCALE_MIN,
                ironside_core::a11y::FONT_SCALE_MAX,
            )
        } else {
            1.0
        };
        Self {
            inner,
            font_scale: clamped,
        }
    }

    pub const fn font_scale(&self) -> f32 {
        self.font_scale
    }
}

impl TextMeasurer for ScaledTextMeasurer<'_> {
    fn measure(&self, text: &str, style: Option<&Style>, max_width: Option<f32>) -> Size<f32> {
        if (self.font_scale - 1.0).abs() <= 1e-4 {
            return self.inner.measure(text, style, max_width);
        }
        let mut scaled = style.cloned().unwrap_or_else(Style::empty);
        let base = scaled
            .font_size
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(14.0);
        scaled.font_size = Some(base * self.font_scale);
        self.inner.measure(text, Some(&scaled), max_width)
    }

    fn metrics_fingerprint(&self) -> Option<u64> {
        let base = self.inner.metrics_fingerprint()?;
        Some(base ^ u64::from(self.font_scale.to_bits()).wrapping_mul(0x9e37_79b9_7f4a_7c15))
    }
}

/// Deterministic monospace `TextMeasurer` for offline tests and benchmarks.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonospaceTextMeasurer {
    mode: MetricsMode,
}

impl MonospaceTextMeasurer {
    /// Creates a proportional measurer defaulting to font size `14.0` (`0.6` char width ratio, `1.5` line height ratio).
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a fixed-cell measurer that ignores `Style::font_size`.
    pub fn fixed(char_width: f32, line_height: f32) -> Self {
        Self {
            mode: MetricsMode::Fixed {
                char_width: char_width.max(0.0),
                line_height: line_height.max(0.0),
            },
        }
    }

    fn cell_metrics(&self, style: Option<&Style>) -> (f32, f32) {
        match self.mode {
            MetricsMode::Proportional => {
                let font_size = style
                    .and_then(|s| s.font_size)
                    .filter(|fs| fs.is_finite() && *fs > 0.0)
                    .unwrap_or(DEFAULT_FONT_SIZE);
                (
                    font_size * DEFAULT_CHAR_WIDTH_RATIO,
                    font_size * DEFAULT_LINE_HEIGHT_RATIO,
                )
            }
            MetricsMode::Fixed {
                char_width,
                line_height,
            } => (char_width, line_height),
        }
    }
}

impl Default for MonospaceTextMeasurer {
    fn default() -> Self {
        Self {
            mode: MetricsMode::Proportional,
        }
    }
}

impl TextLayoutEngine for MonospaceTextMeasurer {
    fn metrics_fingerprint(&self) -> Option<u64> {
        TextMeasurer::metrics_fingerprint(self)
    }

    fn layout_paragraph(&self, spec: &ParagraphSpec) -> Arc<ParagraphLayout> {
        match self.mode {
            MetricsMode::Proportional => FallbackTextLayoutEngine::new().layout_paragraph(spec),
            MetricsMode::Fixed {
                char_width,
                line_height,
            } => {
                FixedCellTextLayoutEngine::new(char_width, Some(line_height)).layout_paragraph(spec)
            }
        }
    }
}

impl TextMeasurer for MonospaceTextMeasurer {
    fn metrics_fingerprint(&self) -> Option<u64> {
        Some(match self.mode {
            MetricsMode::Proportional => 1,
            MetricsMode::Fixed {
                char_width,
                line_height,
            } => {
                let lo = u64::from(char_width.to_bits());
                let hi = u64::from(line_height.to_bits()) << 32;
                (hi | lo) ^ 0xA5A5_5A5A_u64
            }
        })
    }

    fn as_text_layout_engine(&self) -> Option<&dyn TextLayoutEngine> {
        Some(self)
    }

    fn measure(&self, text: &str, style: Option<&Style>, max_width: Option<f32>) -> Size<f32> {
        if text.is_empty() {
            return Size::zero();
        }

        let (char_width, line_height) = self.cell_metrics(style);
        let max_chars = max_width
            .filter(|w| w.is_finite())
            .filter(|_| char_width > 0.0)
            .map(|w| ((w.max(0.0) / char_width + 1e-4).floor() as usize).max(1));

        let mut total_lines: usize = 0;
        let mut max_line_chars: usize = 0;

        for raw_line in text.split('\n') {
            let line = raw_line.strip_suffix('\r').unwrap_or(raw_line);
            let (lines, widest) = match max_chars {
                Some(limit) => wrap_paragraph(line, limit),
                None => (1, line.chars().count()),
            };
            total_lines += lines;
            max_line_chars = max_line_chars.max(widest);
        }

        Size::new(
            max_line_chars as f32 * char_width,
            total_lines as f32 * line_height,
        )
    }
}

fn wrap_paragraph(paragraph: &str, max_chars: usize) -> (usize, usize) {
    debug_assert!(max_chars >= 1);

    let total_chars = paragraph.chars().count();
    if total_chars == 0 {
        return (1, 0);
    }
    if total_chars <= max_chars {
        return (1, total_chars);
    }

    let mut lines: usize = 0;
    let mut max_line_chars: usize = 0;
    let mut current_len: usize = 0;
    let mut saw_word = false;

    for word in paragraph.split_whitespace() {
        saw_word = true;
        let word_len = word.chars().count();

        if current_len == 0 {
            place_word(
                word_len,
                max_chars,
                &mut lines,
                &mut max_line_chars,
                &mut current_len,
            );
        } else if current_len + 1 + word_len <= max_chars {
            current_len += 1 + word_len;
        } else {
            lines += 1;
            max_line_chars = max_line_chars.max(current_len);
            current_len = 0;
            place_word(
                word_len,
                max_chars,
                &mut lines,
                &mut max_line_chars,
                &mut current_len,
            );
        }
    }

    if !saw_word {
        let ws_lines = total_chars.div_ceil(max_chars);
        return (ws_lines, total_chars.min(max_chars));
    }

    if current_len > 0 {
        lines += 1;
        max_line_chars = max_line_chars.max(current_len);
    }

    (lines, max_line_chars)
}

fn place_word(
    word_len: usize,
    max_chars: usize,
    lines: &mut usize,
    max_line_chars: &mut usize,
    current_len: &mut usize,
) {
    if word_len <= max_chars {
        *current_len = word_len;
    } else {
        let full_lines = (word_len - 1) / max_chars;
        *lines += full_lines;
        *max_line_chars = (*max_line_chars).max(max_chars);
        *current_len = word_len - full_lines * max_chars;
    }
}
