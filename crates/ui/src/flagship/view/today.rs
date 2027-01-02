//! Today tab sections for [`super::DaypulseApp`]: hero summary card, daily ring strip, and
//! session rows built with fluent [`StyledNode`] modifiers.

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, PointerButton, PointerEventKind, WidgetNode,
};
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::Color;
use ironside_widget::ergonomics::{block, comp};
use ironside_widget::{StyledNode, col, row, text};
use serde_json::json;

use super::super::bridge::DaypulseContext;
use super::super::chrome::tap_pill_keyed;
use super::super::model::DaypulseState;

const DAYS: [(&str, &str); 7] = [
    ("Mon", "14"),
    ("Tue", "15"),
    ("Wed", "16"),
    ("Thu", "17"),
    ("Fri", "18"),
    ("Sat", "19"),
    ("Sun", "20"),
];

pub(super) fn build_hero_summary_card(state: &DaypulseState, ctx: DaypulseContext) -> WidgetNode {
    let total = DaypulseState::format_duration(state.total_week_minutes());
    let pct = state.weekly_goal_percent();
    let awards = state.awards_unlocked();
    let fill_w = (state.goal_progress.value.clamp(0.0, 100.0) * 2.8).max(24.0);
    let dark_ink = Color::rgb(17, 17, 17);

    let recap_btn = tap_pill_keyed(
        "Recap ↗",
        "daypulse/today/recap",
        Color::rgb(255, 255, 255),
        dark_ink,
        move || {
            ctx.dispatch_human("daypulse.switch_tab", json!({ "tab": "weekly_recap" }));
            ctx.pump_animations();
        },
    );

    let top_row = row([
        text("● daypulse").color(dark_ink).text_size(20.0).bold(),
        recap_btn,
    ])
    .justify_between()
    .items_center()
    .w_full();

    let goal_track = row([block().bg(dark_ink).rounded(6.0).size(fill_w, 10.0)])
        .bg(Color::rgba(17, 17, 17, 45))
        .rounded(6.0)
        .h(10.0)
        .w_full()
        .overflow_hidden()
        .shrink(0.0);

    let stats_row = row([
        text(format!("✓ {awards}/4 awards"))
            .color(dark_ink)
            .text_size(13.0)
            .medium()
            .min_w(140.0)
            .shrink(0.0),
        text(format!("{pct}% of 8h"))
            .color(Color::rgba(17, 17, 17, 185))
            .text_size(13.0)
            .bold()
            .shrink(0.0),
    ])
    .justify_between()
    .items_center()
    .w_full()
    .min_h(20.0)
    .shrink(0.0);

    col([
        top_row,
        text("THIS WEEK")
            .color(Color::rgba(17, 17, 17, 160))
            .text_size(11.0)
            .bold(),
        text(total).color(dark_ink).text_size(36.0).bold(),
        stats_row,
        goal_track,
    ])
    .gap(10.0)
    .bg(Color::rgb(248, 214, 99))
    .rounded(24.0)
    .p(18.0)
    .shrink(0.0)
}

struct DayRingCell {
    idx: usize,
    weekday: &'static str,
    date_num: &'static str,
    selected: bool,
    has_logs: bool,
    ink: Color,
    sub_ink: Color,
    card_muted: Color,
    ctx: DaypulseContext,
}

impl Component for DayRingCell {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let bridge = self.ctx.clone();
        let idx = self.idx;
        ctx.on_event(move |ev: &Event| {
            if matches!(
                ev,
                Event::Pointer(p)
                    if p.kind == PointerEventKind::Down && p.button == PointerButton::Left
            ) {
                bridge.dispatch_human("daypulse.select_day", json!({ "day": idx }));
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });

        let ring_color = if self.selected {
            Color::rgb(17, 17, 17)
        } else if self.has_logs {
            Color::rgb(235, 118, 62)
        } else {
            Color::rgba(150, 150, 155, 90)
        };
        let circle_bg = if self.selected {
            Color::rgb(17, 17, 17)
        } else {
            self.card_muted
        };
        let circle_fg = if self.selected {
            Color::rgb(255, 255, 255)
        } else {
            self.ink
        };

        let circle = row([text(self.date_num).color(circle_fg).text_size(12.0).bold()])
            .justify_center()
            .items_center()
            .bg(circle_bg)
            .border(2.0, ring_color)
            .rounded(16.0)
            .size(32.0, 32.0);

        let key = SemanticKey::new(format!("daypulse/day/{}", self.idx)).expect("valid key");
        col([
            text(self.weekday).color(self.sub_ink).text_size(11.0),
            circle,
        ])
        .gap(4.0)
        .items_center()
        .grow(1.0)
        .cursor_pointer()
        .semantic(
            key,
            SemanticRole::Button,
            format!("{} {}", self.weekday, self.date_num),
        )
    }
}

pub(super) fn build_daily_log_strip(
    state: &DaypulseState,
    ink: Color,
    sub_ink: Color,
    card_muted: Color,
    ctx: DaypulseContext,
) -> WidgetNode {
    let day_nodes: Vec<WidgetNode> = DAYS
        .iter()
        .enumerate()
        .map(|(idx, (weekday, date_num))| {
            comp(DayRingCell {
                idx,
                weekday,
                date_num,
                selected: state.selected_day == idx,
                has_logs: state.day_minutes(idx) > 0,
                ink,
                sub_ink,
                card_muted,
                ctx: ctx.clone(),
            })
        })
        .collect();

    col([
        text("Daily log").color(ink).text_size(18.0).bold(),
        row(day_nodes).gap(4.0),
    ])
    .gap(8.0)
    .shrink(0.0)
}

pub(super) fn build_today_sessions(
    state: &DaypulseState,
    ink: Color,
    sub_ink: Color,
    card_muted: Color,
) -> WidgetNode {
    let day_mins = state.day_minutes(state.selected_day);
    let mut rows = vec![
        text(format!(
            "Today · {} logged",
            DaypulseState::format_duration(day_mins)
        ))
        .color(ink)
        .text_size(16.0)
        .bold(),
    ];

    for entry in state
        .sessions
        .iter()
        .filter(|s| s.day_index == state.selected_day)
        .take(8)
    {
        let swatch = block()
            .bg(entry.category.accent_color())
            .rounded(12.0)
            .size(36.0, 36.0)
            .shrink(0.0);

        let body = col([
            text(entry.title.clone()).color(ink).text_size(15.0).bold(),
            text(format!("{} · {}", entry.category.label(), entry.notes))
                .color(sub_ink)
                .text_size(12.0),
        ])
        .gap(2.0)
        .grow(1.0);

        let dur = text(DaypulseState::format_duration(entry.duration_min))
            .color(ink)
            .text_size(14.0)
            .bold()
            .shrink(0.0);

        rows.push(
            row([swatch, body, dur])
                .gap(12.0)
                .justify_between()
                .items_center()
                .bg(card_muted)
                .rounded(16.0)
                .px(14.0)
                .py(12.0)
                .w_full()
                .shrink(0.0),
        );
    }

    col(rows).gap(10.0).shrink(0.0).w_full()
}
