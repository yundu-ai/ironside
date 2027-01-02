//! Pure state model for virtualized [`super::DataTable`]: sorting, column visibility & resizing,
//! single/range/multi selection, keyboard row navigation, and row context menu (issue 24).

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fmt;
use std::rc::Rc;

use ironside_core::geometry::Point;

type CellComparator = Rc<dyn Fn(&str, &str) -> Ordering>;

/// Comparison strategy used when sorting a [`TableColumn`].
#[derive(Clone, Default)]
pub enum ColumnSortMode {
    /// Standard UTF-8 lexicographical order.
    #[default]
    Lexical,
    /// Parses trimmed values as `f64` (falling back to lexical order for non-numeric strings).
    Numeric,
    /// Caller-supplied comparison function.
    Custom(CellComparator),
}

impl fmt::Debug for ColumnSortMode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Lexical => f.write_str("Lexical"),
            Self::Numeric => f.write_str("Numeric"),
            Self::Custom(_) => f.write_str("Custom(<fn>)"),
        }
    }
}

impl PartialEq for ColumnSortMode {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Lexical, Self::Lexical) | (Self::Numeric, Self::Numeric) => true,
            (Self::Custom(a), Self::Custom(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

/// Sort direction for a [`TableColumn`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SortDirection {
    Ascending,
    Descending,
}

impl SortDirection {
    pub const fn as_semantic_str(self) -> &'static str {
        match self {
            Self::Ascending => "ascending",
            Self::Descending => "descending",
        }
    }
}

/// Column definition inside [`TableState`].
#[derive(Debug, Clone, PartialEq)]
pub struct TableColumn {
    pub id: String,
    pub title: String,
    pub width: f32,
    pub min_width: f32,
    pub visible: bool,
    pub sortable: bool,
    pub sort_mode: ColumnSortMode,
}

impl TableColumn {
    pub fn new(id: impl Into<String>, title: impl Into<String>, width: f32) -> Self {
        Self {
            id: id.into(),
            title: title.into(),
            width: width.max(40.0),
            min_width: 40.0,
            visible: true,
            sortable: true,
            sort_mode: ColumnSortMode::Lexical,
        }
    }

    pub fn min_width(mut self, min_width: f32) -> Self {
        self.min_width = min_width.max(20.0);
        self.width = self.width.max(self.min_width);
        self
    }

    pub fn sortable(mut self, sortable: bool) -> Self {
        self.sortable = sortable;
        self
    }

    /// Configures numeric (`f64`) comparison for this column so `"2" < "10"`.
    pub fn numeric(mut self) -> Self {
        self.sort_mode = ColumnSortMode::Numeric;
        self
    }

    /// Configures a custom cell comparator for sorting this column.
    pub fn sort_by(mut self, cmp: impl Fn(&str, &str) -> Ordering + 'static) -> Self {
        self.sort_mode = ColumnSortMode::Custom(Rc::new(cmp));
        self
    }
}

/// Single logical row inside [`super::DataTable`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableRowData {
    pub id: String,
    pub cells: Vec<String>,
}

impl TableRowData {
    pub fn new(id: impl Into<String>, cells: Vec<String>) -> Self {
        Self {
            id: id.into(),
            cells,
        }
    }
}

/// Action entry shown inside a row's right-click context menu overlay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContextMenuItem {
    pub id: String,
    pub label: String,
}

impl ContextMenuItem {
    pub fn new(id: impl Into<String>, label: impl Into<String>) -> Self {
        Self {
            id: id.into(),
            label: label.into(),
        }
    }
}

/// Interactive state for [`super::DataTable`].
#[derive(Debug, Clone, PartialEq)]
pub struct TableState {
    pub columns: Vec<TableColumn>,
    pub sort: Option<(String, SortDirection)>,
    pub selected_rows: BTreeSet<String>,
    pub anchor_row: Option<usize>,
    pub focused_row: Option<usize>,
    pub columns_popover_open: bool,
    pub context_menu: Option<(String, Point<f32>)>,
    /// Active column resize drag `(col_id, start_global_x, initial_width)`.
    pub resizing_column: Option<(String, f32, f32)>,
}

impl TableState {
    pub fn new(columns: Vec<TableColumn>) -> Self {
        Self {
            columns,
            sort: None,
            selected_rows: BTreeSet::new(),
            anchor_row: None,
            focused_row: None,
            columns_popover_open: false,
            context_menu: None,
            resizing_column: None,
        }
    }

