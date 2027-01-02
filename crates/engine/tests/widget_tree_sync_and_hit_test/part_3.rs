use super::*;

#[test]
fn end_to_end_click_hit_test_bubbles_through_wrapper_writes_signal_and_updates_layout() {
    let measurer = measurer_10x20();
    let viewport = Size::new(300.0, 240.0);
    let count = signal(0_u32);
    let expanded = signal(false);

    let mut rt = Runtime::new();
    let root_id = rt.mount(InteractiveCounterPage { count, expanded });
    let (pending_changes, _sub) = capture_changes(&rt);

    let root_children = rt.get_widget(root_id).unwrap().children().to_vec();
    let (status_id, button_wrapper_id, panel_id, footer_id) = (
        root_children[0],
        root_children[1],
        root_children[2],
        root_children[3],
    );
    let button_body_id = rt.get_widget(button_wrapper_id).unwrap().children()[0];
    let button_label_id = rt.get_widget(button_body_id).unwrap().children()[0];
    let footer_label_id = rt.get_widget(footer_id).unwrap().children()[0];

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    let collapsed_node_count = layout.len();
    assert_eq!(collapsed_node_count, 6);
    layout.compute(viewport, &measurer);

    assert_geom(
        &layout,
        status_id,
        (10.0, 10.0, 80.0, 20.0),
        "initial status",
    );
    assert_geom(
        &layout,
        button_body_id,
        (10.0, 40.0, 100.0, 36.0),
        "initial button body",
    );
    assert_eq!(
        layout.geometry(button_wrapper_id),
        layout.geometry(button_body_id)
    );
    assert_eq!(layout.geometry(panel_id), None);
    assert_geom(
        &layout,
        footer_id,
        (10.0, 86.0, 120.0, 30.0),
        "initial footer",
    );

    let first_click = Point::new(30.0, 55.0);
    let hit_id = layout
        .hit_test(rt.widget_tree().unwrap(), first_click)
        .expect("hit button label");
    assert_eq!(hit_id, button_label_id);
    assert_eq!(
        layout.hit_test(rt.widget_tree().unwrap(), Point::new(50.0, 100.0)),
        Some(footer_label_id)
    );

    rt.dispatch_event(Event::Pointer(PointerEvent::down(
        hit_id,
        (first_click.x, first_click.y),
        PointerButton::Left,
    )))
    .unwrap();
    assert_eq!(count.get(), 1);
    assert!(expanded.get());

    rt.update();
    let changes = pending_changes
        .borrow_mut()
        .take()
        .expect("first click changes");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), collapsed_node_count + 2);
    layout.compute(viewport, &measurer);

    let panel_details_id = rt.get_widget(panel_id).unwrap().children()[0];
    assert_geom(
        &layout,
        status_id,
        (10.0, 10.0, 90.0, 20.0),
        "status width grew",
    );
    assert_geom(
        &layout,
        panel_id,
        (10.0, 86.0, 200.0, 60.0),
        "expanded panel",
    );
    assert_geom(
        &layout,
        footer_id,
        (10.0, 156.0, 120.0, 30.0),
        "footer shifted down",
    );
    assert_eq!(
        layout.hit_test(rt.widget_tree().unwrap(), Point::new(50.0, 100.0)),
        Some(panel_details_id)
    );
    assert_eq!(
        layout.hit_test(rt.widget_tree().unwrap(), Point::new(50.0, 170.0)),
        Some(footer_label_id)
    );

    let second_click = Point::new(95.0, 55.0);
    let second_hit = layout
        .hit_test(rt.widget_tree().unwrap(), second_click)
        .expect("hit button body");
    assert_eq!(second_hit, button_body_id);

    rt.dispatch_event(Event::Pointer(PointerEvent::down(
        second_hit,
        (second_click.x, second_click.y),
        PointerButton::Left,
    )))
    .unwrap();
    rt.update();

    let changes = pending_changes
        .borrow_mut()
        .take()
        .expect("second click changes");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), collapsed_node_count);
    assert_eq!(layout.geometry(panel_id), None);
    assert_eq!(layout.geometry(panel_details_id), None);

    layout.compute(viewport, &measurer);
    assert_geom(
        &layout,
        status_id,
        (10.0, 10.0, 100.0, 20.0),
        "status width grew again",
    );
    assert_geom(
        &layout,
        footer_id,
        (10.0, 86.0, 120.0, 30.0),
        "footer returned",
    );
    assert_eq!(
        layout.hit_test(rt.widget_tree().unwrap(), Point::new(50.0, 100.0)),
        Some(footer_label_id)
    );
    assert_eq!(
        layout.hit_test(rt.widget_tree().unwrap(), Point::new(50.0, 170.0)),
        Some(root_id)
    );
}
