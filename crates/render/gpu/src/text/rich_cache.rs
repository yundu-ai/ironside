//! Bounded LRU shaping cache for multi-style [`DrawCall::RichText`] paragraphs.
//!
//! Uses a hash-bucketed table with zero-allocation slice comparison on lookup so steady-state
//! cache hits allocate zero `String` or `Vec` buffers while remaining collision-free.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use cosmic_text::CacheKey;
use ironside_core::rich_text::TextSpan;
use ironside_core::style::TextModifiers;

const MAX_RICH_SHAPING_ENTRIES: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq)]
struct RichSpanKey {
    text: String,
    font_size_bits: u32,
    bold: bool,
    italic: bool,
    dim: bool,
    monospace: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RichShapingCacheKey {
    spans: Vec<RichSpanKey>,
    base_fs_bits: u32,
    lh_ratio_bits: u32,
    letter_spacing_bits: u32,
    wrap_width_bits: u32,
    align: u8,
    family: Option<String>,
    base_weight: u16,
    base_italic: bool,
    base_bold: bool,
    scale_bits: u32,
    font_generation: u64,
}

/// Borrowed lookup view matching [`RichShapingCacheKey`] without heap allocations.
pub(super) struct RichShapingLookup<'a> {
    pub(super) spans: &'a [TextSpan],
    pub(super) base_fs_bits: u32,
    pub(super) lh_ratio_bits: u32,
    pub(super) letter_spacing_bits: u32,
    pub(super) wrap_width_bits: u32,
    pub(super) align: u8,
    pub(super) family: Option<&'a str>,
    pub(super) base_weight: u16,
    pub(super) base_italic: bool,
    pub(super) base_bold: bool,
    pub(super) scale_bits: u32,
    pub(super) font_generation: u64,
}

impl<'a> RichShapingLookup<'a> {
    #[allow(clippy::too_many_arguments)]
    pub(super) fn new(
        spans: &'a [TextSpan],
        base_fs: f32,
        lh_ratio: f32,
        letter_spacing: f32,
        logical_wrap: Option<f32>,
        align: u8,
        family: Option<&'a str>,
        base_weight: u16,
        base_modifiers: TextModifiers,
        scale: f32,
        font_generation: u64,
    ) -> Self {
        Self {
            spans,
            base_fs_bits: base_fs.to_bits(),
            lh_ratio_bits: lh_ratio.to_bits(),
            letter_spacing_bits: letter_spacing.to_bits(),
            wrap_width_bits: logical_wrap.map(f32::to_bits).unwrap_or(u32::MAX),
            align,
            family,
            base_weight,
            base_italic: base_modifiers.italic,
            base_bold: base_modifiers.bold,
            scale_bits: scale.to_bits(),
            font_generation,
        }
    }

    fn fingerprint(&self) -> u64 {
        let mut h = DefaultHasher::new();
        self.spans.len().hash(&mut h);
        for s in self.spans {
            s.text.hash(&mut h);
            span_fs_bits(s).hash(&mut h);
            s.style.bold.hash(&mut h);
            s.style.italic.hash(&mut h);
            s.style.dim.hash(&mut h);
            s.style.monospace.hash(&mut h);
        }
        self.base_fs_bits.hash(&mut h);
        self.lh_ratio_bits.hash(&mut h);
        self.letter_spacing_bits.hash(&mut h);
        self.wrap_width_bits.hash(&mut h);
        self.align.hash(&mut h);
        self.family.hash(&mut h);
        self.base_weight.hash(&mut h);
        self.base_italic.hash(&mut h);
        self.base_bold.hash(&mut h);
        self.scale_bits.hash(&mut h);
        self.font_generation.hash(&mut h);
        h.finish()
    }

    fn matches(&self, key: &RichShapingCacheKey) -> bool {
        self.base_fs_bits == key.base_fs_bits
            && self.lh_ratio_bits == key.lh_ratio_bits
            && self.letter_spacing_bits == key.letter_spacing_bits
            && self.wrap_width_bits == key.wrap_width_bits
            && self.align == key.align
            && self.base_weight == key.base_weight
            && self.base_italic == key.base_italic
            && self.base_bold == key.base_bold
            && self.scale_bits == key.scale_bits
            && self.font_generation == key.font_generation
            && self.family == key.family.as_deref()
            && self.spans.len() == key.spans.len()
            && self.spans.iter().zip(&key.spans).all(|(s, k)| {
                s.text == k.text
                    && span_fs_bits(s) == k.font_size_bits
                    && s.style.bold == k.bold
                    && s.style.italic == k.italic
                    && s.style.dim == k.dim
                    && s.style.monospace == k.monospace
            })
    }

