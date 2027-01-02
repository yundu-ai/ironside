//! Text styling, metrics, glyph-accurate paragraph layout protocol, and UTF-8/grapheme-aware
//! editable text buffer.

mod bidi;
mod boundaries;
mod editor;
mod layout;
mod model;
#[cfg(test)]
mod tests;
mod utf16;

use crate::style::{Color, FontWeight};

pub use bidi::{
    BidiParagraphResolution, TextDirection, VisualRun, base_direction, is_strong_ltr,
    is_strong_rtl, layout_bidi_line, layout_bidi_line_with_direction, logical_to_visual_x,
    resolve_bidi_paragraph, selection_visual_spans, visual_x_to_logical,
};
pub use boundaries::{next_grapheme_boundary, prev_grapheme_boundary};
pub use editor::TextEditor;
pub use layout::{
    Affinity, BaseDirection, CaretRect, DEFAULT_LAYOUT_FONT_SIZE, DEFAULT_LINE_HEIGHT_RATIO,
    FallbackTextLayoutEngine, FixedCellTextLayoutEngine, GlyphClusterBox, GlyphRunBox,
    HitTestResult, InlineBox, LineBox, LineMetrics, ParagraphAlign, ParagraphLayout, ParagraphSpan,
    ParagraphSpec, RichSpanSpec, SelectionRect, ShapedParagraph, TextHitResult, TextLayoutAffinity,
    TextLayoutEngine, TextLayoutProvider, WrapMode, active_text_layout_engine,
    reset_active_text_layout_engine, set_active_text_layout_engine, with_scoped_text_layout_engine,
};
pub use model::{DEFAULT_UNDO_COALESCE_WINDOW_MS, TextEditorModel, TextLeaseConflict};
pub use utf16::{byte_offset_to_utf16_offset, utf16_offset_to_byte_offset};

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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, serde::Serialize, serde::Deserialize)]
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
