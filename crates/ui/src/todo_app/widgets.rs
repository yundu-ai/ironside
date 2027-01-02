use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, ImeEventKind, Key, PointerEventKind,
    WidgetNode,
};
use ironside_core::geometry::Insets;
use ironside_core::rich_text::TextSpan;
use ironside_core::style::{
    Border, BorderStyle, CaretShape, Color, FlexAlign, FlexDirection, FlexLayout, FontWeight,
    LayoutMode, Overflow, StateStyle, Style, TextModifiers,
};

use super::state::{TodoFilter, TodoItem, TodoMetrics, TodoState};
use super::{
    BG_ACTIVE_FILTER, BG_ADD_BUTTON, BG_INACTIVE_FILTER, BG_PANEL, BORDER_FOCUSED, BORDER_NORMAL,
    FG_DELETE, FG_DONE, FG_MUTED, FG_PRIMARY,
};

fn bind_activate(ctx: &mut BuildContext, f: impl Fn() + 'static) {
    ctx.set_focusable(true);
    ctx.on_event(move |event| match event {
        Event::Pointer(p) if p.kind == PointerEventKind::Down => {
            f();
            EventPropagation::Stop
        }
        Event::Keyboard(kb) if matches!(kb.key, Key::Enter | Key::Space) => {
            f();
            EventPropagation::Stop
        }
        _ => EventPropagation::Continue,
    });
}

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
            Event::Ime(ime) => {
                if let ImeEventKind::Commit(text) = &ime.kind {
                    state.push_str(text);
                }
                EventPropagation::Stop
            }
            Event::Keyboard(kb) => {
                let ctrl_or_meta = kb.modifiers.ctrl || kb.modifiers.meta;
                match &kb.key {
                    Key::Character(text) if !ctrl_or_meta && !kb.modifiers.alt => {
                        state.push_str(text);
                    }
                    Key::Space if !ctrl_or_meta && !kb.modifiers.alt => state.push_str(" "),
                    Key::Backspace => state.edit_draft(|ed| {
                        if kb.modifiers.alt || kb.modifiers.ctrl {
                            ed.delete_word_backward();
                        } else {
                            ed.delete_backward();
                        }
                    }),
                    Key::Delete => state.edit_draft(|ed| ed.delete_forward()),
                    Key::ArrowLeft => state.edit_draft(|ed| {
                        if kb.modifiers.alt || kb.modifiers.ctrl {
                            ed.move_word_left(kb.modifiers.shift);
                        } else {
                            ed.move_left(kb.modifiers.shift);
                        }
                    }),
                    Key::ArrowRight => state.edit_draft(|ed| {
                        if kb.modifiers.alt || kb.modifiers.ctrl {
                            ed.move_word_right(kb.modifiers.shift);
                        } else {
                            ed.move_right(kb.modifiers.shift);
                        }
                    }),
                    Key::Home => state.edit_draft(|ed| ed.move_line_start(kb.modifiers.shift)),
                    Key::End => state.edit_draft(|ed| ed.move_line_end(kb.modifiers.shift)),
                    Key::Character(ch) if kb.modifiers.ctrl && ch.eq_ignore_ascii_case("a") => {
                        state.edit_draft(|ed| ed.move_line_start(false));
                    }
                    Key::Character(ch) if kb.modifiers.ctrl && ch.eq_ignore_ascii_case("e") => {
                        state.edit_draft(|ed| ed.move_line_end(false));
                    }
                    Key::Character(ch) if kb.modifiers.ctrl && ch.eq_ignore_ascii_case("u") => {
                        state.clear_draft();
                    }
                    Key::Escape => {
                        if !state.draft.get().is_empty() {
                            state.clear_draft();
                            return EventPropagation::Stop;
                        }
                        return EventPropagation::Continue;
                    }
                    Key::Enter => state.submit_draft(),
                    _ => return EventPropagation::Continue,
                }
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let editor = self.state.editor.get();
        let focused = self.state.input_focused.get() || ctx.is_focused();
        let is_terminal = self.metrics.is_terminal();
        let font_size = self.metrics.font_size;
        let prompt = WidgetNode::text("❯ ").with_style(Style {
            color: Some(if focused { BORDER_FOCUSED } else { FG_MUTED }),
            font_size: Some(font_size),
            font_weight: focused.then_some(FontWeight::Bold),
            ..Style::empty()
        });

        let mut row = vec![prompt];
        if editor.text.is_empty() && !focused {
            row.push(
                WidgetNode::text("输入待办后按 Enter 添加...").with_style(Style {
                    color: Some(FG_MUTED),
                    font_size: Some(font_size),
                    text_modifiers: Some(TextModifiers::DIM),
                    ..Style::empty()
                }),
            );
        } else if focused {
            let mut cursor = editor.cursor_position.min(editor.text.len());
            while !editor.text.is_char_boundary(cursor) {
                cursor -= 1;
            }
            let (before, after) = editor.text.split_at(cursor);
            if !before.is_empty() {
                row.push(WidgetNode::text(before).with_style(Style {
                    color: Some(FG_PRIMARY),
                    font_size: Some(font_size),
                    ..Style::empty()
                }));
            }
            row.push(WidgetNode::container(vec![]).with_style(Style {
                width: Some(if is_terminal { 0.0 } else { 1.0 }),
                height: Some(if is_terminal { 1.0 } else { font_size }),
                caret_shape: Some(CaretShape::Bar),
                background_color: (!is_terminal).then_some(BORDER_FOCUSED),
                ..Style::empty()
            }));
            if !after.is_empty() {
                row.push(WidgetNode::text(after).with_style(Style {
                    color: Some(FG_PRIMARY),
                    font_size: Some(font_size),
                    ..Style::empty()
                }));
            } else if editor.text.is_empty() {
                row.push(
                    WidgetNode::text("输入待办后按 Enter 添加...").with_style(Style {
                        color: Some(FG_MUTED),
                        font_size: Some(font_size),
                        text_modifiers: Some(TextModifiers::DIM),
                        ..Style::empty()
                    }),
                );
            }
        } else {
            row.push(WidgetNode::text(editor.text).with_style(Style {
                color: Some(FG_PRIMARY),
                font_size: Some(font_size),
                ..Style::empty()
            }));
        }

        WidgetNode::container(vec![WidgetNode::container(row).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Center,
                gap: 0.0,
            })),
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
                style: if is_terminal {
                    BorderStyle::Rounded
                } else {
                    BorderStyle::Solid
                },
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
        let state = self.state.clone();
        bind_activate(ctx, move || state.submit_draft());

        WidgetNode::container(vec![WidgetNode::text("[+ 添加]").with_style(Style {
            color: Some(Color::white()),
            font_size: Some(self.metrics.font_size),
            font_weight: Some(FontWeight::Bold),
            ..Style::empty()
        })])
        .with_style(Style {
            width: Some(self.metrics.add_button_width),
            padding: Some(Insets::all(self.metrics.padding)),
            background_color: Some(BG_ADD_BUTTON),
            corner_radius: Some(self.metrics.corner_radius),
            states: Some(Box::new(StateStyle {
                focused: Style {
                    background_color: Some(BORDER_FOCUSED),
                    ..Style::empty()
                },
                ..StateStyle::default()
            })),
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
        let state = self.state.clone();
        let target = self.target;
        bind_activate(ctx, move || state.set_filter(target));

        let pad = (!self.metrics.is_terminal()).then_some(Insets {
            top: 4.0,
            bottom: 4.0,
            left: 8.0,
            right: 8.0,
        });
        WidgetNode::text(self.label).with_style(Style {
            padding: pad,
            font_size: Some(self.metrics.font_size),
            font_weight: self.active.then_some(FontWeight::Bold),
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
            states: Some(Box::new(StateStyle {
                focused: Style {
                    text_modifiers: Some(TextModifiers::UNDERLINE.union(TextModifiers::BOLD)),
                    ..Style::empty()
                },
                ..StateStyle::default()
            })),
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
        let state = self.state.clone();
        let item_id = self.item.id;
        bind_activate(ctx, move || state.toggle(item_id));

        let style = Style {
            color: Some(if self.item.completed {
                FG_DONE
            } else {
                FG_PRIMARY
            }),
            font_size: Some(self.metrics.font_size),
            text_modifiers: self
                .item
                .completed
                .then_some(TextModifiers::STRIKETHROUGH.union(TextModifiers::DIM)),
            states: Some(Box::new(StateStyle {
                focused: Style {
                    background_color: Some(Color::rgb(36, 46, 66)),
                    text_modifiers: Some(TextModifiers::BOLD),
                    ..Style::empty()
                },
                ..StateStyle::default()
            })),
            ..Style::empty()
        };

        if self.metrics.is_terminal() {
            let spans = if self.item.completed {
                vec![
                    TextSpan::plain("[x] ").bold().color(FG_DONE),
                    TextSpan::plain(&self.item.title)
                        .color(FG_DONE)
                        .strikethrough()
                        .dim(),
                ]
            } else {
                vec![
                    TextSpan::plain("[ ] ").color(FG_MUTED),
                    TextSpan::plain(&self.item.title).color(FG_PRIMARY),
                ]
            };
            WidgetNode::rich_text(spans).with_style(style)
        } else {
            let prefix = if self.item.completed { "[x]" } else { "[ ]" };
            WidgetNode::text(format!("{prefix} {}", self.item.title)).with_style(style)
        }
    }
}

pub(super) struct TodoDeleteButton {
    item_id: u64,
    pub(super) state: TodoState,
    pub(super) metrics: TodoMetrics,
}

impl Component for TodoDeleteButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let state = self.state.clone();
        let item_id = self.item_id;
        bind_activate(ctx, move || state.remove(item_id));

        WidgetNode::text("[删]").with_style(Style {
            width: Some(self.metrics.delete_button_width),
            color: Some(FG_DELETE),
            font_size: Some(self.metrics.font_size),
            states: Some(Box::new(StateStyle {
                focused: Style {
                    text_modifiers: Some(TextModifiers::REVERSE.union(TextModifiers::BOLD)),
                    ..Style::empty()
                },
                ..StateStyle::default()
            })),
            ..Style::empty()
        })
    }
}
