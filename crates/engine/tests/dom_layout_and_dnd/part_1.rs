use super::*;

#[test]
fn width_height_percent_and_aspect_ratio_layout_accurately() {
    let mut rt = Runtime::new();
    let root = rt.mount(PercentAndAspectApp);
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(400.0, 200.0), &MonospaceTextMeasurer::default());

    let children = rt.get_widget(root).unwrap().children();
    assert_rect_near(
        layout.geometry(children[0]).unwrap().rect,
        Rect::new(0.0, 0.0, 200.0, 50.0),
        "50% x 25% of 400x200",
    );
    assert_rect_near(
        layout.geometry(children[1]).unwrap().rect,
        Rect::new(0.0, 50.0, 160.0, 80.0),
        "width 160 with aspect_ratio 2.0 => height 80",
    );
}

#[test]
fn flex_wrap_flex_basis_and_align_self_compute_expected_geometry() {
    let mut rt = Runtime::new();
    let root = rt.mount(FlexWrapBasisAlignApp);
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(250.0, 200.0), &MonospaceTextMeasurer::default());

    let sections = rt.get_widget(root).unwrap().children();
    let wrap_children = rt.get_widget(sections[0]).unwrap().children();
    assert_rect_near(
        layout.geometry(wrap_children[0]).unwrap().rect,
        Rect::new(0.0, 0.0, 120.0, 30.0),
        "wrap item 0",
    );
    assert_rect_near(
        layout.geometry(wrap_children[1]).unwrap().rect,
        Rect::new(120.0, 0.0, 120.0, 30.0),
        "wrap item 1",
    );
    assert_rect_near(
        layout.geometry(wrap_children[2]).unwrap().rect,
        Rect::new(0.0, 30.0, 120.0, 30.0),
        "wrap item 2 wraps to next line",
    );

    let align_children = rt.get_widget(sections[1]).unwrap().children();
    let row_y = layout.geometry(sections[1]).unwrap().rect.y;
    assert_rect_near(
        layout.geometry(align_children[0]).unwrap().rect,
        Rect::new(0.0, row_y, 40.0, 20.0),
        "align_self Start",
    );
    assert_rect_near(
        layout.geometry(align_children[1]).unwrap().rect,
        Rect::new(40.0, row_y + 40.0, 40.0, 20.0),
        "align_self Center",
    );
    assert_rect_near(
        layout.geometry(align_children[2]).unwrap().rect,
        Rect::new(80.0, row_y + 80.0, 40.0, 20.0),
        "align_self End",
    );
    assert_rect_near(
        layout.geometry(align_children[3]).unwrap().rect,
        Rect::new(120.0, row_y, 40.0, 100.0),
        "align_self Stretch",
    );
}

#[test]
fn grid_column_span_and_row_span_occupy_multiple_tracks() {
    let mut rt = Runtime::new();
    let root = rt.mount(GridSpanApp);
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(320.0, 85.0), &MonospaceTextMeasurer::default());

    let children = rt.get_widget(root).unwrap().children();
    // Spans 2 columns (100 + 10 + 100 = 210)
    assert_rect_near(
        layout.geometry(children[0]).unwrap().rect,
        Rect::new(0.0, 0.0, 210.0, 40.0),
        "grid_column_span 2",
    );
    // Placed in col 3, spans 2 rows (40 + 5 + 40 = 85)
    assert_rect_near(
        layout.geometry(children[1]).unwrap().rect,
        Rect::new(220.0, 0.0, 100.0, 85.0),
        "grid_row_span 2",
    );
    assert_rect_near(
        layout.geometry(children[2]).unwrap().rect,
        Rect::new(0.0, 45.0, 100.0, 40.0),
        "next row col 1",
    );
    assert_rect_near(
        layout.geometry(children[3]).unwrap().rect,
        Rect::new(110.0, 45.0, 100.0, 40.0),
        "next row col 2",
    );
}

