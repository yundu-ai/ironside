//! Paragraph layout specification and immutable geometric output data models (ADR-0036).

use crate::geometry::{Rect, Size};
use crate::rich_text::TextSpan;
use crate::style::{Color, FontWeight};

use super::super::bidi::TextDirection;

/// Default line height multiplier used when a specification does not override it.
pub const DEFAULT_LINE_HEIGHT_RATIO: f32 = 1.4;
/// Default logical font size used when a specification receives a non-positive size.
pub const DEFAULT_LAYOUT_FONT_SIZE: f32 = 14.0;

/// Alias for [`TextLayoutAffinity`] matching ADR-0036 terminology.
pub type Affinity = TextLayoutAffinity;
/// Alias for [`ParagraphLayout`] matching ADR-0036 terminology.
pub type ShapedParagraph = ParagraphLayout;

/// Line wrapping mode for a [`ParagraphSpec`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum WrapMode {
    None,
    #[default]
    Word,
    WordOrGlyph,
    Glyph,
}

/// Horizontal alignment for a [`ParagraphSpec`], supporting logical RTL-aware `Start`/`End`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ParagraphAlign {
    #[default]
    Start,
    Center,
    End,
    Left,
    Right,
    Justify,
}

/// Paragraph base direction resolution for UAX #9 BiDi shaping.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum BaseDirection {
    #[default]
    Auto,
    Ltr,
    Rtl,
}

/// Caret affinity at soft-wrap or BiDi run boundaries.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum TextLayoutAffinity {
    /// Attached to the preceding glyph / trailing edge of the previous soft-wrapped line.
    Upstream,
    /// Attached to the following glyph / leading edge of the current soft-wrapped line.
    #[default]
    Downstream,
}

/// A single styled run inside a [`ParagraphSpec`].
#[derive(Debug, Clone, PartialEq)]
pub struct RichSpanSpec {
    pub text: String,
    pub font_size: Option<f32>,
    pub font_family: Option<String>,
    pub font_weight: Option<FontWeight>,
    pub italic: bool,
    pub color: Option<Color>,
    pub background_color: Option<Color>,
    pub underline: bool,
    pub strikethrough: bool,
    pub letter_spacing: Option<f32>,
    pub line_height_ratio: Option<f32>,
    pub baseline_offset: f32,
}

impl RichSpanSpec {
    pub fn plain(text: impl Into<String>) -> Self {
        Self {
            text: text.into(),
            font_size: None,
            font_family: None,
            font_weight: None,
            italic: false,
            color: None,
            background_color: None,
            underline: false,
            strikethrough: false,
            letter_spacing: None,
            line_height_ratio: None,
            baseline_offset: 0.0,
        }
    }

    /// Converts a widget [`TextSpan`] into a layout [`RichSpanSpec`].
    pub fn from_text_span(span: &TextSpan) -> Self {
        Self {
            text: span.text.clone(),
            font_size: span.style.font_size,
            font_family: span.style.monospace.then(|| "monospace".to_string()),
            font_weight: span.style.bold.then_some(FontWeight::Bold),
            italic: span.style.italic,
            color: span.style.color,
            background_color: span.style.background_color,
            underline: span.style.underline,
            strikethrough: span.style.strikethrough,
            letter_spacing: None,
            line_height_ratio: None,
            baseline_offset: 0.0,
        }
    }

    pub fn font_size(mut self, size: f32) -> Self {
        self.font_size = Some(size);
        self
    }

    pub fn font_family(mut self, family: impl Into<String>) -> Self {
        self.font_family = Some(family.into());
        self
    }

    pub fn font_weight(mut self, weight: FontWeight) -> Self {
        self.font_weight = Some(weight);
        self
    }

    pub fn bold(mut self) -> Self {
        self.font_weight = Some(FontWeight::Bold);
        self
    }

    pub fn italic(mut self) -> Self {
        self.italic = true;
        self
    }

    pub fn monospace(mut self) -> Self {
        self.font_family = Some("monospace".to_string());
        self
    }

    pub fn baseline_offset(mut self, offset: f32) -> Self {
        self.baseline_offset = offset;
        self
    }
}

/// Complete specification of a rich-text paragraph to shape and lay out.
#[derive(Debug, Clone, PartialEq)]
pub struct ParagraphSpec {
    pub spans: Vec<RichSpanSpec>,
    pub inline_boxes: Vec<super::InlineBox>,
    pub font_size: f32,
    pub font_family: Option<String>,
    pub font_weight: FontWeight,
    pub italic: bool,
    pub line_height_ratio: f32,
    pub letter_spacing: f32,
    pub max_width: Option<f32>,
    pub wrap: WrapMode,
    pub align: ParagraphAlign,
    pub base_direction: BaseDirection,
    /// Additional vertical spacing between consecutive visual lines (logical px).
    pub line_gap: f32,
}

