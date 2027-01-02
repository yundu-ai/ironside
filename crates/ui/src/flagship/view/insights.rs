//! Native `RichText` AI Agent insight summary cards and live Human + Agent `Action Log` audit
//! activity stream for **Daypulse** (`Today` and `WeeklyRecap` views).

use ironside_core::agent::ApprovalRecord;
use ironside_core::component::WidgetNode;
use ironside_core::rich_text::TextSpan;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::Color;
use ironside_widget::{StyledNode, col, row, text};

use super::super::audit::{ActionAuditItem, ActionLogSummary};
use super::super::bridge::DaypulseContext;
use super::super::chrome::tap_pill_keyed;
use super::super::model::DaypulseState;

struct InsightPalette {
    badge_bg: Color,
    badge_fg: Color,
    rev_bg: Color,
    rev_fg: Color,
    human_fg: Color,
    agent_fg: Color,
    ok_fg: Color,
    warn_fg: Color,
    danger_fg: Color,
    border: Color,
}

impl InsightPalette {
    const fn for_theme(is_dark: bool) -> Self {
        if is_dark {
            Self {
                badge_bg: Color::rgb(91, 75, 231),
                badge_fg: Color::rgb(255, 255, 255),
                rev_bg: Color::rgb(41, 52, 72),
                rev_fg: Color::rgb(248, 214, 99),
                human_fg: Color::rgb(52, 211, 153),
                agent_fg: Color::rgb(147, 197, 253),
                ok_fg: Color::rgb(52, 211, 153),
                warn_fg: Color::rgb(251, 191, 36),
                danger_fg: Color::rgb(248, 113, 113),
                border: Color::rgba(255, 255, 255, 28),
            }
        } else {
            Self {
                badge_bg: Color::rgb(59, 91, 219),
                badge_fg: Color::rgb(255, 255, 255),
                rev_bg: Color::rgb(232, 236, 244),
                rev_fg: Color::rgb(37, 64, 168),
                human_fg: Color::rgb(15, 118, 110),
                agent_fg: Color::rgb(79, 70, 229),
                ok_fg: Color::rgb(22, 163, 74),
                warn_fg: Color::rgb(180, 83, 9),
                danger_fg: Color::rgb(220, 38, 38),
                border: Color::rgba(17, 17, 17, 22),
            }
        }
    }
}

/// Native `RichText` AI Agent collaboration & weekly goal insight card rendered in `Today`.
pub(super) fn build_agent_insight_card(
    state: &DaypulseState,
    summary: &ActionLogSummary,
    is_dark: bool,
    card_muted: Color,
    ink: Color,
    sub_ink: Color,
) -> WidgetNode {
    let p = InsightPalette::for_theme(is_dark);
    let total = DaypulseState::format_duration(state.total_week_minutes());
    let pct = state.weekly_goal_percent();
    let old_goal = DaypulseState::format_duration(state.previous_weekly_goal_min);
    let new_goal = DaypulseState::format_duration(state.weekly_goal_min);
    let ranked = state.category_totals_ranked();
    let (lead_label, lead_dur) = ranked.first().map_or(("Reading", String::from("0m")), |r| {
        (r.0.label(), DaypulseState::format_duration(r.1))
    });

    let mut header_spans = vec![
        TextSpan::plain(" ◆ AI CO-PILOT ")
            .bold()
            .color(p.badge_fg)
            .background(p.badge_bg),
        TextSpan::plain(" Human ").color(sub_ink),
        TextSpan::plain(summary.human_actions.to_string())
            .bold()
            .color(p.human_fg),
        TextSpan::plain(" · Agent ").color(sub_ink),
        TextSpan::plain(summary.agent_actions.to_string())
            .bold()
            .color(p.agent_fg),
        TextSpan::plain(" ").color(sub_ink),
        TextSpan::plain(format!(" rev#{} ", summary.current_revision))
            .monospace()
            .bold()
            .color(p.rev_fg)
            .background(p.rev_bg),
    ];
    if summary.pending_approvals > 0 {
        header_spans.push(
            TextSpan::plain(format!("  ! {} pending", summary.pending_approvals))
                .bold()
                .color(p.warn_fg),
        );
    }

    let detail_spans = vec![
        TextSpan::plain(format!("{total} ({pct}%)"))
            .bold()
            .color(ink),
        TextSpan::plain(" · target ").color(sub_ink),
        TextSpan::plain(old_goal)
            .strikethrough()
            .dim()
            .color(sub_ink),
        TextSpan::plain(" → ").color(sub_ink),
        TextSpan::plain(new_goal).bold().color(p.ok_fg),
        TextSpan::plain(format!(" · {lead_label} leads ({lead_dur})"))
            .italic()
            .color(sub_ink),
    ];

    let key = SemanticKey::new("daypulse/today/insight").expect("valid key");
    col([
        WidgetNode::rich_text(header_spans)
            .text_size(12.0)
            .color(ink),
        WidgetNode::rich_text(detail_spans)
            .text_size(12.5)
            .color(ink),
    ])
    .gap(6.0)
    .bg(card_muted)
    .border(1.0, p.border)
    .rounded(18.0)
    .px(14.0)
    .py(12.0)
    .w_full()
    .shrink(0.0)
    .semantic(
        key,
        SemanticRole::Status,
        format!("AI Co-Pilot Insight rev #{}", summary.current_revision),
    )
}

