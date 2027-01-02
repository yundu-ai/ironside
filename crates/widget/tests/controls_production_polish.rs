use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use ironside_core::component::{
    BuildContext, Component, Event, Key, KeyboardEvent, Modifiers, PointerButton, PointerEvent,
    PointerEventKind, WidgetNode,
};
use ironside_core::geometry::Size;
use ironside_core::semantic::SemanticKey;
use ironside_core::style::{Color, Overflow, Style};
use ironside_core::text::TextEditor;
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer};
use ironside_engine::runtime::Runtime;
use ironside_reactivity::Signal;
use ironside_widget::controls::{
    Button, ComboBox, DataTable, DropdownMenu, MenuItem, SelectOption, TableColumn, TableRowData,
    TableState, ToastHost, ToastItem, ToastQueue, Tone,
};

fn find_by_key(rt: &Runtime, key: &str) -> ironside_core::types::WidgetId {
    let tree = rt.widget_tree().unwrap();
    let mut stack = vec![tree.root_id()];
    while let Some(id) = stack.pop() {
        if let Some(w) = tree.get(id) {
            if w.semantics().is_some_and(|s| s.key.as_str() == key) {
                return id;
            }
            stack.extend_from_slice(w.children());
        }
    }
    panic!("missing semantic key {key}");
}

#[test]
fn toast_host_renders_as_non_blocking_overlay_and_auto_dismisses_by_ttl() {
    let queue = ToastQueue::new();
    queue.push(ToastItem::new("t1", "Saved", Tone::Success).ttl_ms(500));

    let mut rt = Runtime::new();
    let _root = rt.mount(ToastHost::new(queue.clone()));
    assert_eq!(rt.overlay_stack().len(), 1);
    assert_eq!(queue.len(), 1);

    rt.advance_time(Duration::from_millis(250));
    rt.update();
    assert_eq!(queue.len(), 1);

    rt.advance_time(Duration::from_millis(550));
    rt.update();
    assert_eq!(queue.len(), 0);
    assert!(rt.overlay_stack().is_empty());
}

#[test]
fn data_table_numeric_sort_pointer_capture_resize_and_keyboard_scroll_follow() {
    let cols = vec![
        TableColumn::new("score", "Score", 100.0).numeric(),
        TableColumn::new("name", "Name", 120.0),
    ];
    let rows: Vec<TableRowData> = vec![
        TableRowData::new("r1", vec!["10".into(), "Ten".into()]),
        TableRowData::new("r2", vec!["2".into(), "Two".into()]),
        TableRowData::new("r3", vec!["30".into(), "Thirty".into()]),
        TableRowData::new("r4", vec!["4".into(), "Four".into()]),
        TableRowData::new("r5", vec!["100".into(), "Hundred".into()]),
    ];

    let state = Signal::new(TableState::new(cols));
    let scroll_y = Signal::new(0.0f32);

    // Verify numeric sorting orders "2" < "4" < "10" < "30" < "100".
    state.update(|st| st.toggle_sort("score"));
    let sorted: Vec<String> = state
        .get()
        .sorted_indices(&rows)
        .into_iter()
        .map(|i| rows[i].cells[0].clone())
        .collect();
    assert_eq!(sorted, vec!["2", "4", "10", "30", "100"]);

    let mut rt = Runtime::new();
    let root = rt.mount(
        DataTable::new(rows, state, 30.0, 60.0)
            .scroll_y(scroll_y)
            .semantic_key(SemanticKey::new("tbl").unwrap()),
    );
    let mut layout = LayoutTree::new();
    let measurer = MonospaceTextMeasurer::default();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Constraints::tight(Size::new(400.0, 300.0)), &measurer);

    // Drag column resize edge (x = 98.0 inside 100px header), then move pointer far outside header (x = 260, y = 250).
    let hdr_id = find_by_key(&rt, "tbl/col-0");
    let hdr_rect = layout.geometry(hdr_id).unwrap().rect;
    let start_x = hdr_rect.x + hdr_rect.width - 2.0;
    let start_y = hdr_rect.y + 8.0;

    rt.dispatch_pointer_with_layout(
        &layout,
        Some(hdr_id),
        PointerEvent::down(hdr_id, (start_x, start_y), PointerButton::Left),
    )
    .unwrap();
    rt.dispatch_pointer_with_layout(
        &layout,
        Some(root),
        PointerEvent {
            widget_id: root,
            kind: PointerEventKind::Move,
            position: (start_x + 60.0, start_y + 200.0),
            local_position: None,
            button: PointerButton::Left,
            modifiers: Modifiers::default(),
            pointer_id: 0,
            pointer_type: ironside_core::component::PointerType::Mouse,
            click_count: 1,
        },
    )
    .unwrap();
    assert!((state.get().columns[0].width - 160.0).abs() < 1.0);

    // Keyboard ArrowDown past viewport height (60px = 2 rows) scrolls scroll_y to keep focused row visible.
    for _ in 0..4 {
        rt.dispatch_event(Event::Keyboard(KeyboardEvent {
            widget_id: root,
            key: Key::ArrowDown,
            modifiers: Modifiers::default(),
        }))
        .unwrap();
    }
    assert!(
        scroll_y.get() > 0.0,
        "keyboard focus movement should scroll table viewport to follow focused row"
    );
}