#[test]
fn z_index_orders_scene_painting_ascending_and_hit_testing_descending_stably() {
    let mut rt = Runtime::new();
    let root = rt.mount(ZIndexStackApp);
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(100.0, 100.0), &MonospaceTextMeasurer::default());

    let children = rt.get_widget(root).unwrap().children();
    let scene = SceneBuilder::build_for_runtime(&rt, &layout).unwrap();
    let painted_colors: Vec<Color> = scene
        .draw_calls
        .iter()
        .filter_map(|dc| match dc {
            DrawCall::Rectangle { color, .. } => Some(*color),
            _ => None,
        })
        .collect();

    // Paint order: z=-5 (white), z=0 (green), z=10 first (red), z=10 second (blue)
    assert_eq!(
        painted_colors,
        vec![
            Color::rgb(255, 255, 255),
            Color::rgb(0, 255, 0),
            Color::rgb(255, 0, 0),
            Color::rgb(0, 0, 255),
        ]
    );

    // Hit test order: topmost painted (z=10 tie later sibling = children[2]) wins!
    let hit = layout.hit_test(rt.widget_tree().unwrap(), Point::new(50.0, 50.0));
    assert_eq!(hit, Some(children[2]));
}

#[test]
fn text_align_left_center_right_offsets_text_position_within_inner_width() {
    let mut rt = Runtime::new();
    rt.mount(TextAlignApp);
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(100.0, 60.0), &measurer);

    let scene = SceneBuilder::build_for_runtime_with_measurer(&rt, &layout, &measurer).unwrap();
    let xs: Vec<f32> = scene
        .draw_calls
        .iter()
        .filter_map(|dc| match dc {
            DrawCall::Text { position, .. } => Some(position.x),
            _ => None,
        })
        .collect();

    // Box width = 100, horizontal padding = 10+10 => inner_w = 80.
    // "Hi" width = 2 * 10 = 20 => slack = 60.
    // Left => 10, Center => 10 + 30 = 40, Right => 10 + 60 = 70.
    assert_eq!(xs.len(), 3);
    assert!((xs[0] - 10.0).abs() < 1e-3, "left x: {}", xs[0]);
    assert!((xs[1] - 40.0).abs() < 1e-3, "center x: {}", xs[1]);
    assert!((xs[2] - 70.0).abs() < 1e-3, "right x: {}", xs[2]);
}

#[test]
fn internal_drag_and_drop_lifecycle_drop_cancel_and_detach_cleanup() {
    let show_source = Signal::new(true);
    let log = Rc::new(RefCell::new(Vec::<String>::new()));

    let mut rt = Runtime::new();
    let root = rt.mount(DndBoardApp {
        show_source,
        log: Rc::clone(&log),
    });
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(300.0, 60.0), &MonospaceTextMeasurer::default());

    let children = rt.get_widget(root).unwrap().children().to_vec();
    let source_id = children[0];
    let target_a_id = children[1];
    let target_b_id = children[2];

    // 1. Full drop lifecycle: Start -> Over(A) -> Leave(A) + Over(B) -> Drop(B) + End(true)
    rt.start_drag(source_id, DragPayload::text("task-42"), (20.0, 20.0))
        .unwrap();
    let (active_src, active_payload) = rt.active_drag().expect("active drag");
    assert_eq!(active_src, source_id);
    assert_eq!(active_payload, &DragPayload::text("task-42"));

    assert_eq!(
        rt.update_drag(&layout, (150.0, 30.0)).unwrap(),
        Some(target_a_id)
    );
    assert_eq!(
        rt.update_drag(&layout, (250.0, 30.0)).unwrap(),
        Some(target_b_id)
    );
    assert!(rt.finish_drag(&layout, (250.0, 30.0)).unwrap());
    assert!(rt.active_drag().is_none());

    assert_eq!(
        *log.borrow(),
        vec![
            "source:Start(task-42)",
            "target_a:Enter(task-42)",
            "target_a:Over(task-42)",
            "target_a:Leave",
            "target_b:Enter(task-42)",
            "target_b:Over(task-42)",
            "target_b:Drop(task-42)",
            "source:End(true)",
        ]
    );

    // 2. Cancel lifecycle: Start -> Enter/Over(A) -> cancel_drag => Leave(A) + End(false)
    log.borrow_mut().clear();
    rt.start_drag(source_id, DragPayload::text("task-99"), (10.0, 10.0))
        .unwrap();
    assert_eq!(
        rt.update_drag(&layout, (150.0, 30.0)).unwrap(),
        Some(target_a_id)
    );
    rt.cancel_drag().unwrap();
    assert!(rt.active_drag().is_none());

    assert_eq!(
        *log.borrow(),
        vec![
            "source:Start(task-99)",
            "target_a:Enter(task-99)",
            "target_a:Over(task-99)",
            "target_a:Leave",
            "source:End(false)",
        ]
    );

    // 3. Drop outside all targets => Leave(A) + End(false), returns false
    log.borrow_mut().clear();
    rt.start_drag(source_id, DragPayload::text("miss"), (10.0, 10.0))
        .unwrap();
    assert_eq!(
        rt.update_drag(&layout, (150.0, 30.0)).unwrap(),
        Some(target_a_id)
    );
    assert!(!rt.finish_drag(&layout, (500.0, 500.0)).unwrap());
    assert!(rt.active_drag().is_none());
    assert_eq!(
        *log.borrow(),
        vec![
            "source:Start(miss)",
            "target_a:Enter(miss)",
            "target_a:Over(miss)",
            "target_a:Leave",
            "source:End(false)",
        ]
    );

    // 4. Detaching the drag source widget clears active_drag automatically
    rt.start_drag(source_id, DragPayload::text("detach"), (10.0, 10.0))
        .unwrap();
    assert!(rt.active_drag().is_some());
    show_source.set(false);
    rt.update();
    assert!(rt.active_drag().is_none());

    // 5. Unmounting clears active_drag
    let remaining = rt.get_widget(root).unwrap().children().to_vec();
    rt.start_drag(remaining[0], DragPayload::text("unmount"), (10.0, 10.0))
        .unwrap();
    assert!(rt.active_drag().is_some());
    rt.unmount();
    assert!(rt.active_drag().is_none());
}

