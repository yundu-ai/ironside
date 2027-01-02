//! 10,000+ variable-height virtualized activity archive indexing, deterministic entry synthesis,
//! and fast case-insensitive search filtering for Daypulse.

use std::fmt::Write as _;

use ironside_widget::controls::VariableHeightIndex;

use super::model::{HobbyCategory, SessionEntry};

/// Logical height (px) of the virtualized History archive viewport shared by UI and SemanticTree.
pub const HISTORY_VIEWPORT_HEIGHT: f32 = 460.0;
/// Overscan buffer rows mounted above and below the visible window.
pub const HISTORY_OVERSCAN_ROWS: usize = 2;
/// Compact history row height (px).
pub const HISTORY_SHORT_ROW_HEIGHT: f32 = 58.0;
/// Tall editorial journal row height (px, every 3rd row).
pub const HISTORY_TALL_ROW_HEIGHT: f32 = 84.0;

/// Materialized view model for a single row in the 10,000+ virtualized History archive.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HistoryRowItem {
    pub raw_index: usize,
    pub category: HobbyCategory,
    pub title: String,
    pub subtitle: String,
    pub duration_min: u32,
    pub is_tall: bool,
    pub is_live_session: bool,
}

/// Deterministic variable height (`84px` for every 3rd row, `58px` otherwise).
pub const fn history_row_height(raw_index: usize) -> f32 {
    if raw_index % 3 == 0 {
        HISTORY_TALL_ROW_HEIGHT
    } else {
        HISTORY_SHORT_ROW_HEIGHT
    }
}

/// Builds a Fenwick-tree backed [`VariableHeightIndex`] covering all `count` archive items.
pub fn build_variable_history_index(count: usize) -> VariableHeightIndex {
    let mut index = VariableHeightIndex::new(count, HISTORY_SHORT_ROW_HEIGHT);
    let mut i = 0;
    while i < count {
        index.set_measured_height(i, HISTORY_TALL_ROW_HEIGHT);
        i += 3;
    }
    index
}

/// Resolves a single item from live `sessions` (at top) or deterministic synthetic archive entries.
pub fn resolve_history_item(sessions: &[SessionEntry], raw_index: usize) -> HistoryRowItem {
    let is_tall = raw_index % 3 == 0;
    if let Some(entry) = sessions.get(raw_index) {
        let subtitle = if entry.notes.trim().is_empty() {
            format!("{} · Live session", entry.category.label())
        } else {
            format!("{} · {}", entry.category.label(), entry.notes)
        };
        return HistoryRowItem {
            raw_index,
            category: entry.category,
            title: entry.title.clone(),
            subtitle,
            duration_min: entry.duration_min,
            is_tall,
            is_live_session: true,
        };
    }

    let cat = HobbyCategory::ALL[raw_index % HobbyCategory::ALL.len()];
    let duration_min = 15 + ((raw_index % 4) as u32) * 15;
    let title = format!("#{} · {} session", raw_index + 1, cat.label());
    let subtitle = if is_tall {
        format!(
            "{} · Deep focus archive notes & highlights",
            cat.volume_label()
        )
    } else {
        format!("{} · Quick archive log", cat.volume_label())
    };
    HistoryRowItem {
        raw_index,
        category: cat,
        title,
        subtitle,
        duration_min,
        is_tall,
        is_live_session: false,
    }
}

/// Computes matching raw indices and their variable-height Fenwick index for `query`.
pub fn build_filtered_history(
    sessions: &[SessionEntry],
    total_count: usize,
    query: &str,
) -> (Vec<usize>, VariableHeightIndex) {
    let q = query.trim().to_ascii_lowercase();
    if q.is_empty() {
        return (
            Vec::new(),
            VariableHeightIndex::new(0, HISTORY_SHORT_ROW_HEIGHT),
        );
    }

    let mut matched = Vec::new();
    let live_len = sessions.len().min(total_count);
    for (raw_index, entry) in sessions.iter().take(live_len).enumerate() {
        if entry.title.to_ascii_lowercase().contains(&q)
            || entry.notes.to_ascii_lowercase().contains(&q)
            || entry.category.label().to_ascii_lowercase().contains(&q)
            || entry.category.slug().contains(&q)
            || entry
                .category
                .volume_label()
                .to_ascii_lowercase()
                .contains(&q)
        {
            matched.push(raw_index);
        }
    }

    // Precompute O(1) category match flags for synthetic archive entries to keep 10k filtering sub-ms.
    let mut cat_matches_tall = [false; 5];
    let mut cat_matches_short = [false; 5];
    for (idx, cat) in HobbyCategory::ALL.iter().enumerate() {
        let base = format!("{} session {}", cat.label(), cat.volume_label()).to_ascii_lowercase();
        let tall_text = format!("{base} deep focus archive notes & highlights");
        let short_text = format!("{base} quick archive log");
        cat_matches_tall[idx] = tall_text.contains(&q);
        cat_matches_short[idx] = short_text.contains(&q);
    }

    let check_numeric_or_hash = q.contains('#') || q.bytes().any(|b| b.is_ascii_digit());
    let mut num_buf = String::with_capacity(24);
    for raw_index in live_len..total_count {
        let cat_idx = raw_index % HobbyCategory::ALL.len();
        let is_tall = raw_index % 3 == 0;
        let hit = if is_tall {
            cat_matches_tall[cat_idx]
        } else {
            cat_matches_short[cat_idx]
        };
        if hit {
            matched.push(raw_index);
            continue;
        }
        if check_numeric_or_hash {
            num_buf.clear();
            let dur = 15 + ((raw_index % 4) as u32) * 15;
            let _ = write!(&mut num_buf, "#{} {}m", raw_index + 1, dur);
            if num_buf.contains(&q) {
                matched.push(raw_index);
            }
        }
    }

    let mut filtered_index = VariableHeightIndex::new(matched.len(), HISTORY_SHORT_ROW_HEIGHT);
    for (pos, &raw_index) in matched.iter().enumerate() {
        let h = history_row_height(raw_index);
        if (h - HISTORY_SHORT_ROW_HEIGHT).abs() > 0.5 {
            filtered_index.set_measured_height(pos, h);
        }
    }
    (matched, filtered_index)
}
