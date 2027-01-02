//! Unified single/multi-selection and drag-reorder state model shared by `VirtualList`,
//! `DataTable`, and `TreeView` (ADR-0039 §2).

use std::collections::BTreeSet;

/// Selection cardinality policy.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SelectionMode {
    Single,
    #[default]
    Multi,
}

/// Unified deterministic selection and focus-cursor state supporting single click,
/// Cmd/Ctrl disjoint toggle, Shift range extension, select-all, keyboard range extension,
/// and drag-reorder index preservation.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SelectionModel {
    mode: SelectionMode,
    selected: BTreeSet<usize>,
    anchor: Option<usize>,
    focus: Option<usize>,
}

impl Default for SelectionModel {
    fn default() -> Self {
        Self::new(SelectionMode::Multi)
    }
}

impl SelectionModel {
    pub fn new(mode: SelectionMode) -> Self {
        Self {
            mode,
            selected: BTreeSet::new(),
            anchor: None,
            focus: None,
        }
    }

    pub const fn mode(&self) -> SelectionMode {
        self.mode
    }

    pub fn selected(&self) -> &BTreeSet<usize> {
        &self.selected
    }

    pub fn len(&self) -> usize {
        self.selected.len()
    }

    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }

    pub fn is_selected(&self, index: usize) -> bool {
        self.selected.contains(&index)
    }

    pub const fn anchor(&self) -> Option<usize> {
        self.anchor
    }

    pub const fn focus(&self) -> Option<usize> {
        self.focus
    }

    pub fn clear(&mut self) {
        self.selected.clear();
        self.anchor = None;
        self.focus = None;
    }

    /// Plain click: replaces the selection with `index` and sets both anchor and focus.
    pub fn select_single(&mut self, index: usize) {
        self.selected.clear();
        self.selected.insert(index);
        self.anchor = Some(index);
        self.focus = Some(index);
    }

    /// Cmd/Ctrl+Click: toggles `index` independently in `Multi` mode (or selects single in `Single`).
    pub fn toggle_disjoint(&mut self, index: usize) {
        if self.mode == SelectionMode::Single {
            if self.selected.contains(&index) {
                self.clear();
            } else {
                self.select_single(index);
            }
            return;
        }
        if !self.selected.remove(&index) {
            self.selected.insert(index);
        }
        self.anchor = Some(index);
        self.focus = Some(index);
    }

    /// Shift+Click: selects the contiguous inclusive range `[anchor..=index]` in `Multi` mode.
    pub fn extend_range(&mut self, index: usize) {
        if self.mode == SelectionMode::Single {
            self.select_single(index);
            return;
        }
        let anchor = self.anchor.unwrap_or(index);
        let (lo, hi) = if anchor <= index {
            (anchor, index)
        } else {
            (index, anchor)
        };
        self.selected.clear();
        for i in lo..=hi {
            self.selected.insert(i);
        }
        self.anchor = Some(anchor);
        self.focus = Some(index);
    }

    /// Cmd/Ctrl+A: selects every index in `0..item_count` in `Multi` mode.
    pub fn select_all(&mut self, item_count: usize) {
        if self.mode == SelectionMode::Single || item_count == 0 {
            return;
        }
        self.selected = (0..item_count).collect();
        if self.anchor.is_none() {
            self.anchor = Some(0);
        }
        self.focus = Some(item_count - 1);
    }

    /// Arrow Up/Down navigation; when `shift == true`, extends range from `anchor`.
    pub fn move_focus(&mut self, delta: isize, item_count: usize, shift: bool) -> Option<usize> {
        if item_count == 0 {
            return None;
        }
        let current = self.focus.unwrap_or(0) as isize;
        let next = (current + delta).clamp(0, (item_count - 1) as isize) as usize;
        if shift {
            self.extend_range(next);
        } else {
            self.select_single(next);
        }
        Some(next)
    }

    /// Reorders an external `Vec<T>` by moving item `from` to `to` and remaps all selected indices,
    /// anchor, and focus consistently so selection tracks moved rows without corruption.
    pub fn drag_reorder<T>(&mut self, items: &mut Vec<T>, from: usize, to: usize) -> bool {
        let len = items.len();
        if from >= len || to >= len || from == to {
            return false;
        }
        let moved = items.remove(from);
        items.insert(to, moved);

        let remap = |idx: usize| -> usize {
            if idx == from {
                to
            } else if from < to && idx > from && idx <= to {
                idx - 1
            } else if to < from && idx >= to && idx < from {
                idx + 1
            } else {
                idx
            }
        };

        self.selected = self.selected.iter().copied().map(remap).collect();
        self.anchor = self.anchor.map(remap);
        self.focus = self.focus.map(remap);
        true
    }
}
