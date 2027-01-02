//! Domain model for the Daypulse flagship tactile tracker & Agent collaboration app (Ticket 06).

use ironside_core::i18n::{LocaleId, PluralCategory};
use ironside_core::text::TextEditorModel;
use ironside_engine::runtime::{
    AnimatedReorderState, CoverflowCarouselState, SheetTransitionState, SpringConfig, SpringState,
};
use ironside_widget::controls::{ScrollAnchor, VariableHeightIndex, WindowedSemanticsSnapshot};

use super::archive::{
    HISTORY_OVERSCAN_ROWS, HISTORY_SHORT_ROW_HEIGHT, HISTORY_VIEWPORT_HEIGHT, HistoryRowItem,
    build_filtered_history, build_variable_history_index, resolve_history_item,
};
pub use super::types::{DaypulseTab, HobbyCategory, SessionEntry};

/// Vertical stride (px) between ranked cards in Weekly Recap FLIP reordering.
pub const RECAP_ROW_STRIDE_PX: f32 = 76.0;

/// Complete single-source-of-truth state for the Daypulse flagship app.
#[derive(Debug, Clone)]
pub struct DaypulseState {
    pub active_tab: DaypulseTab,
    pub selected_day: usize,
    pub previous_weekly_goal_min: u32,
    pub weekly_goal_min: u32,
    pub sessions: Vec<SessionEntry>,
    pub next_session_id: u64,
    /// Virtualized 10,000+ variable-height history archive metadata.
    pub history_total_count: usize,
    pub history_index: VariableHeightIndex,
    pub history_scroll_y: f32,
    pub search_query: String,
    filtered_indices: Vec<usize>,
    filtered_index: VariableHeightIndex,
    /// Composer sheet fields.
    pub draft_category: HobbyCategory,
    pub draft_title: String,
    pub draft_notes: TextEditorModel,
    pub draft_duration_min: u32,
    /// 120Hz motion state machines.
    pub anim_clock_ms: u64,
    pub shelf_carousel: CoverflowCarouselState,
    pub recap_reorder: AnimatedReorderState,
    pub log_sheet: SheetTransitionState,
    pub tab_enter: SpringState,
    pub goal_progress: SpringState,
    /// Export count & background sync progress (`0..=100`) & locale.
    pub export_count: u64,
    pub sync_progress_pct: u8,
    pub locale: String,
}

impl Default for DaypulseState {
    fn default() -> Self {
        Self::with_sample_data()
    }
}

impl DaypulseState {
    pub fn with_sample_data() -> Self {
        let sessions = vec![
            SessionEntry {
                id: 1,
                category: HobbyCategory::Reading,
                title: "Piranesi".to_string(),
                notes: "Chapter 4 — labyrinth tides & statues".to_string(),
                duration_min: 45,
                day_index: 6,
            },
            SessionEntry {
                id: 2,
                category: HobbyCategory::Reading,
                title: "The Midnight Library".to_string(),
                notes: "Evening reading before sleep".to_string(),
                duration_min: 30,
                day_index: 6,
            },
            SessionEntry {
                id: 3,
                category: HobbyCategory::Music,
                title: "In Rainbows".to_string(),
                notes: "Vinyl spin — Weird Fishes / Reckoner".to_string(),
                duration_min: 60,
                day_index: 6,
            },
            SessionEntry {
                id: 4,
                category: HobbyCategory::Movies,
                title: "Past Lives".to_string(),
                notes: "A24 theatrical rewatch".to_string(),
                duration_min: 105,
                day_index: 5,
            },
            SessionEntry {
                id: 5,
                category: HobbyCategory::Movies,
                title: "Perfect Days".to_string(),
                notes: "Tokyo light & cassettes".to_string(),
                duration_min: 85,
                day_index: 0,
            },
            SessionEntry {
                id: 6,
                category: HobbyCategory::Photos,
                title: "Golden Hour Street Walk".to_string(),
                notes: "35mm prime downtown".to_string(),
                duration_min: 95,
                day_index: 2,
            },
            SessionEntry {
                id: 7,
                category: HobbyCategory::Gaming,
                title: "Hades II Run".to_string(),
                notes: "Cleared Surface route".to_string(),
                duration_min: 95,
                day_index: 4,
            },
        ];

        let history_total_count = 10_000;
        let history_index = build_variable_history_index(history_total_count);

        let mut state = Self {
            active_tab: DaypulseTab::Today,
            selected_day: 6,
            previous_weekly_goal_min: 360,
            weekly_goal_min: 480,
            sessions,
            next_session_id: 8,
            history_total_count,
            history_index,
            history_scroll_y: 0.0,
            search_query: String::new(),
            filtered_indices: Vec::new(),
            filtered_index: VariableHeightIndex::new(0, HISTORY_SHORT_ROW_HEIGHT),
            draft_category: HobbyCategory::Reading,
            draft_title: String::new(),
            draft_notes: TextEditorModel::new(),
            draft_duration_min: 45,
            anim_clock_ms: 0,
            shelf_carousel: CoverflowCarouselState::new(HobbyCategory::ALL.len()),
            recap_reorder: AnimatedReorderState::new(),
            log_sheet: SheetTransitionState::new(),
            tab_enter: SpringState::settled(1.0, SpringConfig::snappy()),
            goal_progress: SpringState::settled(100.0, SpringConfig::gentle()),
            export_count: 0,
            sync_progress_pct: 100,
            locale: "en-US".to_string(),
        };
        state.sync_recap_reorder(0);
        let init_pct = state.weekly_goal_percent().min(100) as f32;
        state.goal_progress = SpringState::settled(init_pct, SpringConfig::gentle());
        state
    }

