//! Declarative views: toolbar, downloads page, settings tabs, and the "new download" modal.

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, DropPayload, Event, EventPropagation, ExternalDropKind, OverlaySpec,
    WidgetNode,
};
use ironside_core::semantic::SemanticKey;
use ironside_widget::{
    ContextMenuItem, DataTable, NumberInput, Select, SelectOption, Slider, Switch, TabItem, Tabs,
    TextInput, current_theme_tokens, rsx,
};

use crate::state::AppState;

pub fn key(raw: &str) -> SemanticKey {
    SemanticKey::new(raw).expect("valid static semantic key")
}

fn label(text: impl Into<String>) -> WidgetNode {
    let t = current_theme_tokens();
    let content = text.into();
    rsx! { <Text color={t.text_primary}>{content}</Text> }
}

fn press_button(state: &Rc<AppState>, text: &str, semantic: &'static str) -> WidgetNode {
    let s = Rc::clone(state);
    rsx! {
        <Button semantic_key={key(semantic)} on_click={move || s.press(semantic)}>
            {text}
        </Button>
    }
}

pub struct Root {
    pub state: Rc<AppState>,
    pub rows_visible: f32,
}

impl Component for Root {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let st = &self.state;
        let t = current_theme_tokens();
        let drop_state = Rc::clone(st);
        ctx.on_event(move |event| {
            let Event::ExternalDrop(drop) = event else {
                return EventPropagation::Continue;
            };
            let ExternalDropKind::Drop { payload, .. } = &drop.kind else {
                return EventPropagation::Continue;
            };
            match payload {
                DropPayload::Files(files) => {
                    for f in files {
                        drop_state.add_dropped(&f.name);
                    }
                }
                DropPayload::Url(text) | DropPayload::Text(text) => drop_state.add_dropped(text),
                _ => {}
            }
            EventPropagation::Stop
        });
        let page = st.page.get();

        let nav_buttons: Vec<WidgetNode> = ["downloads", "settings"]
            .into_iter()
            .map(|id| {
                let s = Rc::clone(st);
                let text = if id == "downloads" {
                    "下载"
                } else {
                    "设置"
                };
                rsx! {
                    <Button
                        semantic_key={key(&format!("dm/nav/{id}"))}
                        on_click={move || s.page.set(id.to_string())}
                    >
                        {text}
                    </Button>
                }
            })
            .collect();

        let body = if page == "settings" {
            rsx! { <SettingsPage state={Rc::clone(st)} /> }
        } else {
            rsx! { <DownloadsPage state={Rc::clone(st)} rows_visible={self.rows_visible} /> }
        };

        rsx! {
            <Col gap={10} p={12} bg={t.surface_canvas}>
                <Row items-center gap={16}>
                    <Row items-center gap={8}>
                        {nav_buttons}
                    </Row>
                    <Row items-center gap={8}>
                        {label("主题")}
                        {press_button(st, "浅色", "dm/theme/light")}
                        {press_button(st, "深色", "dm/theme/dark")}
                        {press_button(st, "跟随系统", "dm/theme/system")}
                    </Row>
                </Row>
                {body}
                {label(format!("状态：{}", st.status.get()))}
                {st.dialog_open.get().then(|| rsx! {
                    <Overlay spec={OverlaySpec::modal()}>
                        <NewDownloadDialog state={Rc::clone(st)} />
                    </Overlay>
                })}
            </Col>
        }
    }
}

struct DownloadsPage {
    state: Rc<AppState>,
    rows_visible: f32,
}

impl Component for DownloadsPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let st = &self.state;
        let rows: Vec<_> = st.downloads.get().iter().map(|d| d.to_row()).collect();
        let total = rows.len();
        let s = Rc::clone(st);
        let table = DataTable::new(rows, st.table, 28.0, self.rows_visible * 28.0)
            .scroll_y(st.scroll_y)
            .semantic_key(key("dm/table"))
            .context_menu_items(vec![
                ContextMenuItem::new("pause", "暂停 / 继续"),
                ContextMenuItem::new("delete", "删除"),
                ContextMenuItem::new("open-dir", "打开目录"),
            ])
            .on_context_action(move |action, row_id| {
                let mut ids = s.selected_ids();
                if let Ok(id) = row_id.parse()
                    && !ids.contains(&id)
                {
                    ids = vec![id];
                }
                match action.as_str() {
                    "pause" => s.toggle_pause(&ids),
                    "delete" => s.delete(&ids),
                    "open-dir" => s.open_dir(&ids),
                    _ => {}
                }
            });

        rsx! {
            <Col gap={8}>
                <Row items-center gap={8}>
                    {press_button(st, "新建下载", "dm/new")}
                    {press_button(st, "暂停/继续", "dm/pause")}
                    {press_button(st, "删除", "dm/delete")}
                    {press_button(st, "打开目录", "dm/open-dir")}
                    {label(format!(
                        "共 {total} 个任务，已选 {} 个",
                        st.table.get().selected_rows.len()
                    ))}
                </Row>
                <Component value={table} />
            </Col>
        }
    }
}