impl Default for ParagraphSpec {
    fn default() -> Self {
        Self {
            spans: Vec::new(),
            inline_boxes: Vec::new(),
            font_size: DEFAULT_LAYOUT_FONT_SIZE,
            font_family: None,
            font_weight: FontWeight::Normal,
            italic: false,
            line_height_ratio: DEFAULT_LINE_HEIGHT_RATIO,
            letter_spacing: 0.0,
            max_width: None,
            wrap: WrapMode::None,
            align: ParagraphAlign::Start,
            base_direction: BaseDirection::Auto,
            line_gap: 0.0,
        }
    }
}

impl ParagraphSpec {
    /// Builds a single-span plain-text specification with no wrapping by default.
    pub fn plain(text: impl Into<String>, font_size: f32) -> Self {
        let fs = sanitize_positive(font_size, DEFAULT_LAYOUT_FONT_SIZE);
        Self {
            spans: vec![RichSpanSpec::plain(text)],
            font_size: fs,
            ..Self::default()
        }
    }

    /// Builds a rich-text specification from widget [`TextSpan`]s.
    pub fn from_rich_spans(spans: &[TextSpan], font_size: f32) -> Self {
        let fs = sanitize_positive(font_size, DEFAULT_LAYOUT_FONT_SIZE);
        Self {
            spans: spans.iter().map(RichSpanSpec::from_text_span).collect(),
            font_size: fs,
            ..Self::default()
        }
    }

    pub fn font_family(mut self, family: impl Into<String>) -> Self {
        self.font_family = Some(family.into());
        self
    }

    pub fn font_weight(mut self, weight: FontWeight) -> Self {
        self.font_weight = weight;
        self
    }

    pub fn italic(mut self, italic: bool) -> Self {
        self.italic = italic;
        self
    }

    pub fn line_height_ratio(mut self, ratio: f32) -> Self {
        if ratio.is_finite() && ratio > 0.5 {
            self.line_height_ratio = ratio;
        }
        self
    }

    pub fn letter_spacing(mut self, spacing: f32) -> Self {
        if spacing.is_finite() {
            self.letter_spacing = spacing;
        }
        self
    }

    pub fn max_width(mut self, width: Option<f32>) -> Self {
        self.max_width = width.filter(|w| w.is_finite() && *w > 0.0);
        if self.max_width.is_some() && self.wrap == WrapMode::None {
            self.wrap = WrapMode::WordOrGlyph;
        }
        self
    }

    pub fn wrap(mut self, wrap: WrapMode) -> Self {
        self.wrap = wrap;
        self
    }

    pub fn align(mut self, align: ParagraphAlign) -> Self {
        self.align = align;
        self
    }

    pub fn base_direction(mut self, direction: BaseDirection) -> Self {
        self.base_direction = direction;
        self
    }

    pub fn line_gap(mut self, gap: f32) -> Self {
        if gap.is_finite() && gap >= 0.0 {
            self.line_gap = gap;
        }
        self
    }

    /// Concatenates all spans into the logical UTF-8 paragraph text.
    pub fn plain_text(&self) -> String {
        let total: usize = self.spans.iter().map(|s| s.text.len()).sum();
        let mut out = String::with_capacity(total);
        for span in &self.spans {
            out.push_str(&span.text);
        }
        out
    }

    pub fn effective_font_size(&self, span: &RichSpanSpec) -> f32 {
        span.font_size
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or_else(|| sanitize_positive(self.font_size, DEFAULT_LAYOUT_FONT_SIZE))
    }

    pub fn effective_line_height_ratio(&self, span: &RichSpanSpec) -> f32 {
        span.line_height_ratio
            .filter(|v| v.is_finite() && *v > 0.5)
            .unwrap_or_else(|| sanitize_ratio(self.line_height_ratio, DEFAULT_LINE_HEIGHT_RATIO))
    }
}

/// Geometry of a single shaped grapheme (or ligature) cluster inside a [`GlyphRunBox`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GlyphClusterBox {
    pub byte_start: usize,
    pub byte_end: usize,
    pub x_start: f32,
    pub x_end: f32,
    pub direction: TextDirection,
}

impl GlyphClusterBox {
    #[inline]
    pub fn width(&self) -> f32 {
        (self.x_end - self.x_start).max(0.0)
    }
}