    pub fn has_active_animation(&self) -> bool {
        self.shelf_carousel
            .next_deadline_ms(self.anim_clock_ms)
            .is_some()
            || self.recap_reorder.is_animating()
            || self
                .log_sheet
                .next_deadline_ms(self.anim_clock_ms)
                .is_some()
            || !self.tab_enter.is_settled()
            || !self.goal_progress.is_settled()
    }

    pub fn step_animations(&mut self, dt_ms: u64) -> bool {
        self.anim_clock_ms = self.anim_clock_ms.saturating_add(dt_ms.max(1));
        let now = self.anim_clock_ms;
        let a = self.shelf_carousel.step(now);
        let b = self.recap_reorder.step(now);
        let c = self.log_sheet.step(now);
        let d = self.tab_enter.step(now);
        let e = self.goal_progress.step(now);
        a || b || c || d || e
    }

    pub fn switch_tab(&mut self, tab: DaypulseTab) {
        if self.active_tab == tab {
            return;
        }
        self.active_tab = tab;
        self.tab_enter.snap(0.0, self.anim_clock_ms);
        self.tab_enter.set_target(1.0, self.anim_clock_ms);
    }

    pub fn toggle_log_sheet(&mut self) {
        let now = self.anim_clock_ms;
        if self.log_sheet.is_open() {
            self.log_sheet.dismiss(now);
        } else {
            self.log_sheet.open(now);
        }
    }

    pub fn set_log_sheet_open(&mut self, open: bool) {
        let now = self.anim_clock_ms;
        if open {
            self.log_sheet.open(now);
        } else {
            self.log_sheet.dismiss(now);
        }
    }

    pub fn select_shelf(&mut self, index: usize) {
        let now = self.anim_clock_ms;
        self.shelf_carousel.select(index, now);
    }

    pub fn set_search_query(&mut self, query: String) {
        let trimmed_changed = self.search_query != query;
        self.search_query = query;
        if self.search_query.trim().is_empty() {
            self.filtered_indices.clear();
            self.filtered_index = VariableHeightIndex::new(0, HISTORY_SHORT_ROW_HEIGHT);
        } else {
            let (matched, index) = build_filtered_history(
                &self.sessions,
                self.history_total_count,
                &self.search_query,
            );
            self.filtered_indices = matched;
            self.filtered_index = index;
        }
        if trimmed_changed {
            self.history_scroll_y = 0.0;
        } else {
            let max_y = self
                .active_history_index()
                .max_scroll_offset(HISTORY_VIEWPORT_HEIGHT);
            self.history_scroll_y = self.history_scroll_y.clamp(0.0, max_y);
        }
    }

    pub fn is_history_filtered(&self) -> bool {
        !self.search_query.trim().is_empty()
    }

    pub fn active_history_index(&self) -> &VariableHeightIndex {
        if self.is_history_filtered() {
            &self.filtered_index
        } else {
            &self.history_index
        }
    }

    pub fn active_history_raw_index(&self, pos: usize) -> Option<usize> {
        if self.is_history_filtered() {
            self.filtered_indices.get(pos).copied()
        } else if pos < self.history_total_count {
            Some(pos)
        } else {
            None
        }
    }

    pub fn history_item(&self, raw_index: usize) -> HistoryRowItem {
        resolve_history_item(&self.sessions, raw_index)
    }

    pub fn total_week_minutes(&self) -> u32 {
        self.sessions.iter().map(|s| s.duration_min).sum()
    }

    pub fn weekly_goal_percent(&self) -> u32 {
        if self.weekly_goal_min == 0 {
            return 100;
        }
        ((u64::from(self.total_week_minutes()) * 100) / u64::from(self.weekly_goal_min)) as u32
    }

    pub fn awards_unlocked(&self) -> u32 {
        let mut awards = 0;
        if self.total_week_minutes() >= 180 {
            awards += 1;
        }
        if self.total_week_minutes() >= self.weekly_goal_min {
            awards += 1;
        }
        let distinct_days = (0..7)
            .filter(|&d| self.sessions.iter().any(|s| s.day_index == d))
            .count();
        if distinct_days >= 3 {
            awards += 1;
        }
        let distinct_cats = HobbyCategory::ALL
            .iter()
            .filter(|&&c| self.sessions.iter().any(|s| s.category == c))
            .count();
        if distinct_cats >= 4 {
            awards += 1;
        }
        awards
    }

