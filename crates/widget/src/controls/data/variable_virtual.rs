//! Variable-height Fenwick-tree virtualized index, key-based scroll anchoring, multi-column
//! [`VirtualGrid`] metrics, and windowed semantic/accessibility snapshots (ADR-0033).

use std::collections::HashMap;
use std::ops::Range;

/// Semantic scroll action exposed by virtualized lists/grids for AI Agents and screen readers.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum VirtualScrollAction {
    ScrollToIndex(usize),
    ScrollBy(f32),
}

/// Windowed semantic & accessibility metadata for large virtualized containers.
///
/// Prevents O(N) serialization of 100,000+ rows into the Semantic Tree or OS accessibility tree
/// while preserving total cardinality and sentinel hints for assistive technology pagination.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WindowedSemanticsSnapshot {
    pub total_count: usize,
    pub visible_start: usize,
    pub visible_end: usize,
    pub has_prev_sentinel: bool,
    pub has_next_sentinel: bool,
}

impl WindowedSemanticsSnapshot {
    pub fn from_range(total_count: usize, range: Range<usize>) -> Self {
        let start = range.start.min(total_count);
        let end = range.end.min(total_count).max(start);
        Self {
            total_count,
            visible_start: start,
            visible_end: end,
            has_prev_sentinel: start > 0,
            has_next_sentinel: end < total_count,
        }
    }
}

/// Fenwick-tree backed prefix-sum index supporting O(log N) variable-height updates and offset
/// lookups across 100,000+ virtualized rows.
#[derive(Debug, Clone)]
pub struct VariableHeightIndex {
    heights: Vec<f32>,
    bit: Vec<f64>,
    estimated_height: f32,
}

impl VariableHeightIndex {
    pub fn new(count: usize, estimated_height: f32) -> Self {
        let est = if estimated_height.is_finite() && estimated_height > 0.0 {
            estimated_height
        } else {
            44.0
        };
        let heights = vec![est; count];
        let mut bit = vec![0.0_f64; count + 1];
        for i in 1..=count {
            bit[i] += f64::from(est);
            let parent = i + (i & i.wrapping_neg());
            if parent <= count {
                bit[parent] += bit[i];
            }
        }
        Self {
            heights,
            bit,
            estimated_height: est,
        }
    }

    pub fn len(&self) -> usize {
        self.heights.len()
    }

    pub fn is_empty(&self) -> bool {
        self.heights.is_empty()
    }

    pub fn estimated_height(&self) -> f32 {
        self.estimated_height
    }

    pub fn height_of(&self, index: usize) -> f32 {
        self.heights
            .get(index)
            .copied()
            .unwrap_or(self.estimated_height)
    }

    /// Updates the measured height of row `index` in O(log N).
    pub fn set_measured_height(&mut self, index: usize, height: f32) {
        if index >= self.heights.len() || !height.is_finite() || height <= 0.0 {
            return;
        }
        let delta = f64::from(height) - f64::from(self.heights[index]);
        if delta.abs() <= 1e-6 {
            return;
        }
        self.heights[index] = height;
        let mut i = index + 1;
        while i < self.bit.len() {
            self.bit[i] += delta;
            i += i & i.wrapping_neg();
        }
    }

    /// Returns the cumulative vertical offset (top Y) of row `index` in O(log N).
    pub fn offset_of(&self, index: usize) -> f32 {
        let mut i = index.min(self.heights.len());
        let mut sum = 0.0_f64;
        while i > 0 {
            sum += self.bit[i];
            i -= i & i.wrapping_neg();
        }
        sum as f32
    }

    /// Returns total scrollable height of all rows in O(log N).
    pub fn total_height(&self) -> f32 {
        self.offset_of(self.heights.len())
    }

    /// Maximum valid scroll offset for a viewport of `viewport_height`.
    pub fn max_scroll_offset(&self, viewport_height: f32) -> f32 {
        let vp = if viewport_height.is_finite() {
            viewport_height.max(0.0)
        } else {
            0.0
        };
        (self.total_height() - vp).max(0.0)
    }

    /// Finds the first row whose bottom edge exceeds `scroll_y` in O(log N) via Fenwick binary lifting.
    pub fn index_at_offset(&self, scroll_y: f32) -> usize {
        if self.heights.is_empty() || !scroll_y.is_finite() || scroll_y <= 0.0 {
            return 0;
        }
        let target = f64::from(scroll_y);
        let n = self.heights.len();
        let mut idx = 0usize;
        let mut acc = 0.0_f64;
        let mut step = n.next_power_of_two();
        while step > 0 {
            let next = idx + step;
            if next <= n && acc + self.bit[next] <= target {
                acc += self.bit[next];
                idx = next;
            }
            step >>= 1;
        }
        idx.min(n.saturating_sub(1))
    }

    /// Computes the half-open row range `[start, end)` visible in `viewport_height` at `scroll_y`
    /// plus `overscan` buffer rows on each side.
    pub fn visible_range(
        &self,
        scroll_y: f32,
        viewport_height: f32,
        overscan: usize,
    ) -> Range<usize> {
        if self.heights.is_empty() || !viewport_height.is_finite() || viewport_height <= 0.0 {
            return 0..0;
        }
        let clamped_y = if scroll_y.is_finite() {
            scroll_y.clamp(0.0, self.max_scroll_offset(viewport_height))
        } else {
            0.0
        };
        let first = self.index_at_offset(clamped_y);
        let bottom_y = clamped_y + viewport_height;
        let mut last = self.index_at_offset(bottom_y);
        if self.offset_of(last) < bottom_y && last < self.heights.len() {
            last += 1;
        }
        let start = first.saturating_sub(overscan);
        let end = last.saturating_add(overscan).min(self.heights.len());
        start..end
    }

