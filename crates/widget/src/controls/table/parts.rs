//! Sub-components for [`super::DataTable`]: sortable/resizable column header, column visibility
//! toggle item, and row context menu item.

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, PointerButton, PointerEventKind, WidgetNode,
    WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{CursorShape, Overflow, Style, TextOverflow};
use ironside_engine::runtime::{release_pointer_capture, request_pointer_capture};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

use super::state::{SortDirection, TableColumn, TableState};

pub(super) type ContextActionCallback = Rc<dyn Fn(String, String)>;

pub(super) struct ColumnHeaderCell {
    pub(super) column: TableColumn,
    pub(super) sort: Option<SortDirection>,
    pub(super) state: Signal<TableState>,
    pub(super) semantic_key: Option<SemanticKey>,
}

impl Component for ColumnHeaderCell {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let col_id = self.column.id.clone();
        let initial_w = self.column.width;
        let state_sig = self.state;
        let widget_id = ctx.widget_id();

        ctx.on_event(move |event| {
            let Event::Pointer(p) = event else {
                return EventPropagation::Continue;
            };
            match p.kind {
                PointerEventKind::Down if p.button == PointerButton::Left => {
                    let mut st = state_sig.get();
                    if p.local_position().0 >= (initial_w - 8.0).max(0.0) {
                        st.resizing_column = Some((col_id.clone(), p.position.0, initial_w));
                        request_pointer_capture(p.pointer_id, widget_id);
                    } else {
                        st.resizing_column = None;
                        st.toggle_sort(&col_id);
                    }
                    state_sig.set(st);
                    EventPropagation::Stop
                }
                PointerEventKind::Move => {
                    let mut st = state_sig.get();
                    if let Some((active_col, start_x, start_w)) = st.resizing_column.clone()
                        && active_col == col_id
                    {
                        st.resize_column(&col_id, start_w + (p.position.0 - start_x));
                        state_sig.set(st);
                        EventPropagation::Stop
                    } else {
                        EventPropagation::Continue
                    }
                }
                PointerEventKind::Up | PointerEventKind::Cancel => {
                    let mut st = state_sig.get();
                    if st.resizing_column.is_some() {
                        st.resizing_column = None;
                        release_pointer_capture(p.pointer_id);
                        state_sig.set(st);
                        EventPropagation::Stop
                    } else {
                        EventPropagation::Continue
                    }
                }
                _ => EventPropagation::Continue,
            }
        });

        let tokens = current_theme_tokens();
        let suffix = match self.sort {
            Some(SortDirection::Ascending) => " ▲",
            Some(SortDirection::Descending) => " ▼",
            None => "",
        };
        let label = format!("{}{suffix}", self.column.title);

        let mut node =
            WidgetNode::container(vec![WidgetNode::text(label.clone()).with_style(Style {
                color: Some(tokens.text_title),
                text_overflow: Some(TextOverflow::Ellipsis),
                ..Style::empty()
            })])
            .with_style(Style {
                width: Some(self.column.width),
                padding: Some(Insets::new(4.0, 8.0, 4.0, 8.0)),
                background_color: Some(tokens.surface_control),
                overflow: Some(Overflow::Clip),
                cursor: Some(CursorShape::Pointer),
                ..Style::default()
            });

        if let Some(key) = &self.semantic_key {
            let mut sem =
                WidgetSemantics::new(key.clone(), SemanticRole::ColumnHeader).with_label(label);
            if let Some(dir) = self.sort {
                sem = sem.with_value(dir.as_semantic_str());
            }
            node = node.semantics(sem);
        }
        node
    }
}

pub(super) struct ColumnToggleItem {
    pub(super) col_id: String,
    pub(super) title: String,
    pub(super) visible: bool,
    pub(super) state: Signal<TableState>,
}

impl Component for ColumnToggleItem {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let col_id = self.col_id.clone();
        let state_sig = self.state;
        ctx.on_event(move |event| {
            if let Event::Pointer(p) = event
                && p.kind == PointerEventKind::Down
                && p.button == PointerButton::Left
            {
                let mut st = state_sig.get();
                st.toggle_column_visible(&col_id);
                state_sig.set(st);
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });
        let tokens = current_theme_tokens();
        let mark = if self.visible { "☑" } else { "☐" };
        WidgetNode::container(vec![
            WidgetNode::text(format!("{mark} {}", self.title)).with_style(Style {
                color: Some(tokens.text_primary),
                ..Style::empty()
            }),
        ])
        .with_style(Style {
            padding: Some(Insets::new(4.0, 8.0, 4.0, 8.0)),
            cursor: Some(CursorShape::Pointer),
            ..Style::default()
        })
    }
}

pub(super) struct ContextMenuButton {
    pub(super) action_id: String,
    pub(super) label: String,
    pub(super) row_id: String,
    pub(super) state: Signal<TableState>,
    pub(super) on_action: Option<ContextActionCallback>,
}

impl Component for ContextMenuButton {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let action_id = self.action_id.clone();
        let row_id = self.row_id.clone();
        let state_sig = self.state;
        let on_action = self.on_action.clone();
        ctx.on_event(move |event| {
            if let Event::Pointer(p) = event
                && p.kind == PointerEventKind::Down
                && p.button == PointerButton::Left
            {
                let mut st = state_sig.get();
                st.close_context_menu();
                state_sig.set(st);
                if let Some(cb) = &on_action {
                    cb(action_id.clone(), row_id.clone());
                }
                EventPropagation::Stop
            } else {
                EventPropagation::Continue
            }
        });
        let tokens = current_theme_tokens();
        WidgetNode::container(vec![WidgetNode::text(self.label.clone()).with_style(
            Style {
                color: Some(tokens.text_primary),
                ..Style::empty()
            },
        )])
        .with_style(Style {
            padding: Some(Insets::new(4.0, 10.0, 4.0, 10.0)),
            cursor: Some(CursorShape::Pointer),
            ..Style::default()
        })
    }
}
