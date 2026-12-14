use ironside_core::component::{BuildContext, Component, Event, EventPropagation, Key, WidgetNode};
use ironside_core::geometry::Insets;
use ironside_core::style::{
    Border, BorderStyle, Color, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style,
};

use super::state::{TodoFilter, TodoItem, TodoMetrics, TodoState};
use super::{
    BG_ACTIVE_FILTER, BG_ADD_BUTTON, BG_INACTIVE_FILTER, BG_PANEL, BORDER_FOCUSED, BORDER_NORMAL,
    FG_DELETE, FG_DONE, FG_MUTED, FG_PRIMARY,
};

pub(super) struct TodoInput {
    pub(super) state: TodoState,
    pub(super) metrics: TodoMetrics,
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

pub(super) struct AddButton {
    pub(super) state: TodoState,
    pub(super) metrics: TodoMetrics,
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

pub(super) struct FilterButton {
    pub(super) label: &'static str,
    pub(super) target: TodoFilter,
    pub(super) active: bool,
    pub(super) state: TodoState,
    pub(super) metrics: TodoMetrics,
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

pub(super) struct TodoRow {
    pub(super) item: TodoItem,
    pub(super) state: TodoState,
    pub(super) metrics: TodoMetrics,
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

pub(super) struct TodoToggleButton {
    pub(super) item: TodoItem,
    pub(super) state: TodoState,
    pub(super) metrics: TodoMetrics,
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

pub(super) struct TodoDeleteButton {
    item_id: u64,
    pub(super) state: TodoState,
    pub(super) metrics: TodoMetrics,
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
