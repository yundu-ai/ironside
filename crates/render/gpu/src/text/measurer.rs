use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

use cosmic_text::{
    Attrs, Buffer, Family, FontSystem, Metrics, Shaping, Style as FontStyle, Weight, Wrap,
};
use ironside_core::geometry::Size;
use ironside_core::rich_text::{TextSpan, rich_text_plain};
use ironside_core::style::{Style, TextModifiers};
use ironside_core::text::{
    FallbackTextLayoutEngine, ParagraphLayout, ParagraphSpec, TextLayoutEngine,
};
use ironside_engine::layout::{MonospaceTextMeasurer, TextMeasurer};

use super::layout::CosmicTextLayoutEngine;
use super::registry::SharedFontRegistry;
use super::shaping_cache::{resolve_cosmic_weight, resolve_font_family_chain};
use super::{LINE_HEIGHT_RATIO, sanitize_font_size};

const MAX_MEASURE_CACHE_ENTRIES: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct MeasureCacheKey {
    text: String,
    font_size_bits: u32,
    lh_ratio_bits: u32,
    letter_spacing_bits: u32,
    wrap_width_bits: u32,
    family: Option<String>,
    weight: u16,
    italic: bool,
}

/// Desktop/Web text measurer and glyph-accurate [`TextLayoutEngine`] backed by `cosmic-text`
/// and synchronized with [`SharedFontRegistry`].
///
/// Loads OS fonts by default on native targets, accepts extra font data synchronously or
/// asynchronously via [`SharedFontRegistry::register_font_bytes`], and falls back to deterministic
/// metrics when no fonts are registered yet.
pub struct CosmicTextMeasurer {
    registry: SharedFontRegistry,
    state: Mutex<MeasurerState>,
    layout_engine: OnceLock<Arc<CosmicTextLayoutEngine>>,
}

struct MeasurerState {
    font_system: FontSystem,
    synced_chunks: usize,
    measure_cache: HashMap<MeasureCacheKey, Size<f32>>,
}

impl CosmicTextMeasurer {
    pub fn new() -> Self {
        let measurer = Self::with_registry(SharedFontRegistry::global());
        let _ = measurer.layout_engine.set(CosmicTextLayoutEngine::shared());
        measurer
    }

    /// Creates a measurer backed by an explicit [`SharedFontRegistry`].
    pub fn with_registry(registry: SharedFontRegistry) -> Self {
        let mut font_system = super::registry::create_font_system();
        let mut synced_chunks = 0;
        registry.sync_into(&mut font_system, &mut synced_chunks);
        Self {
            registry,
            state: Mutex::new(MeasurerState {
                font_system,
                synced_chunks,
                measure_cache: HashMap::new(),
            }),
            layout_engine: OnceLock::new(),
        }
    }

    fn layout_engine(&self) -> &CosmicTextLayoutEngine {
        self.layout_engine
            .get_or_init(|| Arc::new(CosmicTextLayoutEngine::with_registry(self.registry.clone())))
    }

    /// Returns a handle to the underlying shared font registry.
    pub fn font_registry(&self) -> SharedFontRegistry {
        self.registry.clone()
    }

    /// Returns `(hits, misses)` for the internal LRU paragraph layout cache.
    pub fn paragraph_cache_stats(&self) -> (u64, u64) {
        self.layout_engine.get().map_or((0, 0), |e| e.cache_stats())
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
        self.state
            .lock()
            .map(|g| g.font_system.db().len())
            .unwrap_or(0)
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
        let Ok(mut guard) = self.state.lock() else {
            return (0, 0.0);
        };
        if guard.font_system.db().is_empty() {
            let layout = FallbackTextLayoutEngine::new()
                .layout_paragraph(&ParagraphSpec::plain(text, font_size).max_width(max_width));
            return (layout.lines().len(), layout.size().width);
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
        let Ok(mut guard) = self.state.lock() else {
            return;
        };
        let MeasurerState {
            font_system,
            synced_chunks,
            measure_cache,
        } = &mut *guard;
        if self.registry.sync_into(font_system, synced_chunks) {
            measure_cache.clear();
        }
    }
}

impl Default for CosmicTextMeasurer {
    fn default() -> Self {
        Self::new()
    }
}

impl TextLayoutEngine for CosmicTextMeasurer {
    fn metrics_fingerprint(&self) -> Option<u64> {
        Some(self.registry.fingerprint())
    }

