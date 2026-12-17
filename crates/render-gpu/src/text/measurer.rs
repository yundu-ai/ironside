use std::cell::RefCell;

use cosmic_text::{Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Wrap};
use ironside_core::geometry::Size;
use ironside_core::style::Style;
use ironside_engine::layout::{MonospaceTextMeasurer, TextMeasurer};

use super::registry::SharedFontRegistry;
use super::{LINE_HEIGHT_RATIO, sanitize_font_size};

/// Desktop/Web text measurer backed by `cosmic-text` and synchronized with [`SharedFontRegistry`].
///
/// Loads OS fonts by default on native targets, accepts extra font data synchronously or
/// asynchronously via [`SharedFontRegistry::register_font_bytes`], and falls back to deterministic
/// monospace metrics when no fonts are registered yet.
pub struct CosmicTextMeasurer {
    registry: SharedFontRegistry,
    state: RefCell<MeasurerState>,
}

struct MeasurerState {
    font_system: FontSystem,
    synced_chunks: usize,
}

impl CosmicTextMeasurer {
    pub fn new() -> Self {
        Self::with_registry(SharedFontRegistry::global())
    }

    /// Creates a measurer backed by an explicit [`SharedFontRegistry`].
    pub fn with_registry(registry: SharedFontRegistry) -> Self {
        let mut font_system = FontSystem::new();
        let mut synced_chunks = 0;
        registry.sync_into(&mut font_system, &mut synced_chunks);
        Self {
            registry,
            state: RefCell::new(MeasurerState {
                font_system,
                synced_chunks,
            }),
        }
    }

    /// Returns a handle to the underlying shared font registry.
    pub fn font_registry(&self) -> SharedFontRegistry {
        self.registry.clone()
    }

    /// Registers additional in-memory TTF/OTF font bytes into the shared registry.
    pub fn with_font_bytes(self, bytes: Vec<u8>) -> Self {
        self.registry.register_font_bytes(bytes);
        self.sync_registry();
        self
    }

    /// Registers additional font bytes after construction (supports async browser font loading).
    pub fn register_font_bytes(&self, bytes: impl Into<Vec<u8>>) -> u64 {
        let generation = self.registry.register_font_bytes(bytes);
        self.sync_registry();
        generation
    }

    pub fn font_face_count(&self) -> usize {
        self.sync_registry();
        self.state.borrow().font_system.db().len()
    }

    /// Computes wrapped line count and maximum logical line width using the exact same logical
    /// metrics as the GPU text renderer.
    pub fn layout_line_metrics(
        &self,
        text: &str,
        font_size: f32,
        max_width: Option<f32>,
    ) -> (usize, f32) {
        if text.is_empty() {
            return (0, 0.0);
        }
        self.sync_registry();
        let mut guard = self.state.borrow_mut();
        if guard.font_system.db().is_empty() {
            return (1, text.chars().count() as f32 * font_size * 0.6);
        }
        let fs = sanitize_font_size(Some(font_size));
        let lh = (fs * LINE_HEIGHT_RATIO).ceil();
        let mut buffer = Buffer::new(&mut guard.font_system, Metrics::new(fs, lh));
        let wrap_width = max_width.filter(|w| w.is_finite()).map(|w| w.max(1.0));
        buffer.set_wrap(
            &mut guard.font_system,
            if wrap_width.is_some() {
                Wrap::WordOrGlyph
            } else {
                Wrap::None
            },
        );
        buffer.set_size(&mut guard.font_system, wrap_width, None);
        buffer.set_text(
            &mut guard.font_system,
            text,
            &Attrs::new().family(Family::SansSerif),
            Shaping::Advanced,
            None,
        );
        buffer.shape_until_scroll(&mut guard.font_system, false);

        let mut lines = 0usize;
        let mut width = 0.0f32;
        for run in buffer.layout_runs() {
            lines += 1;
            width = width.max(run.line_w);
        }
        (lines, width)
    }

    fn sync_registry(&self) {
        let mut guard = self.state.borrow_mut();
        let MeasurerState {
            font_system,
            synced_chunks,
        } = &mut *guard;
        self.registry.sync_into(font_system, synced_chunks);
    }
}

impl Default for CosmicTextMeasurer {
    fn default() -> Self {
        Self::new()
    }
}

impl TextMeasurer for CosmicTextMeasurer {
    fn metrics_fingerprint(&self) -> Option<u64> {
        Some(self.registry.fingerprint())
    }

    fn measure(&self, text: &str, style: Option<&Style>, max_width: Option<f32>) -> Size<f32> {
        if text.is_empty() {
            return Size::zero();
        }

        self.sync_registry();
        let mut guard = self.state.borrow_mut();
        if guard.font_system.db().is_empty() {
            return MonospaceTextMeasurer::new().measure(text, style, max_width);
        }

        let font_size = sanitize_font_size(style.and_then(|s| s.font_size));
        let line_height = (font_size * LINE_HEIGHT_RATIO).ceil();
        let metrics = Metrics::new(font_size, line_height);

        let mut buffer = Buffer::new(&mut guard.font_system, metrics);
        let wrap_width = max_width.filter(|w| w.is_finite()).map(|w| w.max(1.0));
        buffer.set_wrap(
            &mut guard.font_system,
            if wrap_width.is_some() {
                Wrap::WordOrGlyph
            } else {
                Wrap::None
            },
        );
        buffer.set_size(&mut guard.font_system, wrap_width, None);
        buffer.set_text(
            &mut guard.font_system,
            text,
            &Attrs::new().family(Family::SansSerif),
            Shaping::Advanced,
            None,
        );
        buffer.shape_until_scroll(&mut guard.font_system, false);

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