    /// Cycles sort state for `col_id`: `None -> Ascending -> Descending -> None`.
    pub fn toggle_sort(&mut self, col_id: &str) {
        let sortable = self
            .columns
            .iter()
            .find(|c| c.id == col_id)
            .is_some_and(|c| c.sortable);
        if !sortable {
            return;
        }
        self.sort = match &self.sort {
            Some((id, SortDirection::Ascending)) if id == col_id => {
                Some((col_id.to_string(), SortDirection::Descending))
            }
            Some((id, SortDirection::Descending)) if id == col_id => None,
            _ => Some((col_id.to_string(), SortDirection::Ascending)),
        };
    }

    pub fn sort_for(&self, col_id: &str) -> Option<SortDirection> {
        self.sort
            .as_ref()
            .and_then(|(id, dir)| (id == col_id).then_some(*dir))
    }

    /// Toggles visibility of `col_id` (keeps at least one visible column).
    pub fn toggle_column_visible(&mut self, col_id: &str) {
        let visible_count = self.columns.iter().filter(|c| c.visible).count();
        if let Some(col) = self.columns.iter_mut().find(|c| c.id == col_id) {
            if col.visible && visible_count <= 1 {
                return;
            }
            col.visible = !col.visible;
        }
    }

    /// Updates the logical width of `col_id`, clamped to its `min_width`.
    pub fn resize_column(&mut self, col_id: &str, new_width: f32) {
        if !new_width.is_finite() {
            return;
        }
        if let Some(col) = self.columns.iter_mut().find(|c| c.id == col_id) {
            col.width = new_width.max(col.min_width);
        }
    }

    /// Returns row indices sorted according to `self.sort`.
    pub fn sorted_indices(&self, rows: &[TableRowData]) -> Vec<usize> {
        let mut indices: Vec<usize> = (0..rows.len()).collect();
        let Some((col_id, dir)) = &self.sort else {
            return indices;
        };
        let Some(col_idx) = self.columns.iter().position(|c| &c.id == col_id) else {
            return indices;
        };
        let sort_mode = &self.columns[col_idx].sort_mode;
        indices.sort_by(|&a, &b| {
            let va = rows[a].cells.get(col_idx).map(String::as_str).unwrap_or("");
            let vb = rows[b].cells.get(col_idx).map(String::as_str).unwrap_or("");
            let ord = match sort_mode {
                ColumnSortMode::Lexical => va.cmp(vb),
                ColumnSortMode::Numeric => {
                    match (va.trim().parse::<f64>(), vb.trim().parse::<f64>()) {
                        (Ok(na), Ok(nb)) => na.total_cmp(&nb),
                        _ => va.cmp(vb),
                    }
                }
                ColumnSortMode::Custom(cmp) => cmp(va, vb),
            };
            match dir {
                SortDirection::Ascending => ord,
                SortDirection::Descending => ord.reverse(),
            }
        });
        indices
    }

    /// Applies single, Shift-range, or Ctrl/Cmd-multi selection at sorted row position `index`.
    pub fn select_row(&mut self, ordered_ids: &[String], index: usize, shift: bool, multi: bool) {
        let Some(row_id) = ordered_ids.get(index) else {
            return;
        };
        if shift && let Some(anchor) = self.anchor_row {
            let lo = anchor.min(index);
            let hi = anchor.max(index).min(ordered_ids.len() - 1);
            if !multi {
                self.selected_rows.clear();
            }
            for id in &ordered_ids[lo..=hi] {
                self.selected_rows.insert(id.clone());
            }
        } else if multi {
            if !self.selected_rows.remove(row_id) {
                self.selected_rows.insert(row_id.clone());
            }
            self.anchor_row = Some(index);
        } else {
            self.selected_rows.clear();
            self.selected_rows.insert(row_id.clone());
            self.anchor_row = Some(index);
        }
        self.focused_row = Some(index);
    }

    /// Moves focused row by `delta` with optional Shift range extension.
    pub fn move_focus(&mut self, ordered_ids: &[String], delta: isize, shift: bool) {
        if ordered_ids.is_empty() {
            return;
        }
        let cur = self.focused_row.unwrap_or(0) as isize;
        let next = (cur + delta).clamp(0, (ordered_ids.len() - 1) as isize) as usize;
        self.select_row(ordered_ids, next, shift, false);
    }

    pub fn open_context_menu(&mut self, row_id: impl Into<String>, position: Point<f32>) {
        self.context_menu = Some((row_id.into(), position));
    }

    pub fn close_context_menu(&mut self) {
        self.context_menu = None;
    }
}