#[test]
fn combobox_applies_max_height_scroll_and_empty_state() {
    let selected = Signal::new(String::new());
    let query = Signal::new(TextEditor::with_text("zzz_no_match"));
    let open = Signal::new(true);

    let mut rt = Runtime::new();
    let _root = rt.mount(
        ComboBox::new(vec![SelectOption::new("a", "Alpha")], selected)
            .query_signal(query)
            .open_signal(open)
            .max_height(150.0)
            .empty_text("Nothing found"),
    );

    // Overlay should still appear with empty-state text and max_height + Overflow::Auto.
    assert_eq!(rt.overlay_stack().len(), 1);
    let tree = rt.widget_tree().unwrap();
    let overlay_id = rt.overlay_stack()[0].widget_id;
    let popup_id = tree.get(overlay_id).unwrap().children()[0];
    let popup_style = tree.get(popup_id).unwrap().style().unwrap();
    assert_eq!(popup_style.max_height, Some(150.0));
    assert_eq!(popup_style.overflow_y, Some(Overflow::Auto));
}

#[test]
fn dropdown_menu_skips_disabled_items_and_updates_highlight_on_hover() {
    let open = Signal::new(true);
    let chosen: Rc<RefCell<Vec<String>>> = Rc::new(RefCell::new(Vec::new()));
    let chosen_cb = Rc::clone(&chosen);

    let mut rt = Runtime::new();
    let root = rt.mount(
        DropdownMenu::new(
            open,
            vec![
                MenuItem::new("first", "First"),
                MenuItem::new("disabled", "Disabled").disabled(true),
                MenuItem::new("third", "Third"),
            ],
        )
        .on_select(move |id| chosen_cb.borrow_mut().push(id))
        .semantic_key(SemanticKey::new("menu").unwrap()),
    );

    // ArrowDown from 0 skips disabled index 1 and lands on index 2 ("third").
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: root,
        key: Key::ArrowDown,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.update();
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: root,
        key: Key::Enter,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    assert_eq!(*chosen.borrow(), vec!["third".to_string()]);

    // Re-open and hover item 0 ("first"), then press Enter.
    open.set(true);
    rt.update();
    let first_item_id = find_by_key(&rt, "menu/item-0");
    rt.dispatch_event(Event::Pointer(PointerEvent {
        widget_id: first_item_id,
        kind: PointerEventKind::Enter,
        position: (0.0, 0.0),
        local_position: Some((0.0, 0.0)),
        button: PointerButton::Left,
        modifiers: Modifiers::default(),
        pointer_id: 1,
        pointer_type: ironside_core::component::PointerType::Mouse,
        click_count: 0,
    }))
    .unwrap();
    rt.update();
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: root,
        key: Key::Enter,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    assert_eq!(
        *chosen.borrow(),
        vec!["third".to_string(), "first".to_string()]
    );
}

#[test]
fn button_respects_custom_text_color_override() {
    struct Page;
    impl Component for Page {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::component(
                Button::new("Custom")
                    .style(Style::empty().color(Color::rgb(12, 34, 56)))
                    .semantic_key(SemanticKey::new("btn").unwrap()),
            )
        }
    }

    let mut rt = Runtime::new();
    let _ = rt.mount(Page);
    let btn_id = find_by_key(&rt, "btn");
    let tree = rt.widget_tree().unwrap();
    let label_id = tree.get(btn_id).unwrap().children()[0];
    let label_color = tree.get(label_id).unwrap().style().and_then(|s| s.color);
    assert_eq!(label_color, Some(Color::rgb(12, 34, 56)));
}
