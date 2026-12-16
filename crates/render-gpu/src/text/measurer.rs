use std::cell::RefCell;

use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Wrap};
use ironside_core::geometry::Size;
use ironside_core::style::Style;
use ironside_engine::layout::{MonospaceTextMeasurer, TextMeasurer};

use super::{LINE_HEIGHT_RATIO, sanitize_font_size};

/// Desktop text measurer backed by `cosmic-text`.
///
/// Loads OS fonts by default, accepts extra font data via [`Self::with_font_bytes`], and falls
/// back to deterministic monospace metrics when no system fonts are installed.
pub struct CosmicTextMeasurer {
    font_system: RefCell<FontSystem>,
    fingerprint: u64,
}

impl CosmicTextMeasurer {
    pub fn new() -> Self {
        Self {
            font_system: RefCell::new(FontSystem::new()),
            fingerprint: 0x434F_534D_4943_0001,
        }
    }

    /// Registers additional in-memory TTF/OTF font bytes and updates the metrics fingerprint.
    pub fn with_font_bytes(mut self, bytes: Vec<u8>) -> Self {
        let len = bytes.len() as u64;
        self.font_system.get_mut().db_mut().load_font_data(bytes);
        self.fingerprint = self.fingerprint.wrapping_mul(31).wrapping_add(len);
        self
    }

    pub fn font_face_count(&self) -> usize {
        self.font_system.borrow().db().len()
    }
}

impl Default for CosmicTextMeasurer {
    fn default() -> Self {
        Self::new()
    }
}

impl TextMeasurer for CosmicTextMeasurer {
    fn metrics_fingerprint(&self) -> Option<u64> {
        Some(self.fingerprint)
    }

    fn measure(&self, text: &str, style: Option<&Style>, max_width: Option<f32>) -> Size<f32> {
        if text.is_empty() {
            return Size::zero();
        }

        let mut font_system = self.font_system.borrow_mut();
        if font_system.db().is_empty() {
            return MonospaceTextMeasurer::new().measure(text, style, max_width);
        }

        let font_size = sanitize_font_size(style.and_then(|s| s.font_size));
        let line_height = (font_size * LINE_HEIGHT_RATIO).ceil();
        let metrics = Metrics::new(font_size, line_height);

        let mut buffer = Buffer::new(&mut font_system, metrics);
        let wrap_width = max_width.filter(|w| w.is_finite()).map(|w| w.max(1.0));
        buffer.set_wrap(
            &mut font_system,
            if wrap_width.is_some() {
                Wrap::WordOrGlyph
            } else {
                Wrap::None
            },
        );
        buffer.set_size(&mut font_system, wrap_width, None);
        buffer.set_text(
            &mut font_system,
            text,
            &Attrs::new().family(Family::SansSerif),
            Shaping::Advanced,
            None,
        );
        buffer.shape_until_scroll(&mut font_system, false);

        let mut max_line_width: f32 = 0.0;
        let mut total_lines: usize = 0;
        for run in buffer.layout_runs() {
            max_line_width = max_line_width.max(run.line_w);
            total_lines += 1;
        }

        if total_lines == 0 {
            return Size::new(0.0, line_height);
        }

        Size::new(max_line_width.ceil(), (total_lines as f32) * line_height)
    }
}
