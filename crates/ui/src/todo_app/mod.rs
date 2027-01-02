//! Platform-independent shared Todo List example component and `AgentKernel` app.

mod kernel_app;
mod state;
mod widgets;

pub use kernel_app::{TodoKernelApp, todo_default_kernel_config};
pub use state::{TodoFilter, TodoItem, TodoMetrics, TodoState};

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::semantic::SemanticKey;
use ironside_core::style::{
    Border, BorderStyle, Color, FlexAlign, FlexDirection, FlexLayout, FontWeight, LayoutMode,
    Overflow, Style, TextModifiers,
};
use ironside_widget::semantic_surface::ViewOverrideRegistry;

use widgets::{AddButton, FilterButton, TodoInput, TodoRow};

/// `SemanticKey` view overrides for the Todo app, decoupled from the headless `TodoKernelApp`.
pub fn todo_view_overrides() -> ViewOverrideRegistry {
    let mut registry = ViewOverrideRegistry::new();
    registry.register(
        SemanticKey::new("todo/header/title").expect("valid static key"),
        |node, ctx| {
            let m = ctx.metrics();
            let tokens = ironside_widget::current_theme_tokens();
            WidgetNode::text(format!(
                "Ironside Agent Todo · {}",
                node.label.as_deref().unwrap_or("Todo")
            ))
            .with_style(Style {
                color: Some(tokens.text_title),
                font_size: Some(if m.row_height >= 40.0 {
                    18.0
                } else {
                    m.title_font_size
                }),
                font_weight: Some(FontWeight::Bold),
                height: Some(m.row_height),
                ..Style::empty()
            })
        },
    );
    registry
}

pub struct TodoApp {
    state: TodoState,
    metrics: TodoMetrics,
}

impl TodoApp {
    /// Creates an empty Todo app defaulting to [`TodoMetrics::terminal`].
    pub fn new() -> Self {
        Self {
            state: TodoState::new(),
            metrics: TodoMetrics::terminal(),
        }
    }

    /// Creates a Todo app seeded with sample items, defaulting to [`TodoMetrics::terminal`].
    pub fn with_sample_items() -> Self {
        Self {
            state: TodoState::with_sample_items(),
            metrics: TodoMetrics::terminal(),
        }
    }

    pub fn with_state(state: TodoState) -> Self {
        Self {
            state,
            metrics: TodoMetrics::terminal(),
        }
    }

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
                font_weight: Some(FontWeight::Bold),
                ..Style::empty()
            }),
            WidgetNode::text(format!("待办: {remaining}")).with_style(Style {
                color: Some(FG_COUNT),
                font_size: Some(m.font_size),
                font_weight: Some(FontWeight::Bold),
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
                style: if m.is_terminal() {
                    BorderStyle::Rounded
                } else {
                    BorderStyle::Solid
                },
            }),
            ..Style::empty()
        });

        let footer =
            WidgetNode::text("操作: 输入+Enter添加 | Space/点击勾选 | Tab切焦点 | Esc清草稿/退出")
                .with_style(Style {
                    color: Some(FG_MUTED),
                    font_size: Some(m.font_size),
                    text_modifiers: Some(TextModifiers::DIM),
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
