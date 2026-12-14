//! 平台无关的共享 Todo List 示例组件。
//!
//! 仅依赖 `ironside-component`、`ironside-geometry`、`ironside-reactivity` 与 `ironside-style`，
//! 零终端或图形平台依赖，供 POC-6 终端示例、POC-3 桌面 GPU 示例与 POC-5 移动端宿主直接复用。

use ironside_component::{BuildContext, Component, Event, EventPropagation, Key, WidgetNode};
use ironside_geometry::Insets;
use ironside_reactivity::{Signal, signal};
use ironside_style::{
    Border, BorderStyle, Color, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style,
};

/// 单条待办数据。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TodoItem {
    pub id: u64,
    pub title: String,
    pub completed: bool,
}

/// 待办筛选条件。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TodoFilter {
    All,
    Active,
    Done,
}

/// 响应式 Todo List 状态模型。
#[derive(Clone)]
pub struct TodoState {
    items: Signal<Vec<TodoItem>>,
    next_id: Signal<u64>,
    draft: Signal<String>,
    filter: Signal<TodoFilter>,
    input_focused: Signal<bool>,
}

impl TodoState {
    /// 创建空的待办状态。
    pub fn new() -> Self {
        Self {
            items: signal(Vec::new()),
            next_id: signal(1),
            draft: signal(String::new()),
            filter: signal(TodoFilter::All),
            input_focused: signal(false),
        }
    }

    /// 创建包含预设示例待办的状态，便于交互演示。
    pub fn with_sample_items() -> Self {
        let state = Self::new();
        state.items.set(vec![
            TodoItem {
                id: 1,
                title: "体验 Ironside 跨端 Todo List".to_string(),
                completed: false,
            },
            TodoItem {
                id: 2,
                title: "支持中文宽字符与鼠标点击勾选".to_string(),
                completed: true,
            },
        ]);
        state.next_id.set(3);
        state
    }

    /// 向输入框草稿追加文本。
    pub fn push_str(&self, text: &str) {
        let mut next = self.draft.get();
        next.push_str(text);
        self.draft.set(next);
    }

    /// 删除输入框草稿末尾一个 Unicode 字符。
    pub fn pop_char(&self) {
        let mut next = self.draft.get();
        if next.pop().is_some() {
            self.draft.set(next);
        }
    }

    /// 提交当前草稿为新待办（自动去除首尾空白，空字符串忽略）。
    pub fn submit_draft(&self) {
        let raw = self.draft.get();
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return;
        }
        let id = self.next_id.get();
        self.next_id.set(id + 1);

        let mut items = self.items.get();
        items.push(TodoItem {
            id,
            title: trimmed.to_string(),
            completed: false,
        });
        self.items.set(items);
        self.draft.set(String::new());
    }

    /// 切换指定待办的完成状态。
    pub fn toggle(&self, id: u64) {
        let mut items = self.items.get();
        if let Some(item) = items.iter_mut().find(|item| item.id == id) {
            item.completed = !item.completed;
            self.items.set(items);
        }
    }

    /// 删除指定待办。
    pub fn remove(&self, id: u64) {
        let mut items = self.items.get();
        let before = items.len();
        items.retain(|item| item.id != id);
        if items.len() != before {
            self.items.set(items);
        }
    }

    /// 切换筛选条件。
    pub fn set_filter(&self, filter: TodoFilter) {
        if self.filter.get() != filter {
            self.filter.set(filter);
        }
    }

    /// 获取当前所有待办条目快照。
    pub fn items(&self) -> Vec<TodoItem> {
        self.items.get()
    }
}

impl Default for TodoState {
    fn default() -> Self {
        Self::new()
    }
}

/// 跨端尺寸度量（终端默认 `1.0` 单元格，桌面/移动 GPU 使用逻辑像素尺度）。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TodoMetrics {
    pub padding: f32,
    pub gap: f32,
    pub row_height: f32,
    pub input_height: f32,
    pub add_button_width: f32,
    pub delete_button_width: f32,
    pub font_size: f32,
    pub title_font_size: f32,
    pub corner_radius: f32,
}

impl TodoMetrics {
    /// 终端单元格度量（`1.0 = 1 Cell`）。
    pub const fn terminal() -> Self {
        Self {
            padding: 1.0,
            gap: 1.0,
            row_height: 1.0,
            input_height: 3.0,
            add_button_width: 10.0,
            delete_button_width: 4.0,
            font_size: 14.0,
            title_font_size: 14.0,
            corner_radius: 0.0,
        }
    }