/// Native `RichText` weekly pace & goal comparison card rendered at the top of `WeeklyRecap`.
pub(super) fn build_weekly_recap_insight_card(
    state: &DaypulseState,
    summary: &ActionLogSummary,
    is_dark: bool,
    card_muted: Color,
    ink: Color,
    sub_ink: Color,
) -> WidgetNode {
    let p = InsightPalette::for_theme(is_dark);
    let old_goal = DaypulseState::format_duration(state.previous_weekly_goal_min);
    let new_goal = DaypulseState::format_duration(state.weekly_goal_min);
    let pct = state.weekly_goal_percent();
    let ranked = state.category_totals_ranked();
    let (lead_label, lead_dur) = ranked.first().map_or(("Reading", String::from("0m")), |r| {
        (r.0.label(), DaypulseState::format_duration(r.1))
    });

    let top_spans = vec![
        TextSpan::plain(" ★ WEEKLY INSIGHT ")
            .bold()
            .color(p.badge_fg)
            .background(p.badge_bg),
        TextSpan::plain(format!("  {lead_label} {lead_dur}  "))
            .bold()
            .color(ink),
        TextSpan::plain(format!(" rev #{} ", summary.current_revision))
            .monospace()
            .bold()
            .color(p.rev_fg)
            .background(p.rev_bg),
    ];

    let pace_spans = vec![
        TextSpan::plain("Goal raised ").color(sub_ink),
        TextSpan::plain(old_goal)
            .strikethrough()
            .dim()
            .color(sub_ink),
        TextSpan::plain(" → ").color(sub_ink),
        TextSpan::plain(new_goal).bold().color(p.ok_fg),
        TextSpan::plain(format!(" ({pct}% achieved) "))
            .bold()
            .color(ink),
        TextSpan::plain(format!(
            "· {} Human / {} Agent ops",
            summary.human_actions, summary.agent_actions
        ))
        .italic()
        .color(sub_ink),
    ];

    let key = SemanticKey::new("daypulse/recap/insight").expect("valid key");
    col([
        WidgetNode::rich_text(top_spans).text_size(12.0).color(ink),
        WidgetNode::rich_text(pace_spans).text_size(12.5).color(ink),
    ])
    .gap(6.0)
    .bg(card_muted)
    .border(1.0, p.border)
    .rounded(16.0)
    .px(14.0)
    .py(12.0)
    .w_full()
    .shrink(0.0)
    .semantic(
        key,
        SemanticRole::Status,
        format!("Weekly Insight rev #{}", summary.current_revision),
    )
}

