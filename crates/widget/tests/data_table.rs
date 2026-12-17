use std::cell::RefCell;
use std::rc::Rc;

use ironside_core::component::{Event, Key, KeyboardEvent, Modifiers};
use ironside_core::geometry::Point;
use ironside_core::semantic::{SemanticKey, SemanticRole};
use ironside_engine::runtime::{Runtime, project_widget_tree_to_semantic_tree};
use ironside_reactivity::Signal;
use ironside_widget::{
    ContextMenuItem, DataTable, SortDirection, TableColumn, TableRowData, TableState,
};

#[test]
fn data_table_handles_thousand_rows_sorting_multiselection_resize_visibility_and_context_menu() {
    let mut rows = Vec::with_capacity(1_000);
    for i in 0..1_000 {
        rows.push(TableRowData::new(
            format!("task-{i:04}"),
            vec![
                format!("file_{i:04}.iso"),
                format!("{} MB/s", (i * 7) % 100),
                format!("{}%", i % 101),
            ],
        ));
    }

    let columns = vec![
        TableColumn::new("name", "Name", 180.0),
        TableColumn::new("speed", "Speed", 90.0),
        TableColumn::new("progress", "Progress", 90.0),
    ];
    let state = Signal::new(TableState::new(columns));
    let invoked = Rc::new(RefCell::new(Vec::<(String, String)>::new()));
    let invoked_cb = Rc::clone(&invoked);

    let mut rt = Runtime::new();
    let table_root = rt.mount(
        DataTable::new(rows.clone(), state.clone(), 28.0, 280.0)
            .context_menu_items(vec![
                ContextMenuItem::new("pause", "Pause"),
                ContextMenuItem::new("remove", "Remove"),
            ])
            .on_context_action(move |action, row_id| {
                invoked_cb.borrow_mut().push((action, row_id));
            })
            .semantic_key(SemanticKey::new("tasks/table").unwrap()),
    );

    // 1. Virtualized: 1,000 rows mount only O(visible) widgets.
    let tree = rt.widget_tree().unwrap();
    assert!(
        tree.len() < 160,
        "expected virtualized table tree, got {} widgets",
        tree.len()
    );

    // 2. Semantic projection exposes Table / ColumnHeader / Row / Cell.
    let sem = project_widget_tree_to_semantic_tree(tree, SemanticKey::new("root").unwrap(), "root")
        .unwrap();
    assert_eq!(
        sem.get_by_key(&SemanticKey::new("tasks/table").unwrap())
            .unwrap()
            .role,
        SemanticRole::Table
    );
    assert_eq!(
        sem.get_by_key(&SemanticKey::new("tasks/table/col-0").unwrap())
            .unwrap()
            .role,
        SemanticRole::ColumnHeader
    );

    // 3. Sorting cycles None -> Ascending -> Descending -> None.
    let mut st = state.get();
    st.toggle_sort("name");
    assert_eq!(st.sort_for("name"), Some(SortDirection::Ascending));
    let asc = st.sorted_indices(&rows);
    assert_eq!(rows[asc[0]].id, "task-0000");

    st.toggle_sort("name");
    assert_eq!(st.sort_for("name"), Some(SortDirection::Descending));
    let desc = st.sorted_indices(&rows);
    assert_eq!(rows[desc[0]].id, "task-0999");

    // 4. Column visibility & column width resizing with min_width clamp.
    st.toggle_column_visible("speed");
    assert!(!st.columns[1].visible);
    st.resize_column("name", 260.0);
    assert!((st.columns[0].width - 260.0).abs() < 1e-4);
    st.resize_column("name", 5.0);
    assert!((st.columns[0].width - 40.0).abs() < 1e-4);

    // 5. Single, Shift-range, and Ctrl/Cmd multi-selection.
    let ordered: Vec<String> = desc.iter().map(|&i| rows[i].id.clone()).collect();
    st.select_row(&ordered, 1, false, false);
    assert_eq!(st.selected_rows.len(), 1);
    st.select_row(&ordered, 4, true, false);
    assert_eq!(st.selected_rows.len(), 4);
    st.select_row(&ordered, 10, false, true);
    assert_eq!(st.selected_rows.len(), 5);

    // 6. Context menu opens as overlay anchored at pointer position and dismisses on Escape.
    st.open_context_menu("task-0999", Point::new(80.0, 60.0));
    state.set(st);
    rt.update();
    assert_eq!(rt.overlay_stack().len(), 1);

    rt.dispatch_keyboard(Key::Escape, Modifiers::default())
        .unwrap();
    rt.update();
    assert!(rt.overlay_stack().is_empty());
    assert!(state.get().context_menu.is_none());

    // 7. Keyboard navigation moves focused row.
    let prev_focus = state.get().focused_row;
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: table_root,
        key: Key::ArrowDown,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.update();
    assert_eq!(state.get().focused_row, prev_focus.map(|i| i + 1));
    assert!(invoked.borrow().is_empty());
}
