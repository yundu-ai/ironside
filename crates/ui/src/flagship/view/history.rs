//! Real 10,000+ variable-height virtualized `History` archive view for Daypulse with controlled
//! search filtering, `Event::Wheel` scrolling, and exact `top_spacer + visible_rows + bottom_spacer`
//! viewport virtualization.

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, ScrollDelta, WidgetNode,
};
use ironside_core::geometry::Transform;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::Color;
use ironside_core::text::TextEditor;
use ironside_reactivity::Signal;
use ironside_widget::ergonomics::{block, comp, container};
use ironside_widget::{StyledNode, TextInput, col, row, text};
use serde_json::json;

use super::super::archive::{
    HISTORY_OVERSCAN_ROWS, HISTORY_SHORT_ROW_HEIGHT, HISTORY_VIEWPORT_HEIGHT,
};
use super::super::bridge::DaypulseContext;
use super::super::chrome::tap_pill_keyed;
use super::super::model::{DaypulseState, HobbyCategory};

struct HistorySearchBar {
    ctx: DaypulseContext,
    active_query: String,
    ink: Color,
    card_muted: Color,
    pill_bg: Color,
    pill_fg: Color,
}

impl Component for HistorySearchBar {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let search_editor = ctx.use_state("daypulse_history_search_ed", || {
            let mut ed = TextEditor::new();
            ed.text = self.active_query.clone();
            ed.cursor_position = ed.text.len();
            Signal::new(ed)
        });

        // Keep editor text synchronized when search_query changes via filter chips or AI Agent.
        let needs_sync = search_editor.with_untracked(|ed| ed.text != self.active_query);
        if needs_sync {
            let target = self.active_query.clone();
            search_editor.update(|ed| {
                ed.text = target;
                ed.cursor_position = ed.text.len();
                ed.selection_start = ed.cursor_position;
                ed.selection_end = ed.cursor_position;
            });
        }

        let bridge = self.ctx.clone();
        let search_input = TextInput::new(search_editor)
            .placeholder("Search 10,000+ sessions...")
            .width(340.0)
            .semantic_key(SemanticKey::new("daypulse/history/search").expect("valid key"))
            .label("Search archive")
            .on_change(move |val| {
                bridge.dispatch_human("daypulse.search_history", json!({ "query": val }));
            });

        let active_lower = self.active_query.trim().to_ascii_lowercase();
        let mut chips = Vec::with_capacity(HobbyCategory::ALL.len() + 1);
        let all_ctx = self.ctx.clone();
        let all_active = active_lower.is_empty();
        chips.push(tap_pill_keyed(
            "All",
            "daypulse/history/filter/all",
            if all_active {
                self.pill_bg
            } else {
                self.card_muted
            },
            if all_active { self.pill_fg } else { self.ink },
            move || {
                all_ctx.dispatch_human("daypulse.search_history", json!({ "query": "" }));
            },
        ));

        for cat in HobbyCategory::ALL {
            let chip_ctx = self.ctx.clone();
            let active = active_lower == cat.slug();
            chips.push(tap_pill_keyed(
                cat.label(),
                &format!("daypulse/history/filter/{}", cat.slug()),
                if active {
                    self.pill_bg
                } else {
                    self.card_muted
                },
                if active { self.pill_fg } else { self.ink },
                move || {
                    chip_ctx
                        .dispatch_human("daypulse.search_history", json!({ "query": cat.label() }));
                },
            ));
        }

        col([comp(search_input), row(chips).gap(6.0).flex_wrap()])
            .gap(8.0)
            .w_full()
            .shrink(0.0)
    }
}

struct VirtualizedHistoryList {
    ctx: DaypulseContext,
    ink: Color,
    sub_ink: Color,
    card_muted: Color,
}

impl Component for VirtualizedHistoryList {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let wheel_ctx = self.ctx.clone();
        ctx.on_event(move |ev: &Event| {
            let Event::Wheel(wheel) = ev else {
                return EventPropagation::Continue;
            };
            let dy = match wheel.delta {
                ScrollDelta::Lines(_, y) => y * HISTORY_SHORT_ROW_HEIGHT,
                ScrollDelta::Pixels(_, y) => y,
            };
            if !dy.is_finite() || dy.abs() <= f32::EPSILON {
                return EventPropagation::Continue;
            }
            let state = wheel_ctx.snapshot();
            let index = state.active_history_index();
            let max_scroll = index.max_scroll_offset(HISTORY_VIEWPORT_HEIGHT);
            let prev = state.history_scroll_y.clamp(0.0, max_scroll);
            let next = (prev + dy).clamp(0.0, max_scroll);
            if (next - prev).abs() <= 1e-4 {
                return EventPropagation::Continue;
            }
            wheel_ctx.dispatch_human("daypulse.scroll_history", json!({ "delta_y": dy }));
            EventPropagation::Stop
        });

        let state = self.ctx.snapshot();
        let index = state.active_history_index();
        let total = index.len();
        let max_scroll = index.max_scroll_offset(HISTORY_VIEWPORT_HEIGHT);
        let scroll_y = state.history_scroll_y.clamp(0.0, max_scroll);
        let range = index.visible_range(scroll_y, HISTORY_VIEWPORT_HEIGHT, HISTORY_OVERSCAN_ROWS);

