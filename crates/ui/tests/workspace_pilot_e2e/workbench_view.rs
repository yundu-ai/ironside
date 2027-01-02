use ironside_core::agent::{
    ActionLogEntry, Actor, ApprovalDecision, ApprovalId, ApprovalRecord, ApprovalStatus, EditLease,
};
use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::rich_text::TextSpan;
use ironside_core::semantic::SemanticKey;
use ironside_core::style::Color;
use ironside_kernel::KernelHandle;
use ironside_reactivity::Signal;
use ironside_widget::{
    Button, DockLayoutState, DockNode, DockPanelSpec, DockSplitAxis, DockWorkspace,
    StreamingMarkdownState, StreamingMarkdownView, StyledNode, col, current_theme_tokens, row,
    text,
};

#[derive(Clone)]
pub(crate) struct WorkbenchUiSignals {
    handle: KernelHandle,
    revision: Signal<u64>,
    approvals: Signal<Vec<ApprovalRecord>>,
    leases: Signal<Vec<EditLease>>,
    action_log: Signal<Vec<ActionLogEntry>>,
    dock: Signal<DockLayoutState>,
    markdown: Signal<StreamingMarkdownState>,
}

impl WorkbenchUiSignals {
    pub(crate) fn new(handle: KernelHandle) -> Self {
        let dock = DockLayoutState::new(DockNode::split(
            "pilot_root_split",
            DockSplitAxis::Horizontal,
            0.55,
            DockNode::tabs(
                "workbench_group",
                vec![DockPanelSpec::new("workbench", "工程工作台").closable(false)],
            ),
            DockNode::tabs(
                "copilot_group",
                vec![
                    DockPanelSpec::new("agent_plan", "AI 协同计划书").closable(false),
                    DockPanelSpec::new("inspector", "源码检查器").closable(false),
                ],
            ),
        ));
        let ui = Self {
            handle,
            revision: Signal::new(0),
            approvals: Signal::new(Vec::new()),
            leases: Signal::new(Vec::new()),
            action_log: Signal::new(Vec::new()),
            dock: Signal::new(dock),
            markdown: Signal::new(StreamingMarkdownState::new()),
        };
        ui.sync_from_kernel();
        ui
    }

    pub(crate) fn sync_from_kernel(&self) {
        let snap = self.handle.snapshot().wait();
        let rev = snap.revision.value();
        let approvals = self.handle.approvals().wait();
        let log = self.handle.action_log().wait().unwrap_or_default();
        let leases = snap.active_leases;

        let pending = approvals
            .iter()
            .filter(|a| a.status == ApprovalStatus::Pending)
            .count();
        let lease_str = if leases.is_empty() {
            "*unlocked*".to_string()
        } else {
            format!("`{}` (*{}*)", leases[0].target, leases[0].holder.id)
        };

        let mut md = StreamingMarkdownState::new();
        md.push_chunk(&format!("### Agent 协同治理计划 (`rev #{rev}`)\n\n"));
        md.push_chunk(&format!(
            "已启用 **Default-Deny**，旧规则 ~~直接执行清理~~ 已替换为 *人类内联审批*（待审批 `{pending}` · 租约 {lease_str}）。\n\n"
        ));
        md.push_chunk("[[slot:inline_approval]]\n\n");
        md.push_chunk(
            "```rust\npilot.execute_cleanup({ \"reason\": \"clean target cache\" })\n```\n",
        );
        md.finish();

        self.revision.set(rev);
        self.approvals.set(approvals);
        self.leases.set(leases);
        self.action_log.set(log);
        self.markdown.set(md);
    }

    fn approve(&self, id: ApprovalId) {
        let _ = self
            .handle
            .decide_approval(
                id,
                Actor::human("desktop-reviewer"),
                ApprovalDecision::Approve {
                    reason: Some("Human approved inside StreamingMarkdownView".into()),
                },
            )
            .wait();
        self.sync_from_kernel();
    }
}

pub(crate) struct PilotWorkbenchView {
    pub(crate) ui: WorkbenchUiSignals,
}