    /// Applies a semantic [`VirtualScrollAction`] and returns the clamped new scroll offset.
    pub fn apply_scroll_action(
        &self,
        action: VirtualScrollAction,
        current_scroll_y: f32,
        viewport_height: f32,
    ) -> f32 {
        let max_scroll = self.max_scroll_offset(viewport_height);
        let raw = match action {
            VirtualScrollAction::ScrollToIndex(idx) => {
                self.offset_of(idx.min(self.heights.len().saturating_sub(1)))
            }
            VirtualScrollAction::ScrollBy(delta) => {
                if delta.is_finite() {
                    current_scroll_y + delta
                } else {
                    current_scroll_y
                }
            }
        };
        if raw.is_finite() {
            raw.clamp(0.0, max_scroll)
        } else {
            0.0
        }
    }
}

/// Stable business-key scroll anchor preventing viewport jumps when items are prepended/removed.
#[derive(Debug, Clone, PartialEq)]
pub struct ScrollAnchor {
    pub item_key: String,
    /// Visual distance from the viewport top to the anchored item's top edge (`item_top - scroll_y`).
    pub relative_top_px: f32,
}

impl ScrollAnchor {
    pub fn capture(item_key: impl Into<String>, item_top_y: f32, scroll_y: f32) -> Self {
        Self {
            item_key: item_key.into(),
            relative_top_px: item_top_y - scroll_y,
        }
    }

    /// Recomputes `scroll_y` after a data mutation so the anchored `item_key` stays pinned at its
    /// exact previous visual offset within the viewport.
    pub fn reconcile_scroll_y<F>(
        &self,
        find_index_by_key: F,
        new_index: &VariableHeightIndex,
        viewport_height: f32,
        fallback_scroll_y: f32,
    ) -> f32
    where
        F: FnOnce(&str) -> Option<usize>,
    {
        let max_scroll = new_index.max_scroll_offset(viewport_height);
        if let Some(idx) = find_index_by_key(&self.item_key) {
            let new_top = new_index.offset_of(idx);
            (new_top - self.relative_top_px).clamp(0.0, max_scroll)
        } else {
            fallback_scroll_y.clamp(0.0, max_scroll)
        }
    }
}

/// Bounded LRU state pool keyed by stable business `ItemKey` for virtualized item local state.
#[derive(Debug, Clone)]
pub struct VirtualKeyedStatePool<V> {
    capacity: usize,
    tick: u64,
    entries: HashMap<String, (u64, V)>,
}

impl<V> VirtualKeyedStatePool<V> {
    pub fn new(capacity: usize) -> Self {
        Self {
            capacity: capacity.max(1),
            tick: 0,
            entries: HashMap::new(),
        }
    }

    pub fn get_or_insert_with(&mut self, key: &str, init: impl FnOnce() -> V) -> &mut V {
        self.tick = self.tick.wrapping_add(1);
        let now = self.tick;
        if !self.entries.contains_key(key) {
            if self.entries.len() >= self.capacity
                && let Some(oldest_key) = self
                    .entries
                    .iter()
                    .min_by_key(|(_, (t, _))| *t)
                    .map(|(k, _)| k.clone())
            {
                self.entries.remove(&oldest_key);
            }
            self.entries.insert(key.to_string(), (now, init()));
        } else if let Some(entry) = self.entries.get_mut(key) {
            entry.0 = now;
        }
        &mut self.entries.get_mut(key).expect("inserted entry").1
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Multi-column virtualized grid geometry helper.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct VirtualGridMetrics {
    pub total_items: usize,
    pub columns: usize,
    pub row_height: f32,
    pub row_gap: f32,
}

impl VirtualGridMetrics {
    pub fn new(total_items: usize, columns: usize, row_height: f32, row_gap: f32) -> Self {
        Self {
            total_items,
            columns: columns.max(1),
            row_height: row_height.max(1.0),
            row_gap: row_gap.max(0.0),
        }
    }

    pub fn total_rows(&self) -> usize {
        self.total_items.div_ceil(self.columns)
    }

    pub fn total_height(&self) -> f32 {
        let rows = self.total_rows();
        if rows == 0 {
            0.0
        } else {
            rows as f32 * self.row_height + (rows.saturating_sub(1)) as f32 * self.row_gap
        }
    }

    /// Returns the half-open item index range `[start_item, end_item)` visible for `scroll_y`.
    pub fn visible_item_range(
        &self,
        scroll_y: f32,
        viewport_height: f32,
        overscan_rows: usize,
    ) -> Range<usize> {
        let total_rows = self.total_rows();
        if total_rows == 0 || !viewport_height.is_finite() || viewport_height <= 0.0 {
            return 0..0;
        }
        let stride = (self.row_height + self.row_gap).max(1.0);
        let max_scroll = (self.total_height() - viewport_height).max(0.0);
        let clamped_y = if scroll_y.is_finite() {
            scroll_y.clamp(0.0, max_scroll)
        } else {
            0.0
        };
        let first_row = (clamped_y / stride).floor().max(0.0) as usize;
        let end_row = ((clamped_y + viewport_height) / stride).ceil().max(0.0) as usize;
        let start_row = first_row.saturating_sub(overscan_rows).min(total_rows);
        let last_row = end_row.saturating_add(overscan_rows).min(total_rows);
        let start_item = (start_row * self.columns).min(self.total_items);
        let end_item = (last_row * self.columns).min(self.total_items);
        start_item..end_item
    }
}
