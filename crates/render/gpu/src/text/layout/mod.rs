//! Paragraph-cached glyph-accurate [`TextLayoutEngine`] powered by `cosmic-text` (ADR-0036).
//!
//! Supports multi-style rich spans, shared line baseline alignment, UAX #9 BiDi shaping and
//! selection geometry, and bounded LRU paragraph caching synchronized with [`SharedFontRegistry`].

mod cache;
mod extract;
#[cfg(test)]
mod tests;

use std::sync::{Arc, Mutex, OnceLock};

use cosmic_text::{Attrs, Buffer, FontSystem, Metrics, Shaping, Style as FontStyle, Wrap};
use ironside_core::style::TextModifiers;
use ironside_core::text::{
    BaseDirection, DEFAULT_LINE_HEIGHT_RATIO, FallbackTextLayoutEngine, LineBox, ParagraphLayout,
    ParagraphSpec, TextDirection, TextLayoutEngine, WrapMode, base_direction,
};

use super::registry::{SharedFontRegistry, create_font_system};
use super::shaping_cache::{resolve_cosmic_weight, resolve_font_family_chain, sanitize_font_size};
use cache::{ParagraphLruCache, build_cache_key};
use extract::{RawVisualRun, build_span_attrs, extract_raw_run, map_align, split_hard_lines};

const MAX_PARAGRAPH_CACHE_ENTRIES: usize = 256;

struct EngineState {
    font_system: FontSystem,
    synced_chunks: usize,
    font_generation: u64,
    cache: ParagraphLruCache,
}

/// Thread-safe, paragraph-cached [`TextLayoutEngine`] backed by `cosmic-text` and synchronized
/// with [`SharedFontRegistry`].
pub struct CosmicTextLayoutEngine {
    registry: SharedFontRegistry,
    state: Mutex<EngineState>,
}

impl CosmicTextLayoutEngine {
    /// Returns the process-wide shared [`CosmicTextLayoutEngine`] backed by [`SharedFontRegistry::global`].
    pub fn shared() -> Arc<Self> {
        static SHARED: OnceLock<Arc<CosmicTextLayoutEngine>> = OnceLock::new();
        Arc::clone(SHARED.get_or_init(|| Arc::new(Self::new())))
    }

    pub fn new() -> Self {
        Self::with_registry_and_capacity(SharedFontRegistry::global(), MAX_PARAGRAPH_CACHE_ENTRIES)
    }

    pub fn with_registry(registry: SharedFontRegistry) -> Self {
        Self::with_registry_and_capacity(registry, MAX_PARAGRAPH_CACHE_ENTRIES)
    }

    pub fn with_registry_and_capacity(registry: SharedFontRegistry, cache_capacity: usize) -> Self {
        let mut font_system = create_font_system();
        let mut synced_chunks = 0;
        registry.sync_into(&mut font_system, &mut synced_chunks);
        Self {
            registry,
            state: Mutex::new(EngineState {
                font_system,
                synced_chunks,
                font_generation: 1,
                cache: ParagraphLruCache::new(cache_capacity),
            }),
        }
    }

    pub fn font_registry(&self) -> SharedFontRegistry {
        self.registry.clone()
    }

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

    /// Returns `(hits, misses)` for the bounded LRU paragraph layout cache.
    pub fn cache_stats(&self) -> (u64, u64) {
        self.state.lock().map(|g| g.cache.stats()).unwrap_or((0, 0))
    }

    pub fn cache_len(&self) -> usize {
        self.state.lock().map(|g| g.cache.len()).unwrap_or(0)
    }

    fn sync_registry(&self) {
        if let Ok(mut guard) = self.state.lock() {
            sync_state_registry(&self.registry, &mut guard);
        }
    }
}

impl Default for CosmicTextLayoutEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl TextLayoutEngine for CosmicTextLayoutEngine {
    fn metrics_fingerprint(&self) -> Option<u64> {
        Some(self.registry.fingerprint())
    }

    fn layout_paragraph(&self, spec: &ParagraphSpec) -> Arc<ParagraphLayout> {
        let Ok(mut guard) = self.state.lock() else {
            return FallbackTextLayoutEngine::new().layout_paragraph(spec);
        };
        sync_state_registry(&self.registry, &mut guard);
        if guard.font_system.db().is_empty() {
            return FallbackTextLayoutEngine::new().layout_paragraph(spec);
        }

        let key = build_cache_key(spec, guard.font_generation);
        if let Some(hit) = guard.cache.get(&key) {
            return hit;
        }

        let shaped = shape_with_cosmic(&mut guard.font_system, spec);
        guard.cache.insert(key, Arc::clone(&shaped));
        shaped
    }
}

