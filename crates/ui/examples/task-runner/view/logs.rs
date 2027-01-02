//! Right-hand tabbed inspector: live streaming stdout/stderr viewer, job command details, and
//! AgentKernel approval + Action Log governance console.

use std::rc::Rc;

use ironside_core::agent::ApprovalStatus;
use ironside_core::component::WidgetNode;
use ironside_core::style::Overflow;
use ironside_widget::{
    Checkbox, SelectableText, TabItem, Tabs, TextInput, current_theme_tokens, rsx,
};

use crate::state::RunnerState;
use crate::theme::{badge, body, card, danger_button, divider, key, muted, subtle_button, title};

pub fn build_inspector_pane(st: &Rc<RunnerState>) -> WidgetNode {
    let t = current_theme_tokens();

    let s_logs = Rc::clone(st);
    let logs_tab = TabItem::new("logs", "实时日志流", move |_| {
        build_logs_panel(&s_logs)
    });

    let s_approvals = Rc::clone(st);
    let pending = st.pending_approval_count();
    let app_title = if pending > 0 {
        format!("审批 ({pending})")
    } else {
        "Agent 审批".to_string()
    };
    let approvals_tab = TabItem::new("approvals", app_title, move |_| {
        build_approvals_panel(&s_approvals)
    });

    let tabs = Tabs::new(vec![logs_tab, approvals_tab], st.inspector_tab)
        .semantic_key(key("runner/inspector/tabs"));

    rsx! {
        <Col
            gap={8}
            w={400}
            p={10}
            bg={t.surface_panel}
            rounded={8}
            border={(1, t.border_normal)}
        >
            <Component value={tabs} />
        </Col>
    }
}

fn build_logs_panel(st: &Rc<RunnerState>) -> WidgetNode {
    let t = current_theme_tokens();
    let focused = st.focused_job_id.get();
    let job_title = focused
        .as_deref()
        .and_then(|id| st.jobs.get().into_iter().find(|j| j.id == id))
        .map(|j| format!("{} (`{}`)", j.name, j.command_line()))
        .unwrap_or_else(|| "全部作业汇总日志".to_string());

    let lines = st.logs_for_job(focused.as_deref());
    let rendered = if lines.is_empty() {
        "尚无日志输出。点击「全部运行」或右键某作业启动真实子进程。".to_string()
    } else {
        lines
            .iter()
            .rev()
            .take(120)
            .collect::<Vec<_>>()
            .into_iter()
            .rev()
            .map(|l| format!("[{:>6}ms][{}] {}", l.elapsed_ms, l.stream.tag(), l.text))
            .collect::<Vec<_>>()
            .join("\n")
    };

    let s_all = Rc::clone(st);
    let s_copy = Rc::clone(st);
    let s_clear = Rc::clone(st);
    let rendered_copy = rendered.clone();

    rsx! {
        <Col items-stretch gap={8}>
            {muted(job_title)}
            <Row items-center gap={6}>
                <Component
                    value={TextInput::new(st.log_filter_text)
                        .placeholder("过滤日志关键字...")
                        .width(170.0)
                        .clipboard(std::sync::Arc::clone(&st.clipboard))
                        .semantic_key(key("runner/logs/filter"))}
                />
                <Component
                    value={Checkbox::new("仅 stderr", st.log_only_stderr)
                        .semantic_key(key("runner/logs/stderr"))}
                />
            </Row>
            <Row items-center gap={6}>
                {subtle_button("看全部日志", "runner/logs/all", move || {
                    s_all.focused_job_id.set(None);
                })}
                {subtle_button("复制日志", "runner/logs/copy", move || {
                    s_copy.clipboard.write_text(&rendered_copy);
                    s_copy.status.set("已复制当前过滤后的日志".to_string());
                })}
                {subtle_button("清空缓冲", "runner/logs/clear", move || {
                    s_clear.logs.set(Vec::new());
                })}
            </Row>
            {divider()}
            <Container
                p={8}
                bg={t.surface_canvas}
                rounded={6}
                overflow={Overflow::Auto}
                h={460}
            >
                <Component
                    value={SelectableText::new(rendered)
                        .clipboard(std::sync::Arc::clone(&st.clipboard))
                        .semantic_key(key("runner/logs/content"))}
                />
            </Container>
        </Col>
    }
}

fn build_approvals_panel(st: &Rc<RunnerState>) -> WidgetNode {
    let t = current_theme_tokens();
    let approvals = st.approvals.get();
    let logs = st.action_log.get();
    let s_sim = Rc::clone(st);

    let approval_nodes: Vec<WidgetNode> = if approvals.is_empty() {
        vec![muted("当前无审批记录。")]
    } else {
        approvals
            .iter()
            .rev()
            .take(6)
            .map(|rec| {
                let color = match rec.status {
                    ApprovalStatus::Pending => t.status_warning,
                    ApprovalStatus::Approved => t.status_success,
                    _ => t.status_danger,
                };
                let pending_actions = (rec.status == ApprovalStatus::Pending).then(|| {
                    let id = rec.id;
                    let s_ok = Rc::clone(st);
                    let s_no = Rc::clone(st);
                    [
                        rsx! {
                            <Button
                                semantic_key={key(&format!("runner/approve/{id}"))}
                                on_click={move || s_ok.decide_approval(id, true)}
                            >
                                "批准"
                            </Button>
                        },
                        danger_button("拒绝", &format!("runner/reject/{id}"), move || {
                            s_no.decide_approval(id, false);
                        }),
                    ]
                });
                card(
                    vec![
                        rsx! {
                            <Row items-center gap={6}>
                                {badge(format!("#{}", rec.id), color)}
                                {body(format!("{} ({:?})", rec.request.action, rec.status))}
                                {pending_actions}
                            </Row>
                        },
                        muted(rec.impact_summary.clone()),
                    ],
                    4.0,
                )
            })
            .collect()
    };

    let log_nodes: Vec<WidgetNode> = logs
        .iter()
        .rev()
        .take(8)
        .map(|entry| {
            muted(format!(
                "#{} [r{}] {} ({:?})",
                entry.seq, entry.revision_after.0, entry.action, entry.actor.kind
            ))
        })
        .collect();

    rsx! {
        <Col items-stretch gap={6}>
            <Button
                semantic_key={key("runner/approvals/sim")}
                on_click={move || s_sim.simulate_agent_custom_job()}
            >
                "模拟 AI Agent 注册高危命令"
            </Button>
            {muted("AI Agent 注册任意外部命令时必须经人类操作员批准。")}
            {approval_nodes}
            {divider()}
            {title("Action Log 审计", 13.0)}
            {log_nodes}
        </Col>
    }
}