    /// 桌面/移动端逻辑像素度量。
    pub const fn desktop() -> Self {
        Self {
            padding: 12.0,
            gap: 10.0,
            row_height: 32.0,
            input_height: 44.0,
            add_button_width: 96.0,
            delete_button_width: 56.0,
            font_size: 15.0,
            title_font_size: 20.0,
            corner_radius: 6.0,
        }
    }
}

/// 平台无关的共享 Todo List 根组件。
pub struct TodoApp {
    state: TodoState,
    metrics: TodoMetrics,
}

impl TodoApp {
    /// 创建空白 Todo List 应用组件（默认终端度量）。
    pub fn new() -> Self {
        Self {
            state: TodoState::new(),
            metrics: TodoMetrics::terminal(),
        }
    }

    /// 创建含预设示例待办的应用组件（默认终端度量）。
    pub fn with_sample_items() -> Self {
        Self {
            state: TodoState::with_sample_items(),
            metrics: TodoMetrics::terminal(),
        }
    }

    /// 使用外部传入的共享 [`TodoState`] 构造应用组件。
    pub fn with_state(state: TodoState) -> Self {
        Self {
            state,
            metrics: TodoMetrics::terminal(),
        }
    }

    /// 指定桌面/移动端或自定义逻辑尺度度量（不改变组件业务逻辑）。
    pub fn with_metrics(mut self, metrics: TodoMetrics) -> Self {
        self.metrics = metrics;
        self
    }
}

impl Default for TodoApp {
    fn default() -> Self {
        Self::new()
    }
}

const BG_APP: Color = Color::rgb(18, 22, 30);
const BG_PANEL: Color = Color::rgb(26, 32, 44);
const BG_ACTIVE_FILTER: Color = Color::rgb(45, 110, 210);
const BG_INACTIVE_FILTER: Color = Color::rgb(42, 50, 66);
const BG_ADD_BUTTON: Color = Color::rgb(35, 130, 80);
const FG_TITLE: Color = Color::rgb(96, 210, 255);
const FG_COUNT: Color = Color::rgb(255, 200, 90);
const FG_PRIMARY: Color = Color::rgb(235, 240, 248);
const FG_DONE: Color = Color::rgb(100, 220, 140);
const FG_MUTED: Color = Color::rgb(140, 150, 168);
const FG_DELETE: Color = Color::rgb(255, 110, 110);
const BORDER_NORMAL: Color = Color::rgb(90, 104, 128);
const BORDER_FOCUSED: Color = Color::rgb(96, 210, 255);

impl Component for TodoApp {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        let all_items = self.state.items.get();
        let active_filter = self.state.filter.get();
        let remaining = all_items.iter().filter(|item| !item.completed).count();

        let visible_items: Vec<TodoItem> = all_items
            .into_iter()
            .filter(|item| match active_filter {
                TodoFilter::All => true,
                TodoFilter::Active => !item.completed,
                TodoFilter::Done => item.completed,
            })
            .collect();

        let m = self.metrics;

