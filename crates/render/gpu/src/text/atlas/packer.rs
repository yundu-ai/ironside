//! Pure-CPU Skyline bin packer, 1px zero-border staging, and generic multi-page LRU pool
//! shared by the independent `R8Unorm` mask and `Rgba8Unorm(Srgb)` color atlas channels.

pub(super) const ATLAS_SIZE: u32 = 1024;
pub(super) const MAX_RETAINED_PAGES: usize = 4;

/// Physical texture channel inside [`super::GlyphAtlas`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GlyphChannel {
    /// 1-byte-per-pixel `R8Unorm` grayscale coverage mask tinted by text foreground color.
    Mask,
    /// 4-byte-per-pixel `Rgba8Unorm(Srgb)` full-color texture (SBIX / CBDT / COLR) rendered as-is.
    Color,
}

/// Identifies a specific texture page within one of the two physically separated atlas pools.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct AtlasPageRef {
    pub channel: GlyphChannel,
    pub index: usize,
}

#[derive(Debug, Clone, Copy)]
struct SkylineNode {
    x: u32,
    y: u32,
    width: u32,
}

/// 2D Skyline bottom-left bin packer reserving a 1px transparent perimeter around every glyph.
pub(super) struct SkylinePacker {
    size: u32,
    skyline: Vec<SkylineNode>,
}

impl SkylinePacker {
    pub(super) fn new(size: u32) -> Self {
        let mut packer = Self {
            size,
            skyline: Vec::new(),
        };
        packer.reset();
        packer
    }

    pub(super) fn reset(&mut self) {
        self.skyline.clear();
        self.skyline.push(SkylineNode {
            x: 0,
            y: 0,
            width: self.size,
        });
    }

    /// Reserves a `(width + 2) x (height + 2)` padded slot and returns its top-left origin `(x, y)`.
    /// The glyph interior occupies `(x + 1 .. x + 1 + width, y + 1 .. y + 1 + height)`.
    pub(super) fn allocate(&mut self, width: u32, height: u32) -> Option<(u32, u32)> {
        let req_w = width.checked_add(2)?;
        let req_h = height.checked_add(2)?;
        if req_w > self.size || req_h > self.size {
            return None;
        }
        let mut best: Option<(usize, u32, u32)> = None;

        for i in 0..self.skyline.len() {
            if let Some(y) = self.fit_at(i, req_w, req_h) {
                let top = y + req_h;
                if best.is_none_or(|(_, best_top, best_y)| {
                    top < best_top || (top == best_top && y < best_y)
                }) {
                    best = Some((i, top, y));
                }
            }
        }

        let (idx, _, y) = best?;
        let x = self.skyline[idx].x;
        let new_node = SkylineNode {
            x,
            y: y + req_h,
            width: req_w,
        };
        self.skyline.insert(idx, new_node);

        // Shrink or remove overlapped skyline segments to the right.
        let i = idx + 1;
        while i < self.skyline.len() {
            let prev_end = self.skyline[i - 1].x + self.skyline[i - 1].width;
            if self.skyline[i].x < prev_end {
                let shrink = prev_end - self.skyline[i].x;
                if self.skyline[i].width <= shrink {
                    self.skyline.remove(i);
                    continue;
                }
                self.skyline[i].x += shrink;
                self.skyline[i].width -= shrink;
                break;
            }
            break;
        }

        // Merge adjacent segments with identical height.
        let mut m = 0;
        while m + 1 < self.skyline.len() {
            if self.skyline[m].y == self.skyline[m + 1].y {
                self.skyline[m].width += self.skyline[m + 1].width;
                self.skyline.remove(m + 1);
            } else {
                m += 1;
            }
        }

        Some((x, y))
    }

    fn fit_at(&self, mut idx: usize, req_w: u32, req_h: u32) -> Option<u32> {
        let x = self.skyline[idx].x;
        if x.checked_add(req_w)? > self.size {
            return None;
        }
        let mut width_left = req_w;
        let mut max_y = self.skyline[idx].y;
        while width_left > 0 {
            let node = self.skyline.get(idx)?;
            max_y = max_y.max(node.y);
            if max_y.checked_add(req_h)? > self.size {
                return None;
            }
            if node.width >= width_left {
                return Some(max_y);
            }
            width_left -= node.width;
            idx += 1;
        }
        Some(max_y)
    }
}

/// Copies a `width x height` tightly packed bitmap (`bpp` bytes per pixel) into a
/// `(width + 2) x (height + 2)` buffer whose 1px perimeter is strictly zeroed, preventing
/// bilinear edge bleeding from neighbors or recycled LRU pages.
#[cfg(test)]
pub(super) fn pack_with_zero_border(width: u32, height: u32, bpp: usize, src: &[u8]) -> Vec<u8> {
    let padded_w = (width as usize) + 2;
    let padded_h = (height as usize) + 2;
    let row_bytes = (width as usize) * bpp;
    let padded_stride = padded_w * bpp;
    let mut out = vec![0u8; padded_stride * padded_h];
    for row in 0..(height as usize) {
        let src_start = row * row_bytes;
        let src_end = src_start + row_bytes;
        if src_end > src.len() {
            break;
        }
        let dst_start = (row + 1) * padded_stride + bpp;
        out[dst_start..dst_start + row_bytes].copy_from_slice(&src[src_start..src_end]);
    }
    out
}