    pub fn day_minutes(&self, day_index: usize) -> u32 {
        self.sessions
            .iter()
            .filter(|s| s.day_index == day_index)
            .map(|s| s.duration_min)
            .sum()
    }

    pub fn category_totals_ranked(&self) -> Vec<(HobbyCategory, u32, usize)> {
        let mut totals: Vec<(HobbyCategory, u32, usize)> = HobbyCategory::ALL
            .iter()
            .map(|&cat| {
                let mins: u32 = self
                    .sessions
                    .iter()
                    .filter(|s| s.category == cat)
                    .map(|s| s.duration_min)
                    .sum();
                let count = self.sessions.iter().filter(|s| s.category == cat).count();
                (cat, mins, count)
            })
            .collect();
        totals.sort_by_key(|a| std::cmp::Reverse(a.1));
        totals
    }

    pub fn sync_recap_reorder(&mut self, now_ms: u64) {
        let ranked = self.category_totals_ranked();
        let targets: Vec<(&str, f32)> = ranked
            .iter()
            .enumerate()
            .map(|(idx, (cat, _, _))| (cat.slug(), idx as f32 * RECAP_ROW_STRIDE_PX))
            .collect();
        self.recap_reorder.reconcile(&targets, now_ms);
    }

    /// Returns the live FLIP vertical translation offset (`current_y - target_y`) for a recap row.
    pub fn recap_row_offset_y(&self, category: HobbyCategory, rank_index: usize) -> f32 {
        let target_y = rank_index as f32 * RECAP_ROW_STRIDE_PX;
        self.recap_reorder
            .visual_y(category.slug())
            .map_or(0.0, |visual_y| visual_y - target_y)
    }

    /// Logs a new session, prepends to the virtualized archive with scroll anchoring, and triggers
    /// FLIP spring reordering in Weekly Recap.
    pub fn log_session(
        &mut self,
        category: HobbyCategory,
        title: String,
        notes: String,
        duration_min: u32,
        now_ms: u64,
    ) -> u64 {
        let id = self.next_session_id;
        self.next_session_id += 1;
        let clean_title = if title.trim().is_empty() {
            format!("{} Session", category.label())
        } else {
            title.trim().to_string()
        };
        let dur = duration_min.clamp(5, 480);

        let first_idx = self.history_index.index_at_offset(self.history_scroll_y);
        let anchor_key = format!("hist-{first_idx}");
        let anchor = ScrollAnchor::capture(
            anchor_key,
            self.history_index.offset_of(first_idx),
            self.history_scroll_y,
        );

        self.sessions.insert(
            0,
            SessionEntry {
                id,
                category,
                title: clean_title,
                notes,
                duration_min: dur,
                day_index: self.selected_day,
            },
        );
        self.history_total_count += 1;
        self.history_index = build_variable_history_index(self.history_total_count);
        if self.is_history_filtered() {
            let (matched, index) = build_filtered_history(
                &self.sessions,
                self.history_total_count,
                &self.search_query,
            );
            self.filtered_indices = matched;
            self.filtered_index = index;
            let max_y = self
                .filtered_index
                .max_scroll_offset(HISTORY_VIEWPORT_HEIGHT);
            self.history_scroll_y = self.history_scroll_y.clamp(0.0, max_y);
        } else {
            self.history_scroll_y = anchor.reconcile_scroll_y(
                |_| Some(first_idx + 1),
                &self.history_index,
                HISTORY_VIEWPORT_HEIGHT,
                self.history_scroll_y,
            );
        }

        let now = now_ms.max(self.anim_clock_ms);
        self.anim_clock_ms = now;
        self.draft_title.clear();
        self.draft_notes = TextEditorModel::new();
        self.log_sheet.dismiss(now);
        self.sync_recap_reorder(now);
        let pct = self.weekly_goal_percent().min(100) as f32;
        self.goal_progress.set_target(pct, now);
        id
    }

    /// Returns windowed semantic metadata for the 10,000+ virtualized history list.
    pub fn history_window_semantics(&self, viewport_height: f32) -> WindowedSemanticsSnapshot {
        let index = self.active_history_index();
        let range = index.visible_range(
            self.history_scroll_y,
            viewport_height,
            HISTORY_OVERSCAN_ROWS,
        );
        WindowedSemanticsSnapshot::from_range(index.len(), range)
    }

    /// Formats a session count label using Unicode CLDR plural rules for the active locale.
    pub fn format_session_count(&self, count: usize) -> String {
        if self.locale.starts_with("zh") {
            return format!("{count} 条记录");
        }
        match PluralCategory::for_locale(&LocaleId::new(&self.locale), count as i64) {
            PluralCategory::One => format!("{count} session"),
            _ => format!("{count} sessions"),
        }
    }

    pub fn format_duration(minutes: u32) -> String {
        let h = minutes / 60;
        let m = minutes % 60;
        match (h, m) {
            (0, m) => format!("{m}m"),
            (h, 0) => format!("{h}h"),
            (h, m) => format!("{h}h {m}m"),
        }
    }
}