fn sync_state_registry(registry: &SharedFontRegistry, state: &mut EngineState) {
    if registry.sync_into(&mut state.font_system, &mut state.synced_chunks) {
        state.font_generation = state.font_generation.wrapping_add(1);
        state.cache.clear();
    }
}

fn shape_with_cosmic(font_system: &mut FontSystem, spec: &ParagraphSpec) -> Arc<ParagraphLayout> {
    let full_text = spec.plain_text();
    let base_fs = sanitize_font_size(Some(spec.font_size));
    let base_lh_ratio = if spec.line_height_ratio.is_finite() && spec.line_height_ratio > 0.5 {
        spec.line_height_ratio
    } else {
        DEFAULT_LINE_HEIGHT_RATIO
    };
    let default_lh = (base_fs * base_lh_ratio).ceil();
    let para_dir = match spec.base_direction {
        BaseDirection::Auto => base_direction(&full_text),
        BaseDirection::Ltr => TextDirection::Ltr,
        BaseDirection::Rtl => TextDirection::Rtl,
    };

    let mut buffer = Buffer::new(font_system, Metrics::new(base_fs, default_lh));
    let cosmic_wrap = match spec.wrap {
        WrapMode::None => Wrap::None,
        WrapMode::Word => Wrap::Word,
        WrapMode::WordOrGlyph => Wrap::WordOrGlyph,
        WrapMode::Glyph => Wrap::Glyph,
    };
    buffer.set_wrap(font_system, cosmic_wrap);
    let buffer_width = spec.max_width.filter(|w| w.is_finite()).map(|w| w.max(1.0));
    buffer.set_size(font_system, buffer_width, None);

    let cosmic_align = map_align(spec.align, para_dir);
    let base_family = resolve_font_family_chain(font_system.db(), spec.font_family.as_deref());
    let base_weight = resolve_cosmic_weight(Some(spec.font_weight), TextModifiers::NONE);
    let base_style = if spec.italic {
        FontStyle::Italic
    } else {
        FontStyle::Normal
    };
    let mut default_attrs = Attrs::new()
        .family(base_family)
        .weight(base_weight)
        .style(base_style);
    if spec.letter_spacing.is_finite() && spec.letter_spacing != 0.0 {
        default_attrs = default_attrs.letter_spacing(spec.letter_spacing / base_fs.max(1.0));
    }

    if spec.spans.is_empty() {
        buffer.set_text(
            font_system,
            "",
            &default_attrs,
            Shaping::Advanced,
            cosmic_align,
        );
    } else {
        let rich_spans: Vec<(&str, Attrs<'_>)> = spec
            .spans
            .iter()
            .enumerate()
            .map(|(idx, span)| {
                let attrs =
                    build_span_attrs(font_system.db(), spec, span, idx, base_fs, default_lh);
                (span.text.as_str(), attrs)
            })
            .collect();
        buffer.set_rich_text(
            font_system,
            rich_spans,
            &default_attrs,
            Shaping::Advanced,
            cosmic_align,
        );
    }
    buffer.shape_until_scroll(font_system, false);

    let hard_lines = split_hard_lines(&full_text);
    let collected: Vec<RawVisualRun> = buffer
        .layout_runs()
        .map(|run| extract_raw_run(&full_text, &hard_lines, spec, &run))
        .collect();

    let mut visual_lines = Vec::with_capacity(collected.len());
    for (v_idx, raw) in collected.iter().enumerate() {
        let next_same_hard = collected
            .get(v_idx + 1)
            .is_some_and(|next| next.line_i == raw.line_i);
        let (_, _, hard_next_start, hard_has_nl) = hard_lines.get(raw.line_i).copied().unwrap_or((
            full_text.len(),
            full_text.len(),
            full_text.len(),
            false,
        ));
        let (is_hard_break, next_line_byte_start) = if next_same_hard {
            (false, collected[v_idx + 1].byte_start)
        } else {
            (hard_has_nl, hard_next_start)
        };

        let y_gap = v_idx as f32 * spec.line_gap;
        let top = raw.line_top + y_gap;
        let bottom = raw.line_top + raw.line_height.max(1.0) + y_gap;
        let baseline = raw.line_y + y_gap;
        let mut runs = raw.runs.clone();
        for run in &mut runs {
            run.baseline_y += y_gap;
        }
        visual_lines.push(LineBox {
            line_index: v_idx,
            byte_start: raw.byte_start,
            byte_end: raw.byte_end,
            next_line_byte_start,
            top,
            bottom,
            baseline,
            x_start: raw.x_start,
            width: raw.width,
            direction: raw.direction,
            is_hard_break,
            runs,
        });
    }

    Arc::new(ParagraphLayout::from_lines(
        full_text,
        para_dir,
        default_lh,
        visual_lines,
    ))
}