    fn to_owned_key(&self) -> RichShapingCacheKey {
        RichShapingCacheKey {
            spans: self
                .spans
                .iter()
                .map(|s| RichSpanKey {
                    text: s.text.clone(),
                    font_size_bits: span_fs_bits(s),
                    bold: s.style.bold,
                    italic: s.style.italic,
                    dim: s.style.dim,
                    monospace: s.style.monospace,
                })
                .collect(),
            base_fs_bits: self.base_fs_bits,
            lh_ratio_bits: self.lh_ratio_bits,
            letter_spacing_bits: self.letter_spacing_bits,
            wrap_width_bits: self.wrap_width_bits,
            align: self.align,
            family: self.family.map(ToOwned::to_owned),
            base_weight: self.base_weight,
            base_italic: self.base_italic,
            base_bold: self.base_bold,
            scale_bits: self.scale_bits,
            font_generation: self.font_generation,
        }
    }
}

fn span_fs_bits(span: &TextSpan) -> u32 {
    span.style
        .font_size
        .filter(|v| v.is_finite() && *v > 0.0)
        .map(f32::to_bits)
        .unwrap_or(u32::MAX)
}

#[derive(Debug, Clone)]
pub(super) struct CachedRichGlyph {
    pub(super) span_idx: usize,
    pub(super) cache_key: CacheKey,
    pub(super) rel_x_px: f32,
    pub(super) rel_y_px: i32,
}

#[derive(Debug, Clone)]
pub(super) struct CachedRichSegment {
    pub(super) span_idx: usize,
    pub(super) rel_x0_px: f32,
    pub(super) rel_x1_px: f32,
    pub(super) line_top_rel_px: f32,
    pub(super) line_h_px: f32,
    pub(super) line_y_px: i32,
    pub(super) font_size: f32,
}

#[derive(Debug, Clone)]
pub(super) struct CachedRichParagraph {
    pub(super) glyphs: Vec<CachedRichGlyph>,
    pub(super) segments: Vec<CachedRichSegment>,
}

struct RichCacheEntry {
    key: RichShapingCacheKey,
    value: Arc<CachedRichParagraph>,
    last_used_tick: u64,
}

pub(super) struct RichShapingCache {
    buckets: HashMap<u64, Vec<RichCacheEntry>>,
    total_entries: usize,
    tick: u64,
}

impl RichShapingCache {
    pub(super) fn new() -> Self {
        Self {
            buckets: HashMap::new(),
            total_entries: 0,
            tick: 0,
        }
    }

    pub(super) fn clear(&mut self) {
        self.buckets.clear();
        self.total_entries = 0;
    }

    pub(super) fn get(
        &mut self,
        lookup: &RichShapingLookup<'_>,
    ) -> Option<Arc<CachedRichParagraph>> {
        let fp = lookup.fingerprint();
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;
        let bucket = self.buckets.get_mut(&fp)?;
        for entry in bucket.iter_mut() {
            if lookup.matches(&entry.key) {
                entry.last_used_tick = tick;
                return Some(Arc::clone(&entry.value));
            }
        }
        None
    }

    pub(super) fn insert(
        &mut self,
        lookup: &RichShapingLookup<'_>,
        value: Arc<CachedRichParagraph>,
    ) {
        let fp = lookup.fingerprint();
        self.tick = self.tick.wrapping_add(1);
        let tick = self.tick;
        if let Some(bucket) = self.buckets.get_mut(&fp)
            && let Some(existing) = bucket.iter_mut().find(|e| lookup.matches(&e.key))
        {
            existing.value = value;
            existing.last_used_tick = tick;
            return;
        }
        if self.total_entries >= MAX_RICH_SHAPING_ENTRIES {
            self.evict_lru();
        }
        self.buckets.entry(fp).or_default().push(RichCacheEntry {
            key: lookup.to_owned_key(),
            value,
            last_used_tick: tick,
        });
        self.total_entries += 1;
    }

    fn evict_lru(&mut self) {
        let mut victim: Option<(u64, usize, u64)> = None;
        for (&fp, bucket) in &self.buckets {
            for (idx, entry) in bucket.iter().enumerate() {
                if victim.is_none_or(|(_, _, best_tick)| entry.last_used_tick < best_tick) {
                    victim = Some((fp, idx, entry.last_used_tick));
                }
            }
        }
        if let Some((fp, idx, _)) = victim {
            if let Some(bucket) = self.buckets.get_mut(&fp) {
                bucket.swap_remove(idx);
                if bucket.is_empty() {
                    self.buckets.remove(&fp);
                }
                self.total_entries = self.total_entries.saturating_sub(1);
            }
        }
    }
}