        let header = WidgetNode::container(vec![
            WidgetNode::text("Ironside Todo List").with_style(Style {
                color: Some(FG_TITLE),
                font_size: Some(m.title_font_size),
                ..Style::empty()
            }),
            WidgetNode::text(format!("待办: {remaining}")).with_style(Style {
                color: Some(FG_COUNT),
                font_size: Some(m.font_size),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::SpaceBetween,
                cross_align: FlexAlign::Center,
                gap: m.gap,
            })),
            height: Some(m.row_height),
            ..Style::empty()
        });

        let input_bar = WidgetNode::container(vec![
            WidgetNode::component(TodoInput {
                state: self.state.clone(),
                metrics: m,
            })
            .with_style(Style {
                flex_grow: Some(1.0),
                ..Style::empty()
            }),
            WidgetNode::component(AddButton {
                state: self.state.clone(),
                metrics: m,
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: m.gap,
            })),
            height: Some(m.input_height),
            ..Style::empty()
        });

        let filter_bar = WidgetNode::container(vec![
            WidgetNode::component(FilterButton {
                label: "[全部 All]",
                target: TodoFilter::All,
                active: active_filter == TodoFilter::All,
                state: self.state.clone(),
                metrics: m,
            }),
            WidgetNode::component(FilterButton {
                label: "[未完成 Active]",
                target: TodoFilter::Active,
                active: active_filter == TodoFilter::Active,
                state: self.state.clone(),
                metrics: m,
            }),
            WidgetNode::component(FilterButton {
                label: "[已完成 Done]",
                target: TodoFilter::Done,
                active: active_filter == TodoFilter::Done,
                state: self.state.clone(),
                metrics: m,
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Start,
                gap: m.gap,
            })),
            height: Some(m.row_height),
            ..Style::empty()
        });

        let list_children: Vec<WidgetNode> = if visible_items.is_empty() {
            vec![WidgetNode::text("(暂无匹配待办)").with_style(Style {
                color: Some(FG_MUTED),
                font_size: Some(m.font_size),
                ..Style::empty()
            })]
        } else {
            visible_items
                .into_iter()
                .map(|item| {
                    let key = format!("todo-{}", item.id);
                    WidgetNode::keyed_component(
                        key,
                        TodoRow {
                            item,
                            state: self.state.clone(),
                            metrics: m,
                        },
                    )
                })
                .collect()
        };

        let list_panel = WidgetNode::container(list_children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: if m.corner_radius > 0.0 { 4.0 } else { 0.0 },
            })),
            flex_grow: Some(1.0),
            min_height: Some(m.input_height),
            padding: Some(Insets::all(m.padding)),
            overflow: Some(Overflow::Clip),
            background_color: Some(BG_PANEL),
            corner_radius: Some(m.corner_radius),
            border: Some(Border {
                width: 1.0,
                color: BORDER_NORMAL,
                style: BorderStyle::Solid,
            }),
            ..Style::empty()
        });

        let footer =
            WidgetNode::text("操作: 输入+Enter添加 | 点击勾选/[删]删除 | Tab切焦点 | Esc退出")
                .with_style(Style {
                    color: Some(FG_MUTED),
                    font_size: Some(m.font_size),
                    height: Some(m.row_height),
                    ..Style::empty()
                });

        WidgetNode::container(vec![header, input_bar, filter_bar, list_panel, footer]).with_style(
            Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    main_align: FlexAlign::Start,
                    cross_align: FlexAlign::Stretch,
                    gap: m.gap,
                })),
                padding: Some(Insets::all(m.padding)),
                overflow: Some(Overflow::Clip),
                background_color: Some(BG_APP),
                ..Style::empty()
            },
        )
    }
}

struct TodoInput {
    state: TodoState,
    metrics: TodoMetrics,
}

