//! Sub-components for [`super::DataTable`]: sortable/resizable column header, column visibility
//! toggle item, and row context menu item.

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, PointerButton, PointerEventKind, WidgetNode,
    WidgetSemantics,
};
use ironside_core::geometry::Insets;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_core::style::{Color, CursorShape, Overflow, Style, TextOverflow};
use ironside_reactivity::Signal;

use super::state::{SortDirection, TableColumn, TableState};

const BG_HEADER: Color = Color::rgb(30, 41, 59);

pub(super) type ContextActionCallback = Rc<dyn Fn(String, String)>;

pub(super) struct ColumnHeaderCell {
    pub(super) column: TableColumn,
    pub(super) sort: Option<SortDirection>,
    pub(super) state: Signal<TableState>,
    pub(super) resizing: Signal<Option<(f32, f32)>>,
    pub(super) semantic_key: Option<SemanticKey>,
}

impl Component for ColumnHeaderCell {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let col_id = self.column.id.clone();
        let initial_w = self.column.width;
        let state_sig = self.state.clone();
        let resizing_sig = self.resizing.clone();

        ctx.on_event(move |event| {
            let Event::Pointer(p) = event else {
                return EventPropagation::Continue;
            };
            match p.kind {
                PointerEventKind::Down if p.button == PointerButton::Left => {
                    if p.position.0 >= (initial_w - 8.0).max(0.0) {
                        resizing_sig.set(Some((p.position.0, initial_w)));
                    } else {
                        let mut st = state_sig.get();
                        st.toggle_sort(&col_id);
                        state_sig.set(st);
                    }
                    EventPropagation::Stop
                }
                PointerEventKind::Move => {
                    if let Some((start_x, start_w)) = resizing_sig.get() {
                        let mut st = state_sig.get();
                        st.resize_column(&col_id, start_w + (p.position.0 - start_x));
                        state_sig.set(st);
                        EventPropagation::Stop
                    } else {
                        EventPropagation::Continue
                    }
                }
                PointerEventKind::Up | PointerEventKind::Cancel => {
                    if resizing_sig.get().is_some() {
                        resizing_sig.set(None);
                        EventPropagation::Stop
                    } else {
                        EventPropagation::Continue
                    }
                }
                _ => EventPropagation::Continue,
            }
        });

        let suffix = match self.sort {
            Some(SortDirection::Ascending) => " ^",
            Some(SortDirection::Descending) => " v",
            None => "",
        };
        let label = format!("{}{suffix}", self.column.title);

        let mut node =
            WidgetNode::container(vec![WidgetNode::text(label.clone()).with_style(Style {
                color: Some(Color::white()),
                text_overflow: Some(TextOverflow::Ellipsis),
                ..Style::empty()
            })])
            .with_style(Style {
                width: Some(self.column.width),
                padding: Some(Insets::new(4.0, 8.0, 4.0, 8.0)),
                background_color: Some(BG_HEADER),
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
        let state_sig = self.state.clone();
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
        let mark = if self.visible { "[x]" } else { "[ ]" };
        WidgetNode::container(vec![
            WidgetNode::text(format!("{mark} {}", self.title)).with_style(Style {
                color: Some(Color::white()),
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
        let state_sig = self.state.clone();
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
        WidgetNode::container(vec![WidgetNode::text(self.label.clone()).with_style(
            Style {
                color: Some(Color::white()),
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
