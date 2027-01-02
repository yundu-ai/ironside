//! CPU text measurer backed by `cosmic-text` matching `SoftwareRenderer` layout metrics.

use std::sync::RwLock;

use cosmic_text::{Attrs, Buffer, FontSystem, Metrics, Shaping, Wrap};
use ironside_core::geometry::Size;
use ironside_core::style::Style;
use ironside_engine::layout::TextMeasurer;

/// CPU text measurer backed by `cosmic-text` matching `SoftwareRenderer` layout metrics.
pub struct SoftwareTextMeasurer {
    font_system: RwLock<FontSystem>,
}

impl SoftwareTextMeasurer {
    pub fn new() -> Self {
        Self {
            font_system: RwLock::new(FontSystem::new()),
        }
    }

    pub fn register_font_bytes(&self, bytes: Vec<u8>) {
        if let Ok(mut fs) = self.font_system.write() {
            fs.db_mut().load_font_data(bytes);
        }
    }
}

impl Default for SoftwareTextMeasurer {
    fn default() -> Self {
        Self::new()
    }
}

impl TextMeasurer for SoftwareTextMeasurer {
    fn measure(&self, text: &str, style: Option<&Style>, max_width: Option<f32>) -> Size<f32> {
        if text.is_empty() {
            return Size::zero();
        }
        let size = style
            .and_then(|s| s.font_size)
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(14.0);
        let lh_ratio = style
            .and_then(|s| s.line_height)
            .filter(|v| v.is_finite() && *v > 0.5)
            .unwrap_or(1.25);
        let line_height = (size * lh_ratio).ceil();
        let Ok(mut fs) = self.font_system.write() else {
            return Size::new(text.chars().count() as f32 * size * 0.6, line_height);
        };
        let mut buf = Buffer::new(&mut fs, Metrics::new(size, line_height));
        let wrap_w = max_width.filter(|w| w.is_finite()).map(|w| w.max(1.0));
        buf.set_wrap(
            &mut fs,
            if wrap_w.is_some() {
                Wrap::WordOrGlyph
            } else {
                Wrap::None
            },
        );
        buf.set_size(&mut fs, wrap_w, None);
        buf.set_text(&mut fs, text, &Attrs::new(), Shaping::Advanced, None);
        buf.shape_until_scroll(&mut fs, false);
        let mut width: f32 = 0.0;
        let mut lines = 0usize;
        for run in buf.layout_runs() {
            width = width.max(run.line_w);
            lines += 1;
        }
        Size::new(width.ceil(), (lines.max(1) as f32) * line_height)
    }
}
