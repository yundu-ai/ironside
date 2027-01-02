//! Docked AI Copilot panel combining [`StreamingMarkdownView`] (inline bold/italic/code/
//! strikethrough native `RichText` + syntax-highlighted code fence + embedded inline `Approval`
//! card) with a live Human vs Agent `Action Log` audit feed.

use std::rc::Rc;

use ironside_core::agent::{ActionLogOutcome, ActorKind, ApprovalStatus};
use ironside_core::component::WidgetNode;
use ironside_core::rich_text::TextSpan;
use ironside_core::style::{Color, Overflow};
use ironside_widget::{StreamingMarkdownView, StyledNode, current_theme_tokens, rsx};

use crate::state::PilotState;
use crate::theme::{badge, card, danger_button, divider, key, muted, subtle_button, title};

pub fn build_agent_plan_panel(st: &Rc<PilotState>) -> WidgetNode {
    let t = current_theme_tokens();
    let s_copy = Rc::clone(st);
    let s_slot = Rc::clone(st);
    let s_replay = Rc::clone(st);

    let md_view = StreamingMarkdownView::new(st.agent_plan_md)
        .on_copy_code(move |code| {
            s_copy.clipboard.write_text(code);
            s_copy
                .status
                .set("已复制 Agent 计划书中的代码块到剪贴板".to_string());
        })
        .slot_renderer(move |slot_id, _| {
            if slot_id == "inline_approval" {
                build_inline_approval_slot(&s_slot)
            } else {
                muted(format!("[slot:{slot_id}]"))
            }
        });

    let audit_rows = build_compact_audit_rows(st);

    rsx! {
        <Col items-stretch gap={10} grow={1} overflow={Overflow::Auto}>
            <Row justify-between items-center gap={8}>
                <Row items-center gap={6}>
                    {title("AI 协同与审批流", 14.0)}
                    {badge(format!("rev #{}", st.revision.get()), t.accent_primary)}
                </Row>
                {subtle_button("校验 NDJSON 回放", "pilot/copilot/replay", move || {
                    s_replay.verify_time_travel_replay();
                })}
            </Row>
            <Container
                p={10}
                bg={t.surface_canvas}
                rounded={8}
                border={(1, t.border_normal)}
            >
                <Component value={md_view} />
            </Container>
            {divider()}
            {title("实时人机 Action Log", 13.0)}
            <Col items-stretch gap={4}>{audit_rows}</Col>
        </Col>
    }
}

