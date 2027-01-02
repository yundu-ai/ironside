//! Bounded LRU GPU texture cache shared by RGBA8 images, vector rasters, and YUV media planes.

use std::collections::HashMap;

use ironside_core::scene::ImageId;

#[derive(Debug)]
struct CacheEntry<V> {
    value: V,
    byte_size: usize,
    last_used: u64,
}

#[derive(Debug)]
pub(crate) struct TextureCache<V> {
    entries: HashMap<ImageId, CacheEntry<V>>,
    max_entries: usize,
    max_bytes: usize,
    total_bytes: usize,
    clock: u64,
}

impl<V> TextureCache<V> {
    pub(crate) fn new(max_entries: usize, max_bytes: usize) -> Self {
        Self {
            entries: HashMap::new(),
            max_entries,
            max_bytes,
            total_bytes: 0,
            clock: 0,
        }
    }

    pub(crate) fn set_limits(&mut self, max_entries: usize, max_bytes: usize) {
        self.max_entries = max_entries;
        self.max_bytes = max_bytes;
        self.evict_for_budget(0);
    }

    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }

    pub(crate) fn total_bytes(&self) -> usize {
        self.total_bytes
    }

    #[cfg(any(feature = "vector", test))]
    pub(crate) fn contains(&self, id: ImageId) -> bool {
        self.entries.contains_key(&id)
    }

    pub(crate) fn get(&self, id: ImageId) -> Option<&V> {
        self.entries.get(&id).map(|e| &e.value)
    }

    pub(crate) fn get_mut_and_touch(&mut self, id: ImageId) -> Option<&mut V> {
        let tick = self.next_tick();
        let entry = self.entries.get_mut(&id)?;
        entry.last_used = tick;
        Some(&mut entry.value)
    }

    pub(crate) fn touch(&mut self, id: ImageId) -> Option<&V> {
        let tick = self.next_tick();
        let entry = self.entries.get_mut(&id)?;
        entry.last_used = tick;
        Some(&entry.value)
    }

    pub(crate) fn insert(&mut self, id: ImageId, value: V, byte_size: usize) -> Vec<ImageId> {
        if let Some(old) = self.entries.remove(&id) {
            self.total_bytes = self.total_bytes.saturating_sub(old.byte_size);
        }
        if self.max_entries == 0 {
            return Vec::new();
        }

        let evicted = self.evict_for_budget(byte_size);
        let tick = self.next_tick();
        self.total_bytes = self.total_bytes.saturating_add(byte_size);
        self.entries.insert(
            id,
            CacheEntry {
                value,
                byte_size,
                last_used: tick,
            },
        );
        evicted
    }

    pub(crate) fn remove(&mut self, id: ImageId) -> Option<V> {
        let old = self.entries.remove(&id)?;
        self.total_bytes = self.total_bytes.saturating_sub(old.byte_size);
        Some(old.value)
    }

    pub(crate) fn retain(&mut self, mut keep: impl FnMut(ImageId) -> bool) {
        let mut new_total = 0usize;
        self.entries.retain(|&id, entry| {
            let kept = keep(id);
            if kept {
                new_total = new_total.saturating_add(entry.byte_size);
            }
            kept
        });
        self.total_bytes = new_total;
    }

    fn evict_for_budget(&mut self, incoming_bytes: usize) -> Vec<ImageId> {
        let mut evicted = Vec::new();
        let target_max_entries = if incoming_bytes > 0 {
            self.max_entries.saturating_sub(1)
        } else {
            self.max_entries
        };
        while !self.entries.is_empty()
            && (self.entries.len() > target_max_entries
                || (self.max_bytes > 0 && self.total_bytes + incoming_bytes > self.max_bytes))
        {
            let Some((&oldest_id, _)) =
                self.entries.iter().min_by_key(|(_, entry)| entry.last_used)
            else {
                break;
            };
            if let Some(removed) = self.entries.remove(&oldest_id) {
                self.total_bytes = self.total_bytes.saturating_sub(removed.byte_size);
                evicted.push(oldest_id);
            }
        }
        evicted
    }

    fn next_tick(&mut self) -> u64 {
        self.clock = self.clock.wrapping_add(1);
        self.clock
    }
}