        let viewport_key = SemanticKey::new("daypulse/history/viewport").expect("valid key");
        if total == 0 {
            return container([
                text(format!("No archive matches for \"{}\"", state.search_query))
                    .color(self.sub_ink)
                    .text_size(14.0),
            ])
            .bg(self.card_muted)
            .rounded(14.0)
            .p(16.0)
            .w_full()
            .h(HISTORY_VIEWPORT_HEIGHT)
            .overflow_hidden()
            .shrink(0.0)
            .semantic(viewport_key, SemanticRole::List, "Empty archive results");
        }

        let top_spacer_h = index.offset_of(range.start);
        let bottom_spacer_h = (index.total_height() - index.offset_of(range.end)).max(0.0);

        let mut track_children = Vec::with_capacity(range.len() + 2);
        track_children.push(block().w_full().h(top_spacer_h).shrink(0.0).semantic(
            SemanticKey::new("daypulse/history/top_spacer").expect("valid key"),
            SemanticRole::Region,
            format!("Top spacer {:.0}px", top_spacer_h),
        ));

        for pos in range.clone() {
            let Some(raw_idx) = state.active_history_raw_index(pos) else {
                continue;
            };
            let item = state.history_item(raw_idx);
            let row_h = index.height_of(pos);
            let inner_h = (row_h - 6.0).max(24.0);

            let swatch = block()
                .bg(item.category.accent_color())
                .rounded(6.0)
                .size(6.0, if item.is_tall { 48.0 } else { 28.0 })
                .shrink(0.0);

            let mut text_lines = vec![
                text(item.title.clone())
                    .color(self.ink)
                    .text_size(13.0)
                    .bold(),
                text(item.subtitle.clone())
                    .color(self.sub_ink)
                    .text_size(11.0),
            ];
            if item.is_tall {
                text_lines.push(
                    text(if item.is_live_session {
                        "★ Live journal highlight"
                    } else {
                        "Detailed journal entry · 84px"
                    })
                    .color(self.sub_ink)
                    .text_size(10.0),
                );
            }

            let dur = text(DaypulseState::format_duration(item.duration_min))
                .color(self.ink)
                .text_size(13.0)
                .bold()
                .shrink(0.0);

            let card = row([swatch, col(text_lines).gap(2.0).grow(1.0), dur])
                .gap(10.0)
                .justify_between()
                .items_center()
                .bg(self.card_muted)
                .rounded(12.0)
                .px(12.0)
                .py(6.0)
                .w_full()
                .h(inner_h)
                .overflow_hidden();

            let row_key = SemanticKey::new(format!("daypulse/history/row/{raw_idx}"))
                .expect("valid history row key");
            track_children.push(
                container([card])
                    .w_full()
                    .h(row_h)
                    .pb(6.0)
                    .shrink(0.0)
                    .semantic(row_key, SemanticRole::ListItem, item.title),
            );
        }

        track_children.push(block().w_full().h(bottom_spacer_h).shrink(0.0).semantic(
            SemanticKey::new("daypulse/history/bottom_spacer").expect("valid key"),
            SemanticRole::Region,
            format!("Bottom spacer {:.0}px", bottom_spacer_h),
        ));

        let track = col(track_children)
            .w_full()
            .gap(0.0)
            .transform(Transform::translate(0.0, -scroll_y));

        container([track])
            .w_full()
            .h(HISTORY_VIEWPORT_HEIGHT)
            .overflow_hidden()
            .shrink(0.0)
            .semantic(
                viewport_key,
                SemanticRole::List,
                format!(
                    "Virtualized archive ({total} items, window {}..{})",
                    range.start, range.end
                ),
            )
    }
}

pub(super) fn build_history_archive(
    state: &DaypulseState,
    ink: Color,
    sub_ink: Color,
    card_muted: Color,
    pill_bg: Color,
    pill_fg: Color,
    ctx: DaypulseContext,
) -> WidgetNode {
    let win = state.history_window_semantics(HISTORY_VIEWPORT_HEIGHT);
    let title = if state.is_history_filtered() {
        format!(
            "Archive · {} matched (window {}..{})",
            win.total_count, win.visible_start, win.visible_end
        )
    } else {
        format!(
            "Activity log · {} items (window {}..{})",
            win.total_count, win.visible_start, win.visible_end
        )
    };

    let export_ctx = ctx.clone();
    let export_btn = tap_pill_keyed(
        "Export",
        "daypulse/history/export",
        card_muted,
        ink,
        move || {
            export_ctx.dispatch_human("daypulse.export_archive", json!({}));
        },
    );

    let header = row([text(title).color(ink).text_size(16.0).bold(), export_btn])
        .justify_between()
        .items_center()
        .gap(8.0)
        .w_full();

    let search = comp(HistorySearchBar {
        ctx: ctx.clone(),
        active_query: state.search_query.clone(),
        ink,
        card_muted,
        pill_bg,
        pill_fg,
    });

    let list = comp(VirtualizedHistoryList {
        ctx,
        ink,
        sub_ink,
        card_muted,
    });

    col([header, search, list]).gap(10.0).w_full().shrink(0.0)
}