impl Component for PilotWorkbenchView {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let t = current_theme_tokens();
        let ui_for_dock = self.ui.clone();
        let rev = self.ui.revision.get();
        let leases = self.ui.leases.get();
        let log = self.ui.action_log.get();

        let dock = DockWorkspace::new(self.ui.dock, move |panel_id, _| match panel_id {
            "workbench" => {
                let snap = ui_for_dock.handle.snapshot().wait();
                let gov = snap
                    .semantic_tree
                    .get_by_key(&SemanticKey::new("pilot/summary/governance").unwrap())
                    .and_then(|n| n.value.clone())
                    .unwrap_or_default();
                col([
                    text("Workspace Pilot Workbench").title_md(),
                    text(format!("Governance: {gov}")).body(),
                    text("src/oversized.rs (620 lines > 500)").muted(),
                ])
                .gap(8.0)
            }
            "agent_plan" => {
                let ui_slot = ui_for_dock.clone();
                WidgetNode::component(
                    StreamingMarkdownView::new(ui_for_dock.markdown).slot_renderer(
                        move |slot_id, _| {
                            if slot_id != "inline_approval" {
                                return text(slot_id).muted();
                            }
                            let approvals = ui_slot.approvals.get();
                            if let Some(pending) = approvals
                                .iter()
                                .rev()
                                .find(|a| a.status == ApprovalStatus::Pending)
                            {
                                let id = pending.id;
                                let ui_btn = ui_slot.clone();
                                let header = WidgetNode::rich_text(vec![
                                    TextSpan::plain(" 内联审批拦截 ")
                                        .bold()
                                        .color(Color::rgb(17, 17, 17))
                                        .background(t.status_warning),
                                    TextSpan::plain(format!(" {} ", pending.request.action))
                                        .monospace()
                                        .bold()
                                        .color(t.text_title),
                                ]);
                                let approve_btn = WidgetNode::component(
                                    Button::new("批准执行")
                                        .semantic_key(
                                            SemanticKey::new(format!(
                                                "pilot/inline-approval/approve-{}",
                                                id.value()
                                            ))
                                            .unwrap(),
                                        )
                                        .on_click(move || ui_btn.approve(id)),
                                );
                                return col([header, approve_btn]).gap(6.0).p(8.0);
                            }
                            if approvals
                                .iter()
                                .any(|a| a.status == ApprovalStatus::Approved)
                            {
                                return WidgetNode::rich_text(vec![
                                    TextSpan::plain(" ✓ 已批准执行 ")
                                        .bold()
                                        .color(Color::rgb(17, 17, 17))
                                        .background(t.status_success),
                                    TextSpan::plain(format!(" rev #{} ", ui_slot.revision.get()))
                                        .monospace()
                                        .bold()
                                        .color(t.accent_primary),
                                ]);
                            }
                            text("等待 AI Agent 高危提案").muted()
                        },
                    ),
                )
            }
            _ => text("Source Inspector").body(),
        })
        .viewport_size(1240.0, 680.0);

        let lease_badge = if let Some(first) = leases.first() {
            format!("EditLease: {} ({})", first.target, first.holder.id)
        } else {
            "EditLease: unlocked".to_string()
        };
        let status_bar = WidgetNode::rich_text(vec![
            TextSpan::plain(" ◆ AGENT KERNEL ")
                .bold()
                .color(t.text_on_accent)
                .background(t.accent_primary),
            TextSpan::plain(format!("  rev #{rev}  "))
                .monospace()
                .bold()
                .color(t.accent_primary),
            TextSpan::plain(lease_badge).bold().color(t.status_warning),
            TextSpan::plain(format!("  ·  ActionLog {}", log.len())).color(t.text_muted),
        ]);

        col([
            row([text("Workspace Pilot").title_md()]).items_center(),
            col([WidgetNode::component(dock)])
                .items_stretch()
                .grow(1.0)
                .w_full(),
            status_bar,
        ])
        .items_stretch()
        .gap(8.0)
        .p(12.0)
        .full()
    }
}