pub(super) struct PooledPage<T> {
    pub(super) payload: T,
    packer: SkylinePacker,
    pub(super) last_used_frame: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct SlotAllocation {
    pub(super) page_index: usize,
    pub(super) x: u32,
    pub(super) y: u32,
    pub(super) evicted_page: Option<usize>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct ReclaimEvent {
    pub(super) evicted_page: usize,
    pub(super) remapped: Option<(usize, usize)>,
}

/// Independent multi-page Skyline + LRU pool for a single glyph channel.
pub(super) struct PagedPool<T> {
    page_size: u32,
    max_retained_pages: usize,
    pages: Vec<PooledPage<T>>,
    evictions: u64,
}

impl<T> PagedPool<T> {
    pub(super) fn new(page_size: u32, max_retained_pages: usize) -> Self {
        Self {
            page_size,
            max_retained_pages: max_retained_pages.max(1),
            pages: Vec::new(),
            evictions: 0,
        }
    }

    pub(super) fn page_size(&self) -> u32 {
        self.page_size
    }

    #[cfg(test)]
    pub(super) fn page_count(&self) -> usize {
        self.pages.len()
    }

    #[cfg(test)]
    pub(super) fn evictions(&self) -> u64 {
        self.evictions
    }

    pub(super) fn get(&self, index: usize) -> Option<&T> {
        self.pages.get(index).map(|p| &p.payload)
    }

    pub(super) fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        self.pages.get_mut(index).map(|p| &mut p.payload)
    }

    pub(super) fn payloads_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.pages.iter_mut().map(|p| &mut p.payload)
    }

    pub(super) fn touch(&mut self, index: usize, frame_index: u64) {
        if let Some(page) = self.pages.get_mut(index) {
            page.last_used_frame = frame_index;
        }
    }

    pub(super) fn clear(&mut self, frame_index: u64) {
        for page in &mut self.pages {
            page.packer.reset();
            page.last_used_frame = frame_index;
        }
    }

    /// Reclaims any temporarily overflowed pages above `max_retained_pages` using LRU order.
    pub(super) fn reclaim_overflow(&mut self) -> Vec<ReclaimEvent> {
        let mut events = Vec::new();
        while self.pages.len() > self.max_retained_pages {
            let victim = self
                .pages
                .iter()
                .enumerate()
                .min_by_key(|(_, p)| p.last_used_frame)
                .map(|(idx, _)| idx)
                .unwrap_or(0);
            self.evictions += 1;
            let last_idx = self.pages.len() - 1;
            let remapped = if victim != last_idx {
                self.pages.swap_remove(victim);
                Some((last_idx, victim))
            } else {
                self.pages.pop();
                None
            };
            events.push(ReclaimEvent {
                evicted_page: victim,
                remapped,
            });
        }
        events
    }

    /// Allocates a `(width + 2) x (height + 2)` slot in this channel, growing lazily up to
    /// `max_retained_pages`, recycling an untouched LRU page when full, or temporarily growing
    /// if every existing page was already touched during `frame_index`.
    pub(super) fn allocate_slot(
        &mut self,
        width: u32,
        height: u32,
        frame_index: u64,
        create_payload: impl FnOnce() -> T,
    ) -> Option<SlotAllocation> {
        if width.checked_add(2)? > self.page_size || height.checked_add(2)? > self.page_size {
            return None;
        }

        // Try fitting into any existing page first (starting from the newest).
        for idx in (0..self.pages.len()).rev() {
            if let Some((x, y)) = self.pages[idx].packer.allocate(width, height) {
                self.pages[idx].last_used_frame = frame_index;
                return Some(SlotAllocation {
                    page_index: idx,
                    x,
                    y,
                    evicted_page: None,
                });
            }
        }

        if self.pages.len() < self.max_retained_pages {
            let mut page = PooledPage {
                payload: create_payload(),
                packer: SkylinePacker::new(self.page_size),
                last_used_frame: frame_index,
            };
            let (x, y) = page.packer.allocate(width, height)?;
            self.pages.push(page);
            return Some(SlotAllocation {
                page_index: self.pages.len() - 1,
                x,
                y,
                evicted_page: None,
            });
        }

        // Recycle the least recently used page not touched in the current frame; if all pages
        // were touched this frame, grow temporarily and let begin_frame() reclaim cleanly next.
        let candidate = self
            .pages
            .iter()
            .enumerate()
            .filter(|(_, p)| p.last_used_frame < frame_index)
            .min_by_key(|(_, p)| p.last_used_frame)
            .map(|(idx, _)| idx);

        if let Some(victim) = candidate {
            self.pages[victim].packer.reset();
            self.pages[victim].last_used_frame = frame_index;
            self.evictions += 1;
            let (x, y) = self.pages[victim].packer.allocate(width, height)?;
            Some(SlotAllocation {
                page_index: victim,
                x,
                y,
                evicted_page: Some(victim),
            })
        } else {
            let mut page = PooledPage {
                payload: create_payload(),
                packer: SkylinePacker::new(self.page_size),
                last_used_frame: frame_index,
            };
            let (x, y) = page.packer.allocate(width, height)?;
            self.pages.push(page);
            Some(SlotAllocation {
                page_index: self.pages.len() - 1,
                x,
                y,
                evicted_page: None,
            })
        }
    }
}