    fn layout_paragraph(&self, spec: &ParagraphSpec) -> Arc<ParagraphLayout> {
        self.layout_engine().layout_paragraph(spec)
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
        let Ok(mut guard) = self.state.lock() else {
            return MonospaceTextMeasurer::new().measure(text, style, max_width);
        };
        if guard.font_system.db().is_empty() {
            return MonospaceTextMeasurer::new().measure(text, style, max_width);
        }

        let font_size = sanitize_font_size(style.and_then(|s| s.font_size));
        let lh_ratio = style
            .and_then(|s| s.line_height)
            .filter(|v| v.is_finite() && *v > 0.5)
            .unwrap_or(LINE_HEIGHT_RATIO);
        let wrap_width = max_width.filter(|w| w.is_finite()).map(|w| w.max(1.0));
        let mods = style
            .and_then(|s| s.text_modifiers)
            .unwrap_or(TextModifiers::NONE);
        let family_str = style.and_then(|s| s.font_family.as_deref());
        let weight = resolve_cosmic_weight(style.and_then(|s| s.font_weight), mods);
        let letter_spacing = style
            .and_then(|s| s.letter_spacing)
            .filter(|v| v.is_finite() && *v > 0.0)
            .unwrap_or(0.0);

        let cache_key = MeasureCacheKey {
            text: text.to_string(),
            font_size_bits: font_size.to_bits(),
            lh_ratio_bits: lh_ratio.to_bits(),
            letter_spacing_bits: letter_spacing.to_bits(),
            wrap_width_bits: wrap_width.unwrap_or(-1.0).to_bits(),
            family: family_str.map(str::to_string),
            weight: weight.0,
            italic: mods.italic,
        };
        if let Some(&cached) = guard.measure_cache.get(&cache_key) {
            return cached;
        }

        let line_height = (font_size * lh_ratio).ceil();
        let metrics = Metrics::new(font_size, line_height);

        let mut buffer = Buffer::new(&mut guard.font_system, metrics);
        buffer.set_wrap(
            &mut guard.font_system,
            if wrap_width.is_some() {
                Wrap::WordOrGlyph
            } else {
                Wrap::None
            },
        );
        buffer.set_size(&mut guard.font_system, wrap_width, None);
        let family = resolve_font_family_chain(guard.font_system.db(), family_str);
        let font_style = if mods.italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        };
        let attrs = Attrs::new().family(family).weight(weight).style(font_style);
        buffer.set_text(
            &mut guard.font_system,
            text,
            &attrs,
            Shaping::Advanced,
            None,
        );
        buffer.shape_until_scroll(&mut guard.font_system, false);

        let mut max_line_width: f32 = 0.0;
        let mut total_lines: usize = 0;
        for run in buffer.layout_runs() {
            let extra_spacing = letter_spacing * run.glyphs.len().saturating_sub(1) as f32;
            max_line_width = max_line_width.max((run.line_w + extra_spacing).max(0.0));
            total_lines += 1;
        }

        let measured = if total_lines == 0 {
            Size::new(0.0, line_height)
        } else {
            // Add 1pt safety slack so floating-point rounding between Taffy layout and GPU shaping
            // never triggers spurious wrap on tight single-line labels.
            Size::new(
                max_line_width.ceil() + 1.0,
                (total_lines as f32) * line_height,
            )
        };
        if guard.measure_cache.len() >= MAX_MEASURE_CACHE_ENTRIES {
            guard.measure_cache.clear();
        }
        guard.measure_cache.insert(cache_key, measured);
        measured
    }