#[test]
fn internal_drag_enter_leave_and_drop_effect_none_rejects_drop() {
    let show_source = Signal::new(true);
    let log = Rc::new(RefCell::new(Vec::<String>::new()));

    let mut rt = Runtime::new();
    let root = rt.mount(DndBoardApp {
        show_source,
        log: Rc::clone(&log),
    });
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    layout.compute(Size::new(300.0, 60.0), &MonospaceTextMeasurer::default());

    let children = rt.get_widget(root).unwrap().children().to_vec();
    let source_id = children[0];
    let target_a_id = children[1];

    // Idle drag_drop_effect is None; active drag defaults to Copy.
    assert_eq!(rt.drag_drop_effect(), DropEffect::None);
    rt.start_drag(source_id, DragPayload::text("deny"), (20.0, 20.0))
        .unwrap();
    assert_eq!(rt.drag_drop_effect(), DropEffect::Copy);

    // Moving twice within target_a emits Enter once and Over twice.
    assert_eq!(
        rt.update_drag(&layout, (140.0, 30.0)).unwrap(),
        Some(target_a_id)
    );
    assert_eq!(
        rt.update_drag(&layout, (160.0, 30.0)).unwrap(),
        Some(target_a_id)
    );

    // Explicitly setting DropEffect::None rejects the drop on finish_drag.
    rt.set_drag_drop_effect(DropEffect::None);
    assert_eq!(rt.drag_drop_effect(), DropEffect::None);
    assert!(!rt.finish_drag(&layout, (160.0, 30.0)).unwrap());
    assert!(rt.active_drag().is_none());
    assert_eq!(
        *log.borrow(),
        vec![
            "source:Start(deny)",
            "target_a:Enter(deny)",
            "target_a:Over(deny)",
            "target_a:Over(deny)",
            "target_a:Leave",
            "source:End(false)",
        ]
    );

    // Setting DropEffect::Move succeeds on finish_drag.
    log.borrow_mut().clear();
    rt.start_drag(source_id, DragPayload::text("move-ok"), (20.0, 20.0))
        .unwrap();
    rt.set_drag_drop_effect(DropEffect::Move);
    assert_eq!(rt.drag_drop_effect(), DropEffect::Move);
    assert_eq!(
        rt.update_drag(&layout, (150.0, 30.0)).unwrap(),
        Some(target_a_id)
    );
    assert!(rt.finish_drag(&layout, (150.0, 30.0)).unwrap());
    assert_eq!(
        *log.borrow(),
        vec![
            "source:Start(move-ok)",
            "target_a:Enter(move-ok)",
            "target_a:Over(move-ok)",
            "target_a:Drop(move-ok)",
            "source:End(true)",
        ]
    );
}
