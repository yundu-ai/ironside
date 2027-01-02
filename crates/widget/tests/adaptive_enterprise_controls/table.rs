use ironside_core::component::{Event, Key, KeyboardEvent, Modifiers, ScrollDelta, WheelEvent};
use ironside_core::scene::DrawCall;
use ironside_engine::layout::{Constraints, LayoutTree, MonospaceTextMeasurer, SceneBuilder};
use ironside_engine::runtime::Runtime;
use ironside_reactivity::signal;
use ironside_widget::{
    ColumnPin, PinnedColumnDef, PinnedVirtualTable, SelectionMode, SelectionModel,
    compute_dual_axis_window,
};

use crate::all_widget_ids;

#[test]
fn selection_model_multiselect_reorder_and_pinned_dual_axis_virtual_table() {
    let mut sel = SelectionModel::new(SelectionMode::Multi);
    sel.select_single(1);
    sel.extend_range(4);
    assert_eq!(sel.len(), 4);
    sel.toggle_disjoint(2);
    assert!(!sel.is_selected(2));
    // Focus moved to 2 on toggle_disjoint(2); Shift+Down extends to 3.
    sel.move_focus(1, 10, true);
    assert!(sel.is_selected(3));

    // Drag reorder remaps selected indices alongside moved data rows.
    let mut items: Vec<&str> = vec!["a", "b", "c", "d", "e", "f"];
    sel.select_single(1); // "b"
    assert!(sel.drag_reorder(&mut items, 1, 4));
    assert_eq!(items[4], "b");
    assert!(sel.is_selected(4));

    sel.select_all(items.len());
    assert_eq!(sel.len(), items.len());

    // Pinned left + right columns with 100 center columns and 10,000 rows: dual-axis windowing
    // mounts only visible center columns and visible rows.
    let mut cols = vec![PinnedColumnDef::new("id", "ID", 80.0).pin(ColumnPin::Left)];
    for i in 0..100 {
        cols.push(PinnedColumnDef::new(
            format!("c{i}"),
            format!("Col {i}"),
            100.0,
        ));
    }
    cols.push(PinnedColumnDef::new("act", "Action", 90.0).pin(ColumnPin::Right));

    let win = compute_dual_axis_window(&cols, 10_000, 30.0, 600.0, 300.0, 2500.0, 6000.0, 2, 1);
    assert_eq!(win.left_pinned, vec![0]);
    assert_eq!(win.right_pinned, vec![101]);
    assert!(
        win.visible_center.len() <= 8,
        "center columns must virtualize horizontally"
    );
    assert!(
        win.visible_rows.len() <= 16,
        "rows must virtualize vertically"
    );

    // Mount PinnedVirtualTable and verify total node count stays tiny for 10,000 x 102 cells.
    let mut rt = Runtime::new();
    rt.mount(PinnedVirtualTable::new(
        cols,
        10_000,
        30.0,
        600.0,
        300.0,
        signal(2500.0),
        signal(6000.0),
        signal(sel),
        |r, c| format!("{r}:{c}"),
    ));
    assert!(
        rt.widget_tree().unwrap().len() < 500,
        "dual-axis virtualized table should mount only visible cells"
    );
}