/// Contiguous visual run of glyphs sharing a span style and BiDi level within a [`LineBox`].
#[derive(Debug, Clone, PartialEq)]
pub struct GlyphRunBox {
    pub span_index: usize,
    pub byte_start: usize,
    pub byte_end: usize,
    pub direction: TextDirection,
    pub bidi_level: u8,
    pub x_start: f32,
    pub x_end: f32,
    pub baseline_y: f32,
    pub font_size: f32,
    pub ascent: f32,
    pub descent: f32,
    pub clusters: Vec<GlyphClusterBox>,
}

/// Geometry of a single visual line inside a [`ParagraphLayout`].
#[derive(Debug, Clone, PartialEq)]
pub struct LineBox {
    pub line_index: usize,
    pub byte_start: usize,
    pub byte_end: usize,
    pub next_line_byte_start: usize,
    pub top: f32,
    pub bottom: f32,
    pub baseline: f32,
    pub x_start: f32,
    pub width: f32,
    pub direction: TextDirection,
    pub is_hard_break: bool,
    pub runs: Vec<GlyphRunBox>,
}

impl LineBox {
    #[inline]
    pub fn height(&self) -> f32 {
        (self.bottom - self.top).max(0.0)
    }
}

/// Result of hit-testing a paragraph-local `(x, y)` coordinate.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitTestResult {
    pub byte_offset: usize,
    pub affinity: TextLayoutAffinity,
    pub line_index: usize,
    pub inside: bool,
    pub visual_x: f32,
}

/// Visual caret geometry in paragraph-local logical coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CaretRect {
    pub rect: Rect<f32>,
    pub line_index: usize,
    pub baseline: f32,
    pub direction: TextDirection,
}

/// Visual highlight rectangle for a single selection segment in paragraph-local coordinates.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SelectionRect {
    pub rect: Rect<f32>,
    pub line_index: usize,
    pub direction: TextDirection,
}

/// Immutable shaped paragraph layout shared across layout, hit testing, IME, and rendering.
#[derive(Debug, Clone, PartialEq)]
pub struct ParagraphLayout {
    pub(super) text: String,
    pub(super) size: Size<f32>,
    pub(super) first_baseline: f32,
    pub(super) base_direction: TextDirection,
    pub(super) default_line_height: f32,
    pub(super) lines: Vec<LineBox>,
}

impl ParagraphLayout {
    /// Constructs an immutable [`ParagraphLayout`] from precomputed visual [`LineBox`]es.
    pub fn from_lines(
        text: String,
        base_direction: TextDirection,
        default_line_height: f32,
        mut lines: Vec<LineBox>,
    ) -> Self {
        let safe_lh = sanitize_positive(default_line_height, DEFAULT_LAYOUT_FONT_SIZE * 1.4);
        if lines.is_empty() {
            lines.push(LineBox {
                line_index: 0,
                byte_start: 0,
                byte_end: 0,
                next_line_byte_start: 0,
                top: 0.0,
                bottom: safe_lh,
                baseline: safe_lh * 0.8,
                x_start: 0.0,
                width: 0.0,
                direction: base_direction,
                is_hard_break: false,
                runs: Vec::new(),
            });
        } else {
            for (idx, line) in lines.iter_mut().enumerate() {
                line.line_index = idx;
            }
        }
        let max_w = lines
            .iter()
            .map(|l| (l.x_start + l.width).max(l.width))
            .fold(0.0_f32, f32::max);
        let total_h = lines.last().map_or(safe_lh, |l| l.bottom.max(0.0));
        let first_baseline = lines.first().map_or(safe_lh * 0.8, |l| l.baseline);
        Self {
            text,
            size: Size::new(max_w, total_h),
            first_baseline,
            base_direction,
            default_line_height: safe_lh,
            lines,
        }
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    pub fn size(&self) -> Size<f32> {
        self.size
    }

    pub fn first_baseline(&self) -> f32 {
        self.first_baseline
    }

    pub fn base_direction(&self) -> TextDirection {
        self.base_direction
    }

    pub fn default_line_height(&self) -> f32 {
        self.default_line_height
    }

    pub fn lines(&self) -> &[LineBox] {
        &self.lines
    }

    /// Alias for [`Self::lines`] matching ADR-0036 `line_metrics()` terminology.
    pub fn line_metrics(&self) -> &[LineBox] {
        &self.lines
    }
}

pub(super) fn sanitize_positive(value: f32, fallback: f32) -> f32 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        fallback
    }
}

pub(super) fn sanitize_ratio(value: f32, fallback: f32) -> f32 {
    if value.is_finite() && value > 0.5 {
        value
    } else {
        fallback
    }
}