struct SettingsPage {
    state: Rc<AppState>,
}

impl Component for SettingsPage {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let st = Rc::clone(&self.state);
        let active = ironside_reactivity::Signal::new("general".to_string());
        let general = {
            let st = Rc::clone(&st);
            TabItem::new("general", "常规", move |_| {
                rsx! {
                    <Col gap={10}>
                        <Component
                            value={Switch::new("下载完成通知", st.notifications)
                                .semantic_key(key("dm/settings/notify"))}
                        />
                        <Component
                            value={Switch::new("开机自动启动", st.autostart)
                                .semantic_key(key("dm/settings/autostart"))}
                        />
                    </Col>
                }
            })
        };
        let network = {
            let st = Rc::clone(&st);
            TabItem::new("network", "网络", move |_| {
                let limit = st.speed_limit.get();
                let limit_text = if limit <= 0.0 {
                    "限速：不限制".to_string()
                } else {
                    format!("限速：{limit:.0} MB/s")
                };
                rsx! {
                    <Col gap={10}>
                        {label(limit_text)}
                        <Component
                            value={Slider::new(st.speed_limit, 0.0, 50.0)
                                .step(1.0)
                                .width(260.0)
                                .label("速度上限")
                                .semantic_key(key("dm/settings/limit"))}
                        />
                        {label("最大同时下载数")}
                        <Component
                            value={NumberInput::new(st.max_concurrent, 1.0, 16.0)
                                .step(1.0)
                                .precision(0)
                                .label("最大并发")
                                .semantic_key(key("dm/settings/concurrent"))}
                        />
                    </Col>
                }
            })
        };
        rsx! {
            <Component
                value={Tabs::new(vec![general, network], active)
                    .semantic_key(key("dm/settings/tabs"))}
            />
        }
    }
}

struct NewDownloadDialog {
    state: Rc<AppState>,
}

impl Component for NewDownloadDialog {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let st = &self.state;
        let t = current_theme_tokens();
        let s_submit = Rc::clone(st);
        let url = TextInput::new(st.url)
            .placeholder("粘贴或输入下载地址（支持中文输入法）")
            .width(380.0)
            .clipboard(std::sync::Arc::clone(&st.clipboard))
            .label("下载地址")
            .semantic_key(key("dm/dialog/url"))
            .on_submit(move |_| {
                s_submit.submit_dialog();
            });
        let dir = TextInput::new(st.save_dir)
            .width(280.0)
            .clipboard(std::sync::Arc::clone(&st.clipboard))
            .label("保存目录")
            .semantic_key(key("dm/dialog/dir"));
        let category = Select::new(
            vec![
                SelectOption::new("software", "软件"),
                SelectOption::new("video", "视频"),
                SelectOption::new("document", "文档"),
                SelectOption::new("other", "其他"),
            ],
            st.category,
        )
        .width(160.0)
        .semantic_key(key("dm/dialog/category"));

        rsx! {
            <Col
                gap={10}
                p={16}
                bg={t.surface_popup}
                rounded={8}
                border={(1, t.border_normal)}
            >
                {label("新建下载")}
                <Component value={url} />
                <Row items-center gap={8}>
                    <Component value={dir} />
                    {press_button(st, "浏览…", "dm/dialog/browse")}
                </Row>
                <Row items-center gap={8}>
                    {label("分类")}
                    <Component value={category} />
                </Row>
                <Row items-center gap={8}>
                    {press_button(st, "创建", "dm/dialog/create")}
                    {press_button(st, "取消", "dm/dialog/cancel")}
                </Row>
            </Col>
        }
    }
}
