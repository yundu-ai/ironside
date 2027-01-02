//! Bounded LRU text shaping cache keyed by content, style fingerprint, wrap width, scale, and
//! font generation (ADR-0021 §3).

use std::collections::HashMap;

use cosmic_text::{CacheKey, Family, Weight};
use ironside_core::style::{FontWeight, TextModifiers};
use ironside_core::text::TextAlign;

use super::DEFAULT_FONT_SIZE;

const MAX_SHAPING_ENTRIES: usize = 512;

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(super) struct ShapingCacheKey {
    pub(super) text: String,
    pub(super) font_size_bits: u32,
    pub(super) line_height_bits: u32,
    pub(super) letter_spacing_bits: u32,
    pub(super) wrap_width_bits: u32,
    pub(super) box_width_bits: u32,
    pub(super) scale_bits: u32,
    pub(super) family: Option<String>,
    pub(super) weight: u16,
    pub(super) italic: bool,
    pub(super) align: u8,
    pub(super) font_generation: u64,
}

#[derive(Debug, Clone)]
pub(super) struct CachedGlyph {
    pub(super) cache_key: CacheKey,
    pub(super) rel_x_px: f32,
    pub(super) rel_y_px: i32,
}

#[derive(Debug, Clone)]
pub(super) struct CachedLine {
    pub(super) line_y_px: i32,
    pub(super) align_x_px: f32,
    pub(super) width_px: f32,
}

#[derive(Debug, Clone)]
pub(super) struct CachedShapedText {
    pub(super) lines: Vec<CachedLine>,
    pub(super) glyphs: Vec<CachedGlyph>,
}

struct CacheEntry {
    value: CachedShapedText,
    last_used_tick: u64,
}

pub(super) struct ShapingCache {
    entries: HashMap<ShapingCacheKey, CacheEntry>,
    tick: u64,
    hits: u64,
    misses: u64,
}

impl ShapingCache {
    pub(super) fn new() -> Self {
        Self {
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

    pub(super) fn get(&mut self, key: &ShapingCacheKey) -> Option<&CachedShapedText> {
        self.tick = self.tick.wrapping_add(1);
        if let Some(entry) = self.entries.get_mut(key) {
            entry.last_used_tick = self.tick;
            self.hits += 1;
            Some(&entry.value)
        } else {
            self.misses += 1;
            None
        }
    }

    pub(super) fn insert(&mut self, key: ShapingCacheKey, value: CachedShapedText) {
        if self.entries.len() >= MAX_SHAPING_ENTRIES && !self.entries.contains_key(&key) {
            // Evict least recently used entry.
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
            CacheEntry {
                value,
                last_used_tick: self.tick,
            },
        );
    }
}

pub(super) fn align_code(align: TextAlign) -> u8 {
    match align {
        TextAlign::Left => 0,
        TextAlign::Center => 1,
        TextAlign::Right => 2,
        TextAlign::Justify => 3,
    }
}

pub(super) fn resolve_cosmic_weight(
    explicit: Option<FontWeight>,
    modifiers: TextModifiers,
) -> Weight {
    if let Some(w) = explicit {
        return match w {
            FontWeight::Thin => Weight(100),
            FontWeight::ExtraLight => Weight(200),
            FontWeight::Light => Weight(300),
            FontWeight::Normal => Weight(400),
            FontWeight::Medium => Weight(500),
            FontWeight::SemiBold => Weight(600),
            FontWeight::Bold => Weight(700),
            FontWeight::ExtraBold => Weight(800),
            FontWeight::Black => Weight(900),
        };
    }
    if modifiers.bold {
        Weight::BOLD
    } else if modifiers.dim {
        Weight::LIGHT
    } else {
        Weight::NORMAL
    }
}

/// Resolves a comma-separated CSS-style font fallback chain against loaded faces in `db`.
pub(super) fn resolve_font_family_chain<'a>(
    db: &cosmic_text::fontdb::Database,
    font_family: Option<&'a str>,
) -> Family<'a> {
    let Some(raw) = font_family else {
        return Family::SansSerif;
    };
    let mut first_generic: Option<Family<'a>> = None;
    for candidate in raw.split(',') {
        let name = candidate.trim().trim_matches(|c| c == '"' || c == '\'');
        if name.is_empty() {
            continue;
        }
        if name.eq_ignore_ascii_case("monospace") {
            first_generic.get_or_insert(Family::Monospace);
            continue;
        }
        if name.eq_ignore_ascii_case("serif") {
            first_generic.get_or_insert(Family::Serif);
            continue;
        }
        if name.eq_ignore_ascii_case("sans-serif") {
            first_generic.get_or_insert(Family::SansSerif);
            continue;
        }
        let exists = db.faces().any(|face| {
            face.families
                .iter()
                .any(|(fam, _)| fam.eq_ignore_ascii_case(name))
        });
        if exists {
            return Family::Name(name);
        }
    }
    first_generic.unwrap_or(Family::SansSerif)
}

pub(super) fn sanitize_font_size(font_size: Option<f32>) -> f32 {
    font_size
        .filter(|fs| fs.is_finite() && *fs > 0.0)
        .unwrap_or(DEFAULT_FONT_SIZE)
}
