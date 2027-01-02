//! Independent bounded LRU caches physically separating `R8` monochrome mask glyphs
//! and `RGBA8` full-color glyphs for [`super::SoftwareTextEngine`] (ADR-0036 §2).

use std::collections::HashMap;

use cosmic_text::CacheKey;

pub(super) const DEFAULT_MASK_CACHE_CAPACITY: usize = 2048;
pub(super) const DEFAULT_COLOR_CACHE_CAPACITY: usize = 512;

/// Cached monochrome `R8` coverage glyph entry.
#[derive(Clone)]
pub(super) struct CachedMaskGlyph {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) left: i32,
    pub(super) top: i32,
    pub(super) alpha_r8: Vec<u8>,
}

/// Cached full-color `RGBA8` glyph entry (native colors, never foreground-tinted).
#[derive(Clone)]
pub(super) struct CachedColorGlyph {
    pub(super) width: u32,
    pub(super) height: u32,
    pub(super) left: i32,
    pub(super) top: i32,
    pub(super) rgba8: Vec<u8>,
}

struct LruEntry<V> {
    value: V,
    last_used_tick: u64,
}

/// Single-channel bounded LRU glyph cache; mask and color pools instantiate independent caches
/// so evicting entries in one channel never perturbs the other.
pub(super) struct ChannelLruCache<V> {
    capacity: usize,
    tick: u64,
    evictions: u64,
    entries: HashMap<CacheKey, LruEntry<V>>,
}

impl<V> ChannelLruCache<V> {
    pub(super) fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            tick: 0,
            evictions: 0,
            entries: HashMap::new(),
        }
    }

    pub(super) fn contains_key(&self, key: &CacheKey) -> bool {
        self.entries.contains_key(key)
    }

    pub(super) fn get_and_touch(&mut self, key: &CacheKey) -> Option<&V> {
        self.tick = self.tick.wrapping_add(1);
        let entry = self.entries.get_mut(key)?;
        entry.last_used_tick = self.tick;
        Some(&entry.value)
    }

    pub(super) fn insert(&mut self, key: CacheKey, value: V) {
        if self.entries.len() >= self.capacity
            && !self.entries.contains_key(&key)
            && let Some(victim) = self
                .entries
                .iter()
                .min_by_key(|(_, entry)| entry.last_used_tick)
                .map(|(k, _)| *k)
        {
            self.entries.remove(&victim);
            self.evictions += 1;
        }
        self.tick = self.tick.wrapping_add(1);
        self.entries.insert(
            key,
            LruEntry {
                value,
                last_used_tick: self.tick,
            },
        );
    }

    pub(super) fn clear(&mut self) {
        self.entries.clear();
    }

    #[cfg(test)]
    pub(super) fn count_matching(&self, pred: impl Fn(&V) -> bool) -> usize {
        self.entries.values().filter(|e| pred(&e.value)).count()
    }

    #[cfg(test)]
    pub(super) fn evictions(&self) -> u64 {
        self.evictions
    }
}