fn build_inline_approval_slot(st: &Rc<PilotState>) -> WidgetNode {
    let t = current_theme_tokens();
    let approvals = st.approvals.get();

    if let Some(pending) = approvals
        .iter()
        .rev()
        .find(|a| a.status == ApprovalStatus::Pending)
    {
        let id = pending.id;
        let s_ok = Rc::clone(st);
        let s_no = Rc::clone(st);

        let header = WidgetNode::rich_text(vec![
            TextSpan::plain(" 内联审批拦截 ")
                .bold()
                .color(Color::rgb(17, 17, 17))
                .background(t.status_warning),
            TextSpan::plain(format!(" #{} ", id.value()))
                .monospace()
                .bold()
                .color(t.status_warning),
            TextSpan::plain(pending.request.action.clone())
                .bold()
                .color(t.text_title),
            TextSpan::plain(format!(" · 发起者 {}", pending.request.actor.id))
                .italic()
                .color(t.text_muted),
        ])
        .text_size(12.0)
        .color(t.text_primary);

        return rsx! {
            <Col
                items-stretch
                gap={8}
                p={10}
                bg={t.surface_panel}
                rounded={8}
                border={(1.5, t.status_warning)}
            >
                {header}
                {muted(pending.impact_summary.clone())}
                <Row items-center gap={8}>
                    <Button
                        semantic_key={key(&format!("pilot/inline-approval/approve-{}", id.value()))}
                        on_click={move || s_ok.decide_approval(id, true)}
                    >
                        "批准执行"
                    </Button>
                    {danger_button(
                        "拒绝",
                        &format!("pilot/inline-approval/reject-{}", id.value()),
                        move || s_no.decide_approval(id, false),
                    )}
                </Row>
            </Col>
        };
    }

    if let Some(latest) = approvals
        .iter()
        .rev()
        .find(|a| a.status == ApprovalStatus::Approved)
    {
        let s_replay = Rc::clone(st);
        let line = WidgetNode::rich_text(vec![
            TextSpan::plain(" ✓ 已批准执行 ")
                .bold()
                .color(Color::rgb(17, 17, 17))
                .background(t.status_success),
            TextSpan::plain(format!(" {} ", latest.request.action))
                .monospace()
                .bold()
                .color(t.text_title),
            TextSpan::plain(format!("@ rev #{}", st.revision.get()))
                .monospace()
                .color(t.accent_primary),
        ])
        .text_size(12.0)
        .color(t.text_primary);
        return card(
            vec![
                line,
                rsx! {
                    <Row items-center gap={8}>
                        {muted(st.last_replay_status.get())}
                        {subtle_button("时间旅行验证", "pilot/inline-approval/verify", move || {
                            s_replay.verify_time_travel_replay();
                        })}
                    </Row>
                },
            ],
            6.0,
        );
    }

    let s_sim = Rc::clone(st);
    card(
        vec![
            WidgetNode::rich_text(vec![
                TextSpan::plain(" ◆ 治理就绪 ")
                    .bold()
                    .color(t.text_on_accent)
                    .background(t.accent_primary),
                TextSpan::plain(" 高危 ").color(t.text_muted),
                TextSpan::plain("pilot.execute_cleanup")
                    .monospace()
                    .bold()
                    .color(t.text_title),
                TextSpan::plain(" 默认进入人类审批门禁。").color(t.text_muted),
            ])
            .text_size(12.0)
            .color(t.text_primary),
            rsx! {
                <Row items-center gap={8}>
                    <Button
                        semantic_key={key("pilot/inline-approval/simulate")}
                        on_click={move || s_sim.request_agent_cleanup_approval()}
                    >
                        "模拟 Agent 高危提案"
                    </Button>
                </Row>
            },
        ],
        6.0,
    )
}

fn build_compact_audit_rows(st: &Rc<PilotState>) -> Vec<WidgetNode> {
    let t = current_theme_tokens();
    let log = st.action_log.get();
    if log.is_empty() {
        return vec![muted(
            "尚无 Action Log 记录；点击任意文件或接入 `--mcp-stdio` 开始协同。",
        )];
    }
    log.iter()
        .rev()
        .take(6)
        .map(|entry| {
            let (tag, tag_color) = match entry.actor.kind {
                ActorKind::Agent => ("AGENT", t.accent_primary),
                ActorKind::Human => ("HUMAN", t.status_success),
                _ => ("SYS", t.text_muted),
            };
            let (outcome_label, outcome_color) = match &entry.outcome {
                ActionLogOutcome::Applied { .. } => ("applied", t.status_success),
                ActionLogOutcome::PendingApproval { .. } => ("pending_approval", t.status_warning),
                ActionLogOutcome::ApprovalDecided {
                    status: ApprovalStatus::Approved,
                    ..
                } => ("approved", t.status_success),
                ActionLogOutcome::ApprovalDecided { .. } => ("rejected", t.status_danger),
                ActionLogOutcome::Rejected { .. } => ("error", t.status_danger),
            };
            WidgetNode::rich_text(vec![
                TextSpan::plain(format!("[{tag}] ")).bold().color(tag_color),
                TextSpan::plain(entry.action.clone())
                    .bold()
                    .color(t.text_primary),
                TextSpan::plain(format!(
                    " r{}→r{} ",
                    entry.revision_before.value(),
                    entry.revision_after.value()
                ))
                .monospace()
                .color(t.text_muted),
                TextSpan::plain(outcome_label).bold().color(outcome_color),
            ])
            .text_size(11.5)
            .color(t.text_primary)
        })
        .collect()
}
