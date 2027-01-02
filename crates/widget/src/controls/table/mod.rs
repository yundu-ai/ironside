//! Virtualized [`DataTable`] built on [`super::VirtualList`] and [`OverlaySpec`] (issue 24).

mod parts;
pub mod pinned;
mod state;

pub use pinned::{
    ColumnPin, DualAxisTableWindow, PinnedColumnDef, PinnedVirtualTable, compute_dual_axis_window,
};
pub use state::{
    ColumnSortMode, ContextMenuItem, SortDirection, TableColumn, TableRowData, TableState,
};

use std::rc::Rc;

use ironside_core::component::{
    BuildContext, Component, Event, EventPropagation, Key, OverlaySpec, PointerButton,
    PointerEventKind, WidgetNode, WidgetSemantics,
};
use ironside_core::geometry::{Insets, Point};
use ironside_core::semantic::{SemanticKey, SemanticRole, SemanticState};
use ironside_core::style::{
    Border, BorderStyle, FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, Style,
    TextOverflow,
};
use ironside_reactivity::Signal;

use crate::theme::current_theme_tokens;

use crate::controls::data::virtual_list::{VirtualList, VirtualListSource};
use parts::{ColumnHeaderCell, ColumnToggleItem, ContextActionCallback, ContextMenuButton};

/// Virtualized data table mapped to `Table` / `ColumnHeader` / `Row` / `Cell`.
pub struct DataTable {
    rows: Rc<Vec<TableRowData>>,
    state: Signal<TableState>,
    scroll_y: Option<Signal<f32>>,
    row_height: f32,
    viewport_height: f32,
    context_menu_items: Vec<ContextMenuItem>,
    on_context_action: Option<ContextActionCallback>,
    semantic_key: Option<SemanticKey>,
}

impl DataTable {
    pub fn new(
        rows: Vec<TableRowData>,
        state: Signal<TableState>,
        row_height: f32,
        viewport_height: f32,
    ) -> Self {
        Self {
            rows: Rc::new(rows),
            state,
            scroll_y: None,
            row_height: row_height.max(20.0),
            viewport_height: viewport_height.max(40.0),
            context_menu_items: Vec::new(),
            on_context_action: None,
            semantic_key: None,
        }
    }

    pub fn scroll_y(mut self, scroll_y: Signal<f32>) -> Self {
        self.scroll_y = Some(scroll_y);
        self
    }

    pub fn context_menu_items(mut self, items: Vec<ContextMenuItem>) -> Self {
        self.context_menu_items = items;
        self
    }

    pub fn on_context_action(mut self, f: impl Fn(String, String) + 'static) -> Self {
        self.on_context_action = Some(Rc::new(f));
        self
    }

    pub fn semantic_key(mut self, key: SemanticKey) -> Self {
        self.semantic_key = Some(key);
        self
    }
}

struct TableRowWidget {
    row: TableRowData,
    sorted_index: usize,
    ordered_ids: Rc<Vec<String>>,
    visible_columns: Rc<Vec<(usize, TableColumn)>>,
    is_selected: bool,
    state: Signal<TableState>,
    semantic_key: Option<SemanticKey>,
}

impl Component for TableRowWidget {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        let row_id = self.row.id.clone();
        let idx = self.sorted_index;
        let ordered_ids = Rc::clone(&self.ordered_ids);
        let state_sig = self.state;

        ctx.on_event(move |event| {
            let Event::Pointer(p) = event else {
                return EventPropagation::Continue;
            };
            if p.kind != PointerEventKind::Down {
                return EventPropagation::Continue;
            }
            let mut st = state_sig.get();
            match p.button {
                PointerButton::Left => {
                    st.close_context_menu();
                    let multi = p.modifiers.ctrl || p.modifiers.meta;
                    st.select_row(&ordered_ids, idx, p.modifiers.shift, multi);
                    state_sig.set(st);
                    EventPropagation::Stop
                }
                PointerButton::Right => {
                    if !st.selected_rows.contains(&row_id) {
                        st.select_row(&ordered_ids, idx, false, false);
                    }
                    st.open_context_menu(row_id.clone(), Point::new(p.position.0, p.position.1));
                    state_sig.set(st);
                    EventPropagation::Stop
                }
                _ => EventPropagation::Continue,
            }
        });