    fn measure_rich_text(
        &self,
        spans: &[TextSpan],
        style: Option<&Style>,
        max_width: Option<f32>,
    ) -> Size<f32> {
        if spans.is_empty() || !spans.iter().any(|s| !s.text.is_empty()) {
            return Size::zero();
        }
        self.sync_registry();
        let Ok(mut guard) = self.state.lock() else {
            return MonospaceTextMeasurer::new().measure(&rich_text_plain(spans), style, max_width);
        };
        if guard.font_system.db().is_empty() {
            return MonospaceTextMeasurer::new().measure(&rich_text_plain(spans), style, max_width);
        }

        let base_fs = sanitize_font_size(style.and_then(|s| s.font_size));
        let lh_ratio = style
            .and_then(|s| s.line_height)
            .filter(|v| v.is_finite() && *v > 0.5)
            .unwrap_or(LINE_HEIGHT_RATIO);
        let default_lh = (base_fs * lh_ratio).ceil();
        let wrap_width = max_width.filter(|w| w.is_finite()).map(|w| w.max(1.0));
        let base_mods = style
            .and_then(|s| s.text_modifiers)
            .unwrap_or(TextModifiers::NONE);
        let family_str = style.and_then(|s| s.font_family.as_deref());
        let base_family = resolve_font_family_chain(guard.font_system.db(), family_str);
        let base_weight = resolve_cosmic_weight(style.and_then(|s| s.font_weight), base_mods);
        let base_style = if base_mods.italic {
            FontStyle::Italic
        } else {
            FontStyle::Normal
        };
        let letter_spacing = style
            .and_then(|s| s.letter_spacing)
            .filter(|v| v.is_finite() && *v != 0.0)
            .unwrap_or(0.0);

        let mut default_attrs = Attrs::new()
            .family(base_family)
            .weight(base_weight)
            .style(base_style);
        if letter_spacing != 0.0 {
            default_attrs = default_attrs.letter_spacing(letter_spacing / base_fs.max(1.0));
        }

        let rich_spans: Vec<(&str, Attrs<'_>)> = spans
            .iter()
            .filter(|span| !span.text.is_empty())
            .map(|span| {
                let span_fs = span
                    .style
                    .font_size
                    .filter(|v| v.is_finite() && *v > 0.0)
                    .unwrap_or(base_fs);
                let span_lh = (span_fs * lh_ratio).ceil();
                let family = if span.style.monospace {
                    Family::Monospace
                } else {
                    base_family
                };
                let weight = if span.style.bold {
                    Weight::BOLD
                } else if span.style.dim && !base_mods.bold {
                    Weight::LIGHT
                } else {
                    base_weight
                };
                let fstyle = if span.style.italic || base_mods.italic {
                    FontStyle::Italic
                } else {
                    FontStyle::Normal
                };
                let mut attrs = Attrs::new().family(family).weight(weight).style(fstyle);
                if (span_fs - base_fs).abs() > 1e-3 || (span_lh - default_lh).abs() > 1e-3 {
                    attrs = attrs.metrics(Metrics::new(span_fs, span_lh));
                }
                if letter_spacing != 0.0 {
                    attrs = attrs.letter_spacing(letter_spacing / span_fs.max(1.0));
                }
                (span.text.as_str(), attrs)
            })
            .collect();

        let mut buffer = Buffer::new(&mut guard.font_system, Metrics::new(base_fs, default_lh));
        buffer.set_wrap(
            &mut guard.font_system,
            if wrap_width.is_some() {
                Wrap::WordOrGlyph
            } else {
                Wrap::None
            },
        );
        buffer.set_size(&mut guard.font_system, wrap_width, None);
        buffer.set_rich_text(
            &mut guard.font_system,
            rich_spans,
            &default_attrs,
            Shaping::Advanced,
            None,
        );
        buffer.shape_until_scroll(&mut guard.font_system, false);

        let mut max_line_width: f32 = 0.0;
        let mut total_height: f32 = 0.0;
        let mut total_lines: usize = 0;
        for run in buffer.layout_runs() {
            max_line_width = max_line_width.max(run.line_w.max(0.0));
            total_height = total_height.max(run.line_top + run.line_height);
            total_lines += 1;
        }

        if total_lines == 0 {
            Size::new(0.0, default_lh)
        } else {
            Size::new(
                max_line_width.ceil() + 1.0,
                total_height.max((total_lines as f32) * default_lh).ceil(),
            )
        }
    }
}
