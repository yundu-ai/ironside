//! Bounded LRU cache for shaped [`ParagraphLayout`] instances in [`super::CosmicTextLayoutEngine`].

use std::collections::HashMap;
use std::sync::Arc;

use ironside_core::style::{FontWeight, TextModifiers};
use ironside_core::text::{
    BaseDirection, ParagraphAlign, ParagraphLayout, ParagraphSpec, WrapMode,
};

use super::super::shaping_cache::resolve_cosmic_weight;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct SpanCacheKey {
    text: String,
    font_size_bits: u32,
    font_family: Option<String>,
    weight: u16,
    italic: bool,
    letter_spacing_bits: u32,
    line_height_bits: u32,
    baseline_offset_bits: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct ParagraphCacheKey {
    spans: Vec<SpanCacheKey>,
    font_size_bits: u32,
    font_family: Option<String>,
    weight: u16,
    italic: bool,
    line_height_bits: u32,
    letter_spacing_bits: u32,
    max_width_bits: u32,
    wrap: WrapMode,
    align: ParagraphAlign,
    base_direction: BaseDirection,
    line_gap_bits: u32,
    font_generation: u64,
}

struct CachedParagraphEntry {
    layout: Arc<ParagraphLayout>,
    last_used_tick: u64,
}

pub(super) struct ParagraphLruCache {
    capacity: usize,
    entries: HashMap<ParagraphCacheKey, CachedParagraphEntry>,
    tick: u64,
    hits: u64,
    misses: u64,
}

impl ParagraphLruCache {
    pub(super) fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            entries: HashMap::new(),
            tick: 0,
            hits: 0,
            misses: 0,
        }
    }

    pub(super) fn clear(&mut self) {
        self.entries.clear();
    }

    pub(super) fn stats(&self) -> (u64, u64) {
        (self.hits, self.misses)
    }

    pub(super) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(super) fn get(&mut self, key: &ParagraphCacheKey) -> Option<Arc<ParagraphLayout>> {
        self.tick = self.tick.wrapping_add(1);
        if let Some(entry) = self.entries.get_mut(key) {
            entry.last_used_tick = self.tick;
            self.hits += 1;
            Some(Arc::clone(&entry.layout))
        } else {
            self.misses += 1;
            None
        }
    }

    pub(super) fn insert(&mut self, key: ParagraphCacheKey, layout: Arc<ParagraphLayout>) {
        if self.entries.len() >= self.capacity && !self.entries.contains_key(&key) {
            if let Some(victim) = self
                .entries
                .iter()
                .min_by_key(|(_, e)| e.last_used_tick)
                .map(|(k, _)| k.clone())
            {
                self.entries.remove(&victim);
            }
        }
        self.tick = self.tick.wrapping_add(1);
        self.entries.insert(
            key,
            CachedParagraphEntry {
                layout,
                last_used_tick: self.tick,
            },
        );
    }
}

pub(super) fn build_cache_key(spec: &ParagraphSpec, font_generation: u64) -> ParagraphCacheKey {
    let spans = spec
        .spans
        .iter()
        .map(|s| SpanCacheKey {
            text: s.text.clone(),
            font_size_bits: s.font_size.unwrap_or(-1.0).to_bits(),
            font_family: s.font_family.clone(),
            weight: weight_code(s.font_weight),
            italic: s.italic,
            letter_spacing_bits: s.letter_spacing.unwrap_or(f32::NEG_INFINITY).to_bits(),
            line_height_bits: s.line_height_ratio.unwrap_or(-1.0).to_bits(),
            baseline_offset_bits: s.baseline_offset.to_bits(),
        })
        .collect();
    ParagraphCacheKey {
        spans,
        font_size_bits: spec.font_size.to_bits(),
        font_family: spec.font_family.clone(),
        weight: weight_code(Some(spec.font_weight)),
        italic: spec.italic,
        line_height_bits: spec.line_height_ratio.to_bits(),
        letter_spacing_bits: spec.letter_spacing.to_bits(),
        max_width_bits: spec.max_width.unwrap_or(-1.0).to_bits(),
        wrap: spec.wrap,
        align: spec.align,
        base_direction: spec.base_direction,
        line_gap_bits: spec.line_gap.to_bits(),
        font_generation,
    }
}

fn weight_code(weight: Option<FontWeight>) -> u16 {
    match weight {
        None => 0,
        Some(w) => resolve_cosmic_weight(Some(w), TextModifiers::NONE).0,
    }
}
