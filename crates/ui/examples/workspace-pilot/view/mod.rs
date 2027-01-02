//! Root layout shell for `workspace-pilot`: top command bar, sidebar + TreeView, draggable
//! `DockWorkspace` (engineering workbench + `StreamingMarkdownView` AI Copilot / Source
//! Inspector), live `Revision` / `EditLease` native `RichText` governance bar, and report modal.

mod copilot;
mod inspector;
mod panels;
mod workbench;

use std::path::PathBuf;
use std::rc::Rc;

use ironside_core::agent::ActorKind;
use ironside_core::component::{
    BuildContext, Component, DropPayload, Event, EventPropagation, ExternalDropKind, WidgetNode,
};
use ironside_core::rich_text::TextSpan;
use ironside_widget::{
    DockWorkspace, SelectableText, StyledNode, ThemeMode, TreeView, current_theme_tokens, rsx,
    set_theme_mode,
};

use crate::state::{PilotState, PilotTab};
use crate::theme::{badge, body, divider, key, modal, muted, nav_button, subtle_button, title};

pub struct PilotRoot {
    pub state: Rc<PilotState>,
    pub table_height: f32,
}

impl Component for PilotRoot {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let st = &self.state;
        let t = current_theme_tokens();

        let drop_st = Rc::clone(st);
        ctx.on_event(move |ev| {
            let Event::ExternalDrop(drop) = ev else {
                return EventPropagation::Continue;
            };
            let ExternalDropKind::Drop { payload, .. } = &drop.kind else {
                return EventPropagation::Continue;
            };
            if let DropPayload::Files(files) = payload
                && let Some(first) = files.first()
            {
                let path = PathBuf::from(&first.name);
                if path.is_dir() {
                    drop_st.request_rescan(path);
                } else if let Some(parent) = path.parent() {
                    drop_st.request_rescan(parent.to_path_buf());
                }
                return EventPropagation::Stop;
            }
            EventPropagation::Continue
        });

        let st_for_dock = Rc::clone(st);
        let st_for_resize = Rc::clone(st);
        let table_height = self.table_height;
        let dock = DockWorkspace::new(st.dock_layout, move |panel_id, _| match panel_id {
            "workbench" => match st_for_dock.active_tab.get() {
                PilotTab::Files => workbench::build_files_view(&st_for_dock, table_height),
                PilotTab::Search => panels::build_search_view(&st_for_dock),
                PilotTab::Health => panels::build_health_view(&st_for_dock),
                PilotTab::Cleanup => panels::build_cleanup_view(&st_for_dock),
                PilotTab::Approvals => panels::build_approvals_view(&st_for_dock),
            },
            "agent_plan" => copilot::build_agent_plan_panel(&st_for_dock),
            "inspector" => inspector::build_inspector(&st_for_dock),
            other => muted(format!("未知停靠面板：{other}")),
        })
        .viewport_size(1020.0, self.table_height)
        .on_split_resize(move |split_id, ratio| {
            st_for_resize.status.set(format!(
                "停靠分屏 `{split_id}` 已调整为 {:.0}% / {:.0}%",
                ratio * 100.0,
                (1.0 - ratio) * 100.0
            ));
        });

        rsx! {
            <Col items-stretch gap={10} p={12} bg={t.surface_canvas} full>
                {build_top_bar(st)}
                {divider()}
                <Row items-stretch grow={1} gap={12}>
                    {build_sidebar(st, (self.table_height - 140.0).max(160.0))}
                    <Col items-stretch grow={1} min_w={0} min_h={0}>
                        <Component value={dock} />
                    </Col>
                </Row>
                {divider()}
                {build_governance_status_bar(st)}
                {st.report_modal_open.get().then(|| build_report_modal(st))}
            </Col>
        }
    }
}

