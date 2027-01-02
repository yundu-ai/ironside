//! Right-hand tabbed forensic inspector: JSON/ActionLog field TreeView, surrounding ±8-line raw
//! context viewer, and forensic bookmark notes + Agent Approval guard.

use std::rc::Rc;

use ironside_core::agent::ApprovalStatus;
use ironside_core::component::WidgetNode;
use ironside_core::style::Overflow;
use ironside_widget::{
    SelectableText, TabItem, Tabs, TextInput, TreeView, current_theme_tokens, rsx,
};

use crate::state::StudioState;
use crate::theme::{badge, body, card, danger_button, divider, key, muted, subtle_button, title};

pub fn build_inspector(st: &Rc<StudioState>) -> WidgetNode {
    let t = current_theme_tokens();

    let s_fields = Rc::clone(st);
    let fields_tab = TabItem::new("fields", "字段树", move |_| build_fields_tab(&s_fields));

    let s_ctx = Rc::clone(st);
    let ctx_tab = TabItem::new("context", "上下文", move |_| build_context_tab(&s_ctx));

    let s_bm = Rc::clone(st);
    let pending = st.pending_approvals();
    let bm_label = if pending > 0 {
        format!("书签·审批({pending})")
    } else {
        format!("书签 ({})", st.bookmarks.get().len())
    };
    let bm_tab = TabItem::new("bookmarks", bm_label, move |_| build_bookmarks_tab(&s_bm));

    let tabs = Tabs::new(vec![fields_tab, ctx_tab, bm_tab], st.inspector_tab)
        .semantic_key(key("studio/inspector/tabs"));

    rsx! {
        <Col
            gap={8}
            w={410}
            p={10}
            bg={t.surface_panel}
            rounded={8}
            border={(1, t.border_normal)}
        >
            <Component value={tabs} />
        </Col>
    }
}

fn build_fields_tab(st: &Rc<StudioState>) -> WidgetNode {
    let t = current_theme_tokens();
    let selected = st.selected_line.get();
    let entry = selected.and_then(|ln| st.entries.get().into_iter().find(|e| e.line_no == ln));

    if let Some(e) = entry {
        let action_card = e.action_meta.map(|meta| {
            card(
                vec![
                    title("Ironside Action Log 审计元数据", 13.0),
                    body(format!(
                        "seq #{} · rev {} -> {} · {}",
                        meta.seq, meta.revision_before, meta.revision_after, meta.action
                    )),
                    muted(format!("actor: {} · outcome: {}", meta.actor, meta.outcome)),
                ],
                4.0,
            )
        });
        rsx! {
            <Col items-stretch gap={8}>
                <Row items-center gap={6}>
                    {badge(format!("Line #{}", e.line_no), t.accent_primary)}
                    {badge(e.level.as_str(), e.level.color())}
                    {badge(e.source, t.text_muted)}
                </Row>
                {action_card}
                {divider()}
                <Component
                    value={TreeView::new(st.json_tree_nodes.get(), st.json_tree_state, 24.0, 320.0)
                        .scroll_y(st.json_tree_scroll)
                        .width(370.0)
                        .semantic_key(key("studio/inspector/json-tree"))}
                />
            </Col>
        }
    } else {
        rsx! {
            <Col items-stretch gap={8}>
                {muted("选择任意日志行以展开结构化 JSON 或 Action Log 字段树。")}
            </Col>
        }
    }
}

fn build_context_tab(st: &Rc<StudioState>) -> WidgetNode {
    let t = current_theme_tokens();
    let ctx_text = st.context_window_text(8);
    let s_copy = Rc::clone(st);
    let copy_buf = ctx_text.clone();

    rsx! {
        <Col items-stretch gap={8}>
            <Row items-center gap={8}>
                {muted("当前行前后 ±8 行真实日志上下文（>> 标记命中行）：")}
                {subtle_button("复制上下文", "studio/ctx/copy", move || {
                    s_copy.clipboard.write_text(&copy_buf);
                    s_copy.status.set("已复制日志上下文".to_string());
                })}
            </Row>
            <Container
                p={8}
                bg={t.surface_canvas}
                rounded={6}
                overflow={Overflow::Auto}
                h={410}
            >
                <Component
                    value={SelectableText::new(ctx_text)
                        .clipboard(std::sync::Arc::clone(&st.clipboard))
                        .semantic_key(key("studio/ctx/text"))}
                />
            </Container>
        </Col>
    }
}

fn build_bookmarks_tab(st: &Rc<StudioState>) -> WidgetNode {
    let t = current_theme_tokens();
    let selected = st.selected_line.get();
    let s_save = Rc::clone(st);
    let s_sim = Rc::clone(st);

    let prompt = match selected {
        Some(ln) => format!("为第 {ln} 行添加取证排障批注："),
        None => "先选中一行日志以添加批注：".to_string(),
    };

    let approvals = st.approvals.get();
    let approval_cards: Vec<WidgetNode> = approvals
        .iter()
        .rev()
        .filter(|a| a.status == ApprovalStatus::Pending)
        .map(|rec| {
            let id = rec.id;
            let s_ok = Rc::clone(st);
            let s_no = Rc::clone(st);
            card(
                vec![
                    body(format!(
                        "待审批 #{id}：{} ({})",
                        rec.request.action, rec.request.actor.id
                    )),
                    rsx! {
                        <Row items-center gap={6}>
                            <Button
                                semantic_key={key(&format!("studio/approve/{id}"))}
                                on_click={move || s_ok.decide_approval(id, true)}
                            >
                                "批准清空"
                            </Button>
                            {danger_button("拒绝", &format!("studio/reject/{id}"), move || {
                                s_no.decide_approval(id, false);
                            })}
                        </Row>
                    },
                ],
                5.0,
            )
        })
        .collect();

    let bms = st.bookmarks.get();
    let bookmark_nodes: Vec<WidgetNode> = if bms.is_empty() {
        vec![muted("尚无取证书签。")]
    } else {
        bms.iter()
            .take(12)
            .map(|(&ln, note)| {
                let s_jump = Rc::clone(st);
                let note_text = if note.is_empty() {
                    "（无批注）".to_string()
                } else {
                    note.clone()
                };
                card(
                    vec![rsx! {
                        <Row items-center gap={6}>
                            {badge(format!("Line #{ln}"), t.accent_primary)}
                            {body(note_text)}
                            {subtle_button("定位", &format!("studio/bm/jump-{ln}"), move || {
                                s_jump.inspect_line(ln);
                            })}
                        </Row>
                    }],
                    4.0,
                )
            })
            .collect()
    };

    rsx! {
        <Col items-stretch gap={6}>
            {muted(prompt)}
            <Component
                value={TextInput::new(st.note_editor)
                    .placeholder("输入根因分析或待跟进事项...")
                    .width(360.0)
                    .clipboard(std::sync::Arc::clone(&st.clipboard))
                    .semantic_key(key("studio/bm/note"))}
            />
            <Row items-center gap={6}>
                <Button
                    semantic_key={key("studio/bm/save")}
                    on_click={move || s_save.save_bookmark_note()}
                >
                    "保存书签批注"
                </Button>
                {subtle_button("模拟 Agent 请求清空书签", "studio/bm/agent-clear", move || {
                    s_sim.simulate_agent_clear_bookmarks();
                })}
            </Row>
            {divider()}
            {approval_cards}
            {bookmark_nodes}
        </Col>
    }
}