        let tokens = current_theme_tokens();
        let text_color = if self.is_selected {
            tokens.text_on_accent
        } else {
            tokens.text_primary
        };
        let mut cells = Vec::with_capacity(self.visible_columns.len());
        for (col_idx, col) in self.visible_columns.iter() {
            let text = self.row.cells.get(*col_idx).cloned().unwrap_or_default();
            let mut cell_node =
                WidgetNode::container(vec![WidgetNode::text(text.clone()).with_style(Style {
                    color: Some(text_color),
                    text_overflow: Some(TextOverflow::Ellipsis),
                    ..Style::empty()
                })])
                .with_style(Style {
                    width: Some(col.width),
                    padding: Some(Insets::new(4.0, 8.0, 4.0, 8.0)),
                    overflow: Some(Overflow::Clip),
                    ..Style::default()
                });
            if let Some(row_key) = &self.semantic_key
                && let Ok(cell_key) =
                    SemanticKey::new(format!("{}/cell-{col_idx}", row_key.as_str()))
            {
                cell_node = cell_node
                    .semantics(WidgetSemantics::new(cell_key, SemanticRole::Cell).with_label(text));
            }
            cells.push(cell_node);
        }

        let bg = if self.is_selected {
            tokens.accent_primary
        } else if self.sorted_index % 2 == 0 {
            tokens.surface_canvas
        } else {
            tokens.surface_panel
        };
        let mut node = WidgetNode::container(cells).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Center,
                gap: 0.0,
            })),
            background_color: Some(bg),
            ..Style::default()
        });
        if let Some(key) = &self.semantic_key {
            let sem_state = SemanticState {
                selected: self.is_selected,
                ..SemanticState::default()
            };
            node = node.semantics(
                WidgetSemantics::new(key.clone(), SemanticRole::Row).with_state(sem_state),
            );
        }
        node
    }
}

struct TableVirtualSource {
    rows: Rc<Vec<TableRowData>>,
    sorted_indices: Vec<usize>,
    ordered_ids: Rc<Vec<String>>,
    visible_columns: Rc<Vec<(usize, TableColumn)>>,
    state: Signal<TableState>,
    base_key: Option<SemanticKey>,
}

impl VirtualListSource for TableVirtualSource {
    fn len(&self) -> usize {
        self.sorted_indices.len()
    }

    fn row_key(&self, index: usize) -> String {
        let orig = self.sorted_indices[index];
        format!("table-row-{}", self.rows[orig].id)
    }

    fn build_row(&self, index: usize, _ctx: &mut BuildContext) -> WidgetNode {
        let orig = self.sorted_indices[index];
        let row = self.rows[orig].clone();
        let is_selected = self.state.get().selected_rows.contains(&row.id);
        let row_key = self
            .base_key
            .as_ref()
            .and_then(|base| SemanticKey::new(format!("{}/row-{index}", base.as_str())).ok());
        WidgetNode::component(TableRowWidget {
            row,
            sorted_index: index,
            ordered_ids: Rc::clone(&self.ordered_ids),
            visible_columns: Rc::clone(&self.visible_columns),
            is_selected,
            state: self.state,
            semantic_key: row_key,
        })
    }
}