fn build_governance_status_bar(st: &Rc<PilotState>) -> WidgetNode {
    let t = current_theme_tokens();
    let rev = st.revision.get();
    let leases = st.active_leases.get();
    let log = st.action_log.get();
    let pending = st.pending_approval_count();
    let human_ops = log
        .iter()
        .filter(|e| e.actor.kind == ActorKind::Human)
        .count();
    let agent_ops = log
        .iter()
        .filter(|e| e.actor.kind == ActorKind::Agent)
        .count();

    let (lease_text, lease_color, lease_btn_label) = if let Some(first) = leases.first() {
        (
            format!("EditLease: {} ({})", first.target, first.holder.id),
            t.status_warning,
            "释放 EditLease",
        )
    } else {
        (
            "EditLease: unlocked".to_string(),
            t.status_success,
            "锁定 EditLease",
        )
    };

    let mut spans = vec![
        TextSpan::plain(" ◆ AGENT KERNEL ")
            .bold()
            .color(t.text_on_accent)
            .background(t.accent_primary),
        TextSpan::plain("  ").color(t.text_muted),
        TextSpan::plain(format!(" rev #{rev} "))
            .monospace()
            .bold()
            .color(t.accent_primary)
            .background(t.surface_control),
        TextSpan::plain("  ·  ").color(t.text_muted),
        TextSpan::plain(lease_text).bold().color(lease_color),
        TextSpan::plain("  ·  Human ").color(t.text_muted),
        TextSpan::plain(human_ops.to_string())
            .bold()
            .color(t.status_success),
        TextSpan::plain(" / Agent ").color(t.text_muted),
        TextSpan::plain(agent_ops.to_string())
            .bold()
            .color(t.accent_primary),
    ];
    if pending > 0 {
        spans.push(
            TextSpan::plain(format!("  ·  ! 待审批 {pending}"))
                .bold()
                .color(t.status_warning),
        );
    }

    let status_rich = WidgetNode::rich_text(spans)
        .text_size(12.0)
        .color(t.text_primary);
    let s_lease = Rc::clone(st);
    let s_replay = Rc::clone(st);

    rsx! {
        <Row justify-between items-center gap={10}>
            <Row items-center gap={10}>
                {status_rich}
                {muted(st.status.get())}
            </Row>
            <Row items-center gap={6}>
                {subtle_button(lease_btn_label, "pilot/status/lease", move || {
                    s_lease.toggle_cleanup_lease();
                })}
                {subtle_button("时间旅行回放", "pilot/status/replay", move || {
                    s_replay.verify_time_travel_replay();
                })}
            </Row>
        </Row>
    }
}

fn build_top_bar(st: &Rc<PilotState>) -> WidgetNode {
    let t = current_theme_tokens();
    let root_label = st.root_path.get().display().to_string();
    let pending = st.pending_approval_count();

    let s_pick = Rc::clone(st);
    let s_rescan = Rc::clone(st);
    let s_report = Rc::clone(st);
    let s_win = Rc::clone(st);

    rsx! {
        <Row justify-between items-center gap={12}>
            <Row items-center gap={8}>
                {title("Workspace Pilot", 17.0)}
                {badge(root_label, t.text_primary)}
                {(pending > 0).then(|| badge(format!("待审批 {pending}"), t.status_warning))}
            </Row>
            <Row items-center gap={6}>
                {subtle_button("选择目录…", "pilot/top/pick", move || {
                    if let Some(cb) = s_pick.host.borrow().pick_folder.clone() {
                        cb();
                    } else {
                        s_pick.status.set("当前宿主不支持目录选择弹窗".to_string());
                    }
                })}
                {subtle_button("重新扫描", "pilot/top/rescan", move || {
                    s_rescan.request_rescan(s_rescan.root_path.get());
                })}
                <Button
                    semantic_key={key("pilot/top/report")}
                    on_click={move || {
                        let _ = s_report.generate_report();
                        s_report.report_modal_open.set(true);
                    }}
                >
                    "巡检报告"
                </Button>
                {subtle_button("独立报告窗", "pilot/top/popout", move || {
                    let _ = s_win.generate_report();
                    if let Some(cb) = s_win.host.borrow().open_report_window.clone() {
                        cb();
                    } else {
                        s_win.report_modal_open.set(true);
                    }
                })}
                {subtle_button("浅色", "pilot/theme/light", || {
                    set_theme_mode(ThemeMode::Light)
                })}
                {subtle_button("深色", "pilot/theme/dark", || {
                    set_theme_mode(ThemeMode::Dark)
                })}
                {subtle_button("系统", "pilot/theme/system", || {
                    set_theme_mode(ThemeMode::System)
                })}
            </Row>
        </Row>
    }
}

