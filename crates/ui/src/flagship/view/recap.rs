//! `Weekly recap` view for Daypulse consuming live [`AnimatedReorderState`] FLIP spring offsets
//! as `Transform::translate(0.0, dy)` on every ranked category card.

use ironside_core::agent::ApprovalRecord;
use ironside_core::component::WidgetNode;
use ironside_core::geometry::Transform;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::Color;
use ironside_widget::ergonomics::block;
use ironside_widget::{StyledNode, col, text};

use super::super::audit::ActionLogSummary;
use super::super::bridge::DaypulseContext;
use super::super::model::DaypulseState;
use super::insights::{build_action_log_feed, build_weekly_recap_insight_card};

#[allow(clippy::too_many_arguments)]
pub(super) fn build_weekly_recap(
    state: &DaypulseState,
    summary: &ActionLogSummary,
    pending_approvals: &[ApprovalRecord],
    is_dark: bool,
    ink: Color,
    sub_ink: Color,
    card_muted: Color,
    ctx: DaypulseContext,
) -> WidgetNode {
    let mut rows = vec![
        text("Time by hobby (FLIP Ranked)")
            .color(ink)
            .text_size(20.0)
            .bold(),
        build_weekly_recap_insight_card(state, summary, is_dark, card_muted, ink, sub_ink),
    ];
    let ranked = state.category_totals_ranked();
    let max_m = ranked.first().map_or(1, |r| r.1.max(1));

    for (rank_idx, (cat, mins, count)) in ranked.into_iter().enumerate() {
        let bar_w = ((f32::from(mins as u16) / f32::from(max_m as u16)) * 260.0).clamp(24.0, 260.0);
        let dy = state.recap_row_offset_y(cat, rank_idx);
        let key = SemanticKey::new(format!("daypulse/recap/{}", cat.slug())).expect("valid key");

        let card = col([
            text(format!(
                "{} · {} ({})",
                cat.label(),
                DaypulseState::format_duration(mins),
                state.format_session_count(count)
            ))
            .color(ink)
            .text_size(14.0)
            .bold(),
            block().bg(cat.accent_color()).rounded(4.0).size(bar_w, 8.0),
            text(format!("{} volume", cat.volume_label()))
                .color(sub_ink)
                .text_size(11.0),
        ])
        .gap(6.0)
        .bg(card_muted)
        .rounded(14.0)
        .p(12.0)
        .shrink(0.0)
        .transform(Transform::translate(0.0, dy))
        .semantic(
            key,
            SemanticRole::ListItem,
            format!("{} rank #{}", cat.label(), rank_idx + 1),
        );

        rows.push(card);
    }

    rows.push(build_action_log_feed(
        summary,
        pending_approvals,
        is_dark,
        card_muted,
        ink,
        sub_ink,
        3,
        ctx,
    ));

    col(rows).gap(10.0).shrink(0.0)
}