impl Component for TodoInput {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);

        let state = self.state.clone();
        ctx.on_event(move |event| match event {
            Event::Focus(focus) => {
                state.input_focused.set(focus.focused);
                EventPropagation::Stop
            }
            Event::Keyboard(kb) => {
                match &kb.key {
                    Key::Character(text)
                        if !kb.modifiers.ctrl && !kb.modifiers.alt && !kb.modifiers.meta =>
                    {
                        state.push_str(text);
                    }
                    Key::Backspace => state.pop_char(),
                    Key::Enter => state.submit_draft(),
                    _ => return EventPropagation::Continue,
                }
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let draft = self.state.draft.get();
        let focused = self.state.input_focused.get();
        let (display, fg) = if draft.is_empty() && !focused {
            ("> 输入待办后按 Enter 添加...".to_string(), FG_MUTED)
        } else if focused {
            (format!("> {draft}_"), FG_PRIMARY)
        } else {
            (format!("> {draft}"), FG_PRIMARY)
        };

        WidgetNode::container(vec![WidgetNode::text(display).with_style(Style {
            color: Some(fg),
            font_size: Some(self.metrics.font_size),
            ..Style::empty()
        })])
        .with_style(Style {
            padding: Some(Insets::all(self.metrics.padding)),
            overflow: Some(Overflow::Clip),
            background_color: Some(BG_PANEL),
            corner_radius: Some(self.metrics.corner_radius),
            border: Some(Border {
                width: 1.0,
                color: if focused {
                    BORDER_FOCUSED
                } else {
                    BORDER_NORMAL
                },
                style: BorderStyle::Solid,
            }),
            ..Style::empty()
        })
    }
}

struct AddButton {
    state: TodoState,
    metrics: TodoMetrics,
}

impl Component for AddButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);

        let state = self.state.clone();
        ctx.on_event(move |event| match event {
            Event::Pointer(_) => {
                state.submit_draft();
                EventPropagation::Stop
            }
            Event::Keyboard(kb) if kb.key == Key::Enter => {
                state.submit_draft();
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        WidgetNode::container(vec![WidgetNode::text("[+ 添加]").with_style(Style {
            color: Some(Color::white()),
            font_size: Some(self.metrics.font_size),
            ..Style::empty()
        })])
        .with_style(Style {
            width: Some(self.metrics.add_button_width),
            padding: Some(Insets::all(self.metrics.padding)),
            background_color: Some(BG_ADD_BUTTON),
            corner_radius: Some(self.metrics.corner_radius),
            ..Style::empty()
        })
    }
}

struct FilterButton {
    label: &'static str,
    target: TodoFilter,
    active: bool,
    state: TodoState,
    metrics: TodoMetrics,
}

impl Component for FilterButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);

        let state = self.state.clone();
        let target = self.target;
        ctx.on_event(move |event| match event {
            Event::Pointer(_) => {
                state.set_filter(target);
                EventPropagation::Stop
            }
            Event::Keyboard(kb) if kb.key == Key::Enter => {
                state.set_filter(target);
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let pad = if self.metrics.corner_radius > 0.0 {
            Some(Insets {
                top: 4.0,
                bottom: 4.0,
                left: 8.0,
                right: 8.0,
            })
        } else {
            None
        };

        WidgetNode::text(self.label).with_style(Style {
            padding: pad,
            font_size: Some(self.metrics.font_size),
            corner_radius: Some(self.metrics.corner_radius),
            background_color: Some(if self.active {
                BG_ACTIVE_FILTER
            } else {
                BG_INACTIVE_FILTER
            }),
            color: Some(if self.active {
                Color::white()
            } else {
                FG_PRIMARY
            }),
            ..Style::empty()
        })
    }
}

struct TodoRow {
    item: TodoItem,
    state: TodoState,
    metrics: TodoMetrics,
}

impl Component for TodoRow {
    fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
        WidgetNode::container(vec![
            WidgetNode::component(TodoToggleButton {
                item: self.item.clone(),
                state: self.state.clone(),
                metrics: self.metrics,
            })
            .with_style(Style {
                flex_grow: Some(1.0),
                ..Style::empty()
            }),
            WidgetNode::component(TodoDeleteButton {
                item_id: self.item.id,
                state: self.state.clone(),
                metrics: self.metrics,
            }),
        ])
        .with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::SpaceBetween,
                cross_align: FlexAlign::Center,
                gap: self.metrics.gap,
            })),
            height: Some(self.metrics.row_height),
            ..Style::empty()
        })
    }
}

struct TodoToggleButton {
    item: TodoItem,
    state: TodoState,
    metrics: TodoMetrics,
}

impl Component for TodoToggleButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);

        let state = self.state.clone();
        let item_id = self.item.id;
        ctx.on_event(move |event| match event {
            Event::Pointer(_) => {
                state.toggle(item_id);
                EventPropagation::Stop
            }
            Event::Keyboard(kb) if kb.key == Key::Enter => {
                state.toggle(item_id);
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let prefix = if self.item.completed { "[x]" } else { "[ ]" };
        let color = if self.item.completed {
            FG_DONE
        } else {
            FG_PRIMARY
        };

        WidgetNode::text(format!("{prefix} {}", self.item.title)).with_style(Style {
            color: Some(color),
            font_size: Some(self.metrics.font_size),
            ..Style::empty()
        })
    }
}

struct TodoDeleteButton {
    item_id: u64,
    state: TodoState,
    metrics: TodoMetrics,
}

impl Component for TodoDeleteButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);

        let state = self.state.clone();
        let item_id = self.item_id;
        ctx.on_event(move |event| match event {
            Event::Pointer(_) => {
                state.remove(item_id);
                EventPropagation::Stop
            }
            Event::Keyboard(kb) if kb.key == Key::Enter => {
                state.remove(item_id);
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        WidgetNode::text("[删]").with_style(Style {
            width: Some(self.metrics.delete_button_width),
            color: Some(FG_DELETE),
            font_size: Some(self.metrics.font_size),
            ..Style::empty()
        })
    }
}