fn build_sidebar(st: &Rc<PilotState>, tree_height: f32) -> WidgetNode {
    let t = current_theme_tokens();
    let active = st.active_tab.get();
    let snap = st.snapshot.get();
    let max_lines = st.max_lines_usize();
    let over_cnt = snap.oversized_count(max_lines);
    let queue_cnt = st.cleanup_queue.get().len();
    let pending_cnt = st.pending_approval_count();

    let tab_btn = |tab: PilotTab, label: String, sem: &'static str| {
        let s = Rc::clone(st);
        nav_button(label, sem, active == tab, move || s.active_tab.set(tab))
    };

    let s_clear = Rc::clone(st);
    let checked_cnt = st.tree_state.get().checked_leaves.len();
    let tree_title = if checked_cnt == 0 {
        "目录树过滤（勾选联动）".to_string()
    } else {
        format!("已勾选 {checked_cnt} 项")
    };

    let tree = TreeView::new(st.tree_nodes.get(), st.tree_state, 24.0, tree_height)
        .scroll_y(st.tree_scroll)
        .width(236.0)
        .semantic_key(key("pilot/tree"));

    rsx! {
        <Col
            gap={8}
            w={256}
            p={10}
            bg={t.surface_panel}
            rounded={8}
            border={(1, t.border_normal)}
        >
            <Col items-stretch gap={6}>
                {tab_btn(
                    PilotTab::Files,
                    format!("文件总览 ({})", snap.files.len()),
                    "pilot/nav/files",
                )}
                {tab_btn(
                    PilotTab::Search,
                    format!("全文检索 ({})", st.search_results.get().len()),
                    "pilot/nav/search",
                )}
                {tab_btn(
                    PilotTab::Health,
                    format!("规范巡检 ({over_cnt})"),
                    "pilot/nav/health",
                )}
                {tab_btn(
                    PilotTab::Cleanup,
                    format!("清理队列 ({queue_cnt})"),
                    "pilot/nav/cleanup",
                )}
                {tab_btn(
                    PilotTab::Approvals,
                    format!("Agent 审批 ({pending_cnt})"),
                    "pilot/nav/approvals",
                )}
            </Col>
            {divider()}
            <Row items-center gap={6}>
                {muted(tree_title)}
                {subtle_button("重置", "pilot/tree/clear", move || {
                    let mut ts = s_clear.tree_state.get();
                    ts.checked_leaves.clear();
                    s_clear.tree_state.set(ts);
                })}
            </Row>
            <Component value={tree} />
        </Col>
    }
}

fn build_report_modal(st: &Rc<PilotState>) -> WidgetNode {
    let md = st.report_markdown.get();
    let s_copy = Rc::clone(st);
    let s_save = Rc::clone(st);
    let s_close = Rc::clone(st);
    let md_copy = md.clone();
    let md_save = md.clone();

    modal(
        "工程规范巡检与体积分析报告（Markdown）",
        680.0,
        vec![
            rsx! {
                <Component
                    value={SelectableText::new(md)
                        .clipboard(std::sync::Arc::clone(&st.clipboard))
                        .semantic_key(key("pilot/report/body"))}
                />
            },
            rsx! {
                <Row items-center gap={8}>
                    {subtle_button("复制 Markdown", "pilot/report/copy", move || {
                        s_copy.clipboard.write_text(&md_copy);
                        s_copy
                            .status
                            .set("已复制 Markdown 报告到剪贴板".to_string());
                    })}
                    <Button
                        semantic_key={key("pilot/report/save")}
                        on_click={move || {
                            if let Some(cb) = s_save.host.borrow().save_report.clone() {
                                cb(md_save.clone());
                            } else {
                                s_save.status.set("当前宿主不支持文件保存弹窗".to_string());
                            }
                        }}
                    >
                        "保存为文件…"
                    </Button>
                    {subtle_button("关闭", "pilot/report/close", move || {
                        s_close.report_modal_open.set(false);
                    })}
                </Row>
            },
        ],
    )
}

/// Independent child window showing the generated Markdown audit report.
pub struct ReportChildWindow {
    pub state: Rc<PilotState>,
}

impl Component for ReportChildWindow {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let t = current_theme_tokens();
        let md = self.state.report_markdown.get();
        let s_copy = Rc::clone(&self.state);
        let s_refresh = Rc::clone(&self.state);
        let md_copy = md.clone();
        let display_md = if md.is_empty() {
            "点击「刷新报告」生成最新工作区巡检报告。".to_string()
        } else {
            md
        };

        rsx! {
            <Col gap={10} p={14} bg={t.surface_canvas}>
                <Row items-center gap={8}>
                    {title("独立审计报告窗", 16.0)}
                    {subtle_button("刷新报告", "pilot/child/refresh", move || {
                        let _ = s_refresh.generate_report();
                    })}
                    {subtle_button("复制全文", "pilot/child/copy", move || {
                        s_copy.clipboard.write_text(&md_copy);
                        s_copy.status.set("已从独立报告窗复制 Markdown".to_string());
                    })}
                </Row>
                {divider()}
                {body(format!("工作区：{}", self.state.root_path.get().display()))}
                <Component
                    value={SelectableText::new(display_md)
                        .clipboard(std::sync::Arc::clone(&self.state.clipboard))}
                />
            </Col>
        }
    }
}