impl Component for DataTable {
    fn build(&self, ctx: &mut BuildContext) -> WidgetNode {
        ctx.set_focusable(true);

        let snapshot = self.state.get();
        let sorted_indices = snapshot.sorted_indices(&self.rows);
        let ordered_ids: Rc<Vec<String>> = Rc::new(
            sorted_indices
                .iter()
                .map(|&i| self.rows[i].id.clone())
                .collect(),
        );

        let scroll_y = self
            .scroll_y
            .unwrap_or_else(|| ctx.use_state("scroll_y", || Signal::new(0.0f32)));

        let ids_ev = Rc::clone(&ordered_ids);
        let state_ev = self.state;
        let scroll_y_ev = scroll_y;
        let row_h = self.row_height;
        let vp_h = self.viewport_height;
        ctx.on_event(move |event| match event {
            Event::Dismiss(_) => {
                let mut st = state_ev.get();
                if st.context_menu.is_some() || st.columns_popover_open {
                    st.close_context_menu();
                    st.columns_popover_open = false;
                    state_ev.set(st);
                    EventPropagation::Stop
                } else {
                    EventPropagation::Continue
                }
            }
            Event::Keyboard(k) => {
                let mut st = state_ev.get();
                match k.key {
                    Key::ArrowDown => st.move_focus(&ids_ev, 1, k.modifiers.shift),
                    Key::ArrowUp => st.move_focus(&ids_ev, -1, k.modifiers.shift),
                    _ => return EventPropagation::Continue,
                }
                if let Some(focused_idx) = st.focused_row {
                    let row_top = (focused_idx as f32) * row_h;
                    let row_bottom = row_top + row_h;
                    let cur_scroll = scroll_y_ev.get();
                    let next_scroll = if row_top < cur_scroll {
                        row_top
                    } else if row_bottom > cur_scroll + vp_h {
                        (row_bottom - vp_h).max(0.0)
                    } else {
                        cur_scroll
                    };
                    if (next_scroll - cur_scroll).abs() > 1e-4 {
                        scroll_y_ev.set(next_scroll);
                    }
                }
                state_ev.set(st);
                EventPropagation::Stop
            }
            _ => EventPropagation::Continue,
        });

        let visible_columns: Rc<Vec<(usize, TableColumn)>> = Rc::new(
            snapshot
                .columns
                .iter()
                .enumerate()
                .filter(|(_, c)| c.visible)
                .map(|(i, c)| (i, c.clone()))
                .collect(),
        );
        let total_width: f32 = visible_columns
            .iter()
            .map(|(_, c)| c.width)
            .sum::<f32>()
            .max(80.0);

        let tokens = current_theme_tokens();
        let mut header_cells = Vec::with_capacity(visible_columns.len());
        for (idx, (_, col)) in visible_columns.iter().enumerate() {
            let hdr_key = self
                .semantic_key
                .as_ref()
                .and_then(|base| SemanticKey::new(format!("{}/col-{idx}", base.as_str())).ok());
            header_cells.push(WidgetNode::keyed_component(
                format!("hdr-{}", col.id),
                ColumnHeaderCell {
                    column: col.clone(),
                    sort: snapshot.sort_for(&col.id),
                    state: self.state,
                    semantic_key: hdr_key,
                },
            ));
        }

        let header_row = WidgetNode::container(header_cells).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Center,
                gap: 0.0,
            })),
            background_color: Some(tokens.surface_control),
            border: Some(Border {
                width: 1.0,
                color: tokens.border_normal,
                style: BorderStyle::Solid,
            }),
            ..Style::default()
        });

        let source = Rc::new(TableVirtualSource {
            rows: Rc::clone(&self.rows),
            sorted_indices,
            ordered_ids,
            visible_columns,
            state: self.state,
            base_key: self.semantic_key.clone(),
        });

        let body = WidgetNode::component(
            VirtualList::new(source, self.row_height, self.viewport_height, scroll_y)
                .width(total_width),
        );

        let mut children = vec![header_row, body];

        if snapshot.columns_popover_open {
            let toggles = snapshot
                .columns
                .iter()
                .map(|c| {
                    WidgetNode::keyed_component(
                        format!("col-toggle-{}", c.id),
                        ColumnToggleItem {
                            col_id: c.id.clone(),
                            title: c.title.clone(),
                            visible: c.visible,
                            state: self.state,
                        },
                    )
                })
                .collect();
            let popover = WidgetNode::container(toggles).with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    gap: 2.0,
                    ..FlexLayout::default()
                })),
                background_color: Some(tokens.surface_popup),
                border: Some(Border {
                    width: 1.0,
                    color: tokens.border_normal,
                    style: BorderStyle::Solid,
                }),
                corner_radius: Some(6.0),
                ..Style::default()
            });
            children.push(WidgetNode::overlay(OverlaySpec::popover(), popover));
        }

        if let Some((row_id, anchor_pt)) = &snapshot.context_menu {
            let menu_rows = self
                .context_menu_items
                .iter()
                .map(|item| {
                    WidgetNode::keyed_component(
                        format!("ctx-{}", item.id),
                        ContextMenuButton {
                            action_id: item.id.clone(),
                            label: item.label.clone(),
                            row_id: row_id.clone(),
                            state: self.state,
                            on_action: self.on_context_action.clone(),
                        },
                    )
                })
                .collect();
            let menu = WidgetNode::container(menu_rows).with_style(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Column,
                    gap: 2.0,
                    ..FlexLayout::default()
                })),
                background_color: Some(tokens.surface_popup),
                border: Some(Border {
                    width: 1.0,
                    color: tokens.border_normal,
                    style: BorderStyle::Solid,
                }),
                corner_radius: Some(6.0),
                ..Style::default()
            });
            children.push(WidgetNode::overlay(OverlaySpec::menu(*anchor_pt), menu));
        }

        let mut node = WidgetNode::container(children).with_style(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 0.0,
            })),
            width: Some(total_width),
            ..Style::default()
        });
        if let Some(key) = &self.semantic_key {
            node = node.semantics(WidgetSemantics::new(key.clone(), SemanticRole::Table));
        }
        node
    }
}