/// Renders the live Human + AI Agent `Action Log` activity stream plus inline approval controls
/// whenever an Agent action is gated behind human review.
#[allow(clippy::too_many_arguments)]
pub(super) fn build_action_log_feed(
    summary: &ActionLogSummary,
    pending_approvals: &[ApprovalRecord],
    is_dark: bool,
    card_muted: Color,
    ink: Color,
    sub_ink: Color,
    max_rows: usize,
    ctx: DaypulseContext,
) -> WidgetNode {
    let p = InsightPalette::for_theme(is_dark);

    let mut children = vec![
        row([
            text("Live Action Log").color(ink).text_size(14.0).bold(),
            WidgetNode::rich_text(vec![
                TextSpan::plain(format!("{} ops · ", summary.total_entries)).color(sub_ink),
                TextSpan::plain(format!("rev #{}", summary.current_revision))
                    .monospace()
                    .bold()
                    .color(p.rev_fg),
            ])
            .text_size(11.5)
            .color(sub_ink),
        ])
        .justify_between()
        .items_center()
        .w_full(),
    ];

    for rec in pending_approvals.iter().take(2) {
        let id = rec.id;
        let approve_ctx = ctx.clone();
        let reject_ctx = ctx.clone();
        let approve_btn = tap_pill_keyed(
            "✓ Approve",
            &format!("daypulse/approval/approve/{}", id.value()),
            p.ok_fg,
            Color::rgb(255, 255, 255),
            move || {
                approve_ctx.decide_approval(id, true);
            },
        );
        let reject_btn = tap_pill_keyed(
            "Reject",
            &format!("daypulse/approval/reject/{}", id.value()),
            p.danger_fg,
            Color::rgb(255, 255, 255),
            move || {
                reject_ctx.decide_approval(id, false);
            },
        );
        let banner = col([
            WidgetNode::rich_text(vec![
                TextSpan::plain(" APPROVAL REQUIRED ")
                    .bold()
                    .color(Color::rgb(17, 17, 17))
                    .background(p.warn_fg),
                TextSpan::plain(format!(" {} ", rec.request.action))
                    .monospace()
                    .bold()
                    .color(ink),
                TextSpan::plain(format!("by {}", rec.request.actor.id)).color(sub_ink),
            ])
            .text_size(11.5)
            .color(ink),
            row([approve_btn, reject_btn]).gap(8.0).items_center(),
        ])
        .gap(6.0)
        .border(1.0, p.warn_fg)
        .rounded(12.0)
        .p(10.0)
        .w_full();
        children.push(banner);
    }

    if summary.recent.is_empty() {
        children.push(
            WidgetNode::rich_text(vec![
                TextSpan::plain("Deterministic timeline ready — ").color(sub_ink),
                TextSpan::plain("Human UI").bold().color(p.human_fg),
                TextSpan::plain(" & ").color(sub_ink),
                TextSpan::plain("MCP 2026-07-28 Agents")
                    .bold()
                    .color(p.agent_fg),
                TextSpan::plain(" share every revision.").color(sub_ink),
            ])
            .text_size(11.5)
            .color(sub_ink),
        );
    } else {
        for item in summary.recent.iter().take(max_rows) {
            children.push(build_audit_row(item, &p, ink, sub_ink));
        }
    }

    let key = SemanticKey::new("daypulse/audit/feed").expect("valid key");
    col(children)
        .gap(6.0)
        .bg(card_muted)
        .border(1.0, p.border)
        .rounded(16.0)
        .px(14.0)
        .py(12.0)
        .w_full()
        .shrink(0.0)
        .semantic(
            key,
            SemanticRole::Region,
            format!("Action Log ({} entries)", summary.total_entries),
        )
}

fn build_audit_row(
    item: &ActionAuditItem,
    p: &InsightPalette,
    ink: Color,
    sub_ink: Color,
) -> WidgetNode {
    let (actor_tag, actor_color) = if item.is_agent() {
        ("AGENT", p.agent_fg)
    } else {
        ("HUMAN", p.human_fg)
    };
    let status_color = match item.status.as_str() {
        "applied" | "approved" => p.ok_fg,
        "pending_approval" => p.warn_fg,
        _ => p.danger_fg,
    };

    let mut spans = vec![
        TextSpan::plain(format!("[{actor_tag}] "))
            .bold()
            .color(actor_color),
        TextSpan::plain(item.short_action_name().to_string())
            .bold()
            .color(ink),
        TextSpan::plain(format!(
            " r{}→r{} ",
            item.revision_before, item.revision_after
        ))
        .monospace()
        .color(p.rev_fg),
        TextSpan::plain(item.status.clone())
            .bold()
            .color(status_color),
    ];
    if let Some(decider) = &item.decided_by {
        spans.push(
            TextSpan::plain(format!(" ({decider})"))
                .italic()
                .color(sub_ink),
        );
    }

    WidgetNode::rich_text(spans).text_size(11.5).color(ink)
}