#[test]
fn pinned_virtual_table_scrolls_dual_axis_with_wheel_and_keys_and_renders_spacers() {
    let mut cols = vec![PinnedColumnDef::new("id", "ID", 80.0).pin(ColumnPin::Left)];
    for i in 0..98 {
        cols.push(PinnedColumnDef::new(
            format!("c{i}"),
            format!("Col {i}"),
            100.0,
        ));
    }
    cols.push(PinnedColumnDef::new("act", "Action", 90.0).pin(ColumnPin::Right));

    let scroll_x = signal(0.0f32);
    let scroll_y = signal(0.0f32);
    let selection = signal(SelectionModel::new(SelectionMode::Multi));

    let mut rt = Runtime::new();
    let root = rt.mount(PinnedVirtualTable::new(
        cols.clone(),
        500,
        30.0,
        600.0,
        300.0,
        scroll_x,
        scroll_y,
        selection,
        |r, c| format!("R{r}C{c}"),
    ));

    // Initial window starts at row 0 and first center columns.
    let init_dbg = format!("{:?}", rt.widget_tree().unwrap());
    assert!(init_dbg.contains("R0C0"));
    assert!(init_dbg.contains("R0C1"));
    assert!(!init_dbg.contains("R100C0"));

    // Vertical wheel scroll shifts scroll_y and visible row window.
    rt.dispatch_event(Event::Wheel(WheelEvent {
        widget_id: root,
        delta: ScrollDelta::Pixels(0.0, 3000.0),
        position: (120.0, 120.0),
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.update();
    assert!((scroll_y.get() - 3000.0).abs() < 1e-3);

    // Horizontal wheel scroll + Shift+vertical wheel both drive scroll_x.
    rt.dispatch_event(Event::Wheel(WheelEvent {
        widget_id: root,
        delta: ScrollDelta::Pixels(1500.0, 0.0),
        position: (120.0, 120.0),
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.dispatch_event(Event::Wheel(WheelEvent {
        widget_id: root,
        delta: ScrollDelta::Pixels(0.0, 500.0),
        position: (120.0, 120.0),
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    }))
    .unwrap();
    rt.update();
    assert!((scroll_x.get() - 2000.0).abs() < 1e-3);

    let expected_win =
        compute_dual_axis_window(&cols, 500, 30.0, 600.0, 300.0, 2000.0, 3000.0, 2, 1);
    assert!(expected_win.top_spacer_px > 0.0);
    assert!(expected_win.bottom_spacer_px > 0.0);
    assert!(expected_win.left_spacer_px > 0.0);
    assert!(expected_win.right_spacer_px > 0.0);

    let tree = rt.widget_tree().unwrap();
    let scrolled_dbg = format!("{tree:?}");
    assert!(scrolled_dbg.contains("R100C0"), "left pinned cell visible");
    assert!(
        scrolled_dbg.contains("R100C99"),
        "right pinned cell visible"
    );
    assert!(
        scrolled_dbg.contains("R100C21"),
        "scrolled center col visible"
    );
    assert!(
        !scrolled_dbg.contains("R0C0"),
        "offscreen top row unmounted"
    );
    assert!(
        !scrolled_dbg.contains("R100C1"),
        "offscreen left col unmounted"
    );

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    let measurer = MonospaceTextMeasurer::default();
    layout.compute(Constraints::bounded(600.0, 400.0), &measurer);

    // Assert real non-zero top/bottom/left/right spacers exist in the laid-out widget tree.
    let ids = all_widget_ids(tree);
    let has_top_spacer = ids.iter().any(|&id| {
        tree.get(id).is_some_and(|w| w.children().is_empty())
            && layout
                .geometry(id)
                .is_some_and(|g| (g.rect.height - expected_win.top_spacer_px).abs() < 0.5)
    });
    let has_bottom_spacer = ids.iter().any(|&id| {
        tree.get(id).is_some_and(|w| w.children().is_empty())
            && layout
                .geometry(id)
                .is_some_and(|g| (g.rect.height - expected_win.bottom_spacer_px).abs() < 0.5)
    });
    let has_left_spacer = ids.iter().any(|&id| {
        tree.get(id).is_some_and(|w| w.children().is_empty())
            && layout
                .geometry(id)
                .is_some_and(|g| (g.rect.width - expected_win.left_spacer_px).abs() < 0.5)
    });
    let has_right_spacer = ids.iter().any(|&id| {
        tree.get(id).is_some_and(|w| w.children().is_empty())
            && layout
                .geometry(id)
                .is_some_and(|g| (g.rect.width - expected_win.right_spacer_px).abs() < 0.5)
    });
    assert!(
        has_top_spacer,
        "top_spacer_px must be present in layout tree"
    );
    assert!(
        has_bottom_spacer,
        "bottom_spacer_px must be present in layout tree"
    );
    assert!(
        has_left_spacer,
        "left_spacer_px must be present in layout tree"
    );
    assert!(
        has_right_spacer,
        "right_spacer_px must be present in layout tree"
    );

    // Verify RenderScene keeps left pinned column on left and right pinned column on right.
    let scene = SceneBuilder::build(tree, &layout);
    let left_pinned_x = scene.draw_calls.iter().find_map(|dc| match dc {
        DrawCall::Text { text, position, .. } if text == "R100C0" => Some(position.x),
        _ => None,
    });
    let right_pinned_x = scene.draw_calls.iter().find_map(|dc| match dc {
        DrawCall::Text { text, position, .. } if text == "R100C99" => Some(position.x),
        _ => None,
    });
    assert!(
        left_pinned_x.is_some_and(|x| x < 80.0),
        "left pinned column must stay pinned at left edge, got {left_pinned_x:?}"
    );
    assert!(
        right_pinned_x.is_some_and(|x| x >= 500.0),
        "right pinned column must stay pinned at right edge, got {right_pinned_x:?}"
    );

    // Keyboard navigation: ArrowRight scrolls X; ArrowDown + Shift+ArrowDown multi-selects rows.
    rt.set_focus(Some(root)).unwrap();
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: root,
        key: Key::ArrowRight,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    assert!(scroll_x.get() > 2000.0);

    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: root,
        key: Key::ArrowDown,
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    rt.dispatch_event(Event::Keyboard(KeyboardEvent {
        widget_id: root,
        key: Key::ArrowDown,
        modifiers: Modifiers {
            shift: true,
            ..Modifiers::default()
        },
    }))
    .unwrap();
    assert_eq!(selection.get().len(), 2);

    // Wheel scroll clamping at [0, max_scroll].
    rt.dispatch_event(Event::Wheel(WheelEvent {
        widget_id: root,
        delta: ScrollDelta::Pixels(-999_999.0, -999_999.0),
        position: (120.0, 120.0),
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    assert_eq!(scroll_x.get(), 0.0);
    assert_eq!(scroll_y.get(), 0.0);

    let max_x = 98.0 * 100.0 - (600.0 - 80.0 - 90.0);
    let max_y = 500.0 * 30.0 - 300.0;
    rt.dispatch_event(Event::Wheel(WheelEvent {
        widget_id: root,
        delta: ScrollDelta::Pixels(999_999.0, 999_999.0),
        position: (120.0, 120.0),
        modifiers: Modifiers::default(),
    }))
    .unwrap();
    assert!((scroll_x.get() - max_x).abs() < 1e-2);
    assert!((scroll_y.get() - max_y).abs() < 1e-2);
}
