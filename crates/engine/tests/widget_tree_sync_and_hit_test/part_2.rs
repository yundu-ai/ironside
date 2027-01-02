use super::*;

#[test]
fn incremental_sync_changes_toggles_empty_and_wrapper_targets_cleanly() {
    let measurer = measurer_10x20();
    let mode = signal(SlotMode::Hidden);
    let mut rt = Runtime::new();
    let root_id = rt.mount(ToggleHost(mode));
    let (last_changes, _sub) = capture_changes(&rt);

    let root_children = rt.get_widget(root_id).unwrap().children().to_vec();
    let (top_id, wrapper_id, bottom_id) = (root_children[0], root_children[1], root_children[2]);
    let toggle_id = rt.get_widget(wrapper_id).unwrap().children()[0];

    let mut layout = LayoutTree::new();
    layout.sync_changes(rt.widget_tree().unwrap(), &WidgetChanges::default());
    assert_eq!(layout.len(), 3);
    layout.compute(Size::new(200.0, 200.0), &measurer);
    assert_geom(&layout, top_id, (0.0, 0.0, 30.0, 20.0), "top");
    assert_geom(
        &layout,
        bottom_id,
        (0.0, 30.0, 60.0, 20.0),
        "bottom hidden middle",
    );
    assert_eq!(layout.geometry(wrapper_id), None);
    assert_eq!(layout.geometry(toggle_id), None);

    mode.set(SlotMode::Text);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("hidden->text");
    assert!(changes.rebuilt.contains(&toggle_id));
    assert!(!changes.rebuilt.contains(&root_id));
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 4);
    layout.compute(Size::new(200.0, 200.0), &measurer);
    assert_geom(&layout, toggle_id, (0.0, 30.0, 60.0, 20.0), "middle text");
    assert_eq!(layout.geometry(wrapper_id), layout.geometry(toggle_id));
    assert_geom(
        &layout,
        bottom_id,
        (0.0, 60.0, 60.0, 20.0),
        "bottom pushed to y=60",
    );

    mode.set(SlotMode::WrappedBox);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("text->wrapped_box");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 5);
    layout.compute(Size::new(200.0, 200.0), &measurer);

    let inner_box_id = rt.get_widget(toggle_id).unwrap().children()[0];
    let inner_label_id = rt.get_widget(inner_box_id).unwrap().children()[0];
    assert_geom(
        &layout,
        inner_box_id,
        (0.0, 30.0, 50.0, 60.0),
        "wrapped inner box",
    );
    assert_eq!(layout.geometry(wrapper_id), layout.geometry(inner_box_id));
    assert_eq!(layout.geometry(toggle_id), layout.geometry(inner_box_id));
    assert_geom(
        &layout,
        inner_label_id,
        (5.0, 35.0, 40.0, 20.0),
        "wrapped inner label",
    );
    assert_geom(
        &layout,
        bottom_id,
        (0.0, 100.0, 60.0, 20.0),
        "bottom pushed to y=100",
    );

    mode.set(SlotMode::Hidden);
    rt.update();
    let changes = last_changes
        .borrow_mut()
        .take()
        .expect("wrapped_box->hidden");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 3);
    for gone in [inner_box_id, inner_label_id, toggle_id, wrapper_id] {
        assert_eq!(layout.geometry(gone), None);
    }
    layout.compute(Size::new(200.0, 200.0), &measurer);
    assert_geom(
        &layout,
        bottom_id,
        (0.0, 30.0, 60.0, 20.0),
        "bottom snaps back",
    );

    let root_mode = signal(SlotMode::Hidden);
    let root_toggle_id = rt.mount(ToggleTarget(root_mode));
    let mut root_layout = LayoutTree::new();
    root_layout.sync_widget_tree(rt.widget_tree().unwrap());
    assert!(root_layout.is_empty());

    root_mode.set(SlotMode::Text);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("root empty->text");
    root_layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(root_layout.len(), 1);
    root_layout.compute(Size::new(100.0, 40.0), &measurer);
    assert_geom(
        &root_layout,
        root_toggle_id,
        (0.0, 0.0, 100.0, 40.0),
        "root recovered",
    );

    root_mode.set(SlotMode::Hidden);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("root text->empty");
    root_layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert!(root_layout.is_empty());
    assert_eq!(root_layout.root(), None);
    assert_eq!(root_layout.geometry(root_toggle_id), None);
}

#[test]
fn hit_test_nested_flex_half_open_boundaries_zero_area_and_empty_viewport() {
    let measurer = measurer_10x20();
    let mut rt = Runtime::new();
    let root_id = rt.mount(AdjacentFlexRow);
    let tree = rt.widget_tree().expect("tree");

    let children = tree.get(root_id).unwrap().children();
    let (left_id, zero_id, right_id) = (children[0], children[1], children[2]);

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    assert_eq!(layout.hit_test(tree, Point::new(20.0, 20.0)), None);

    layout.compute(Constraints::loose(), &measurer);

    assert_eq!(layout.hit_test(tree, Point::new(5.0, 5.0)), Some(root_id));
    assert_eq!(layout.hit_test(tree, Point::new(10.0, 10.0)), Some(left_id));
    assert_eq!(
        layout.hit_test(tree, Point::new(109.9, 30.0)),
        Some(left_id)
    );
    assert_ne!(
        layout.hit_test(tree, Point::new(110.0, 30.0)),
        Some(zero_id)
    );
    assert_eq!(
        layout.hit_test(tree, Point::new(110.0, 30.0)),
        Some(right_id)
    );
    assert_eq!(
        layout.hit_test(tree, Point::new(209.9, 59.9)),
        Some(right_id)
    );
    assert_eq!(
        layout.hit_test(tree, Point::new(210.0, 30.0)),
        Some(root_id)
    );
    for miss in [
        Point::new(220.0, 30.0),
        Point::new(50.0, 80.0),
        Point::new(-1.0, 20.0),
        Point::new(300.0, 300.0),
        Point::new(f32::NAN, 20.0),
    ] {
        assert_eq!(layout.hit_test(tree, miss), None);
    }

    rt.mount(WrappedEmptyComponent);
    let empty_tree = rt.widget_tree().expect("empty tree");
    layout.sync_widget_tree(empty_tree);
    layout.compute(Size::new(200.0, 200.0), &measurer);
    assert_eq!(layout.hit_test(empty_tree, Point::new(0.0, 0.0)), None);
}

#[test]
fn hit_test_stack_overlapping_siblings_hits_topmost_and_skips_empty_overlay() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(OverlappingStackPage);
    let tree = rt.widget_tree().expect("tree");

    let children = tree.get(root_id).unwrap().children();
    let (bottom_id, middle_id, badge_wrapper_id) = (children[0], children[1], children[2]);
    let badge_concrete_id = tree.get(badge_wrapper_id).unwrap().children()[0];

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Constraints::loose(), &measurer_10x20());

    assert_eq!(
        layout.hit_test(tree, Point::new(100.0, 60.0)),
        Some(badge_concrete_id)
    );
    assert_eq!(
        layout.hit_test(tree, Point::new(50.0, 30.0)),
        Some(middle_id)
    );
    assert_eq!(
        layout.hit_test(tree, Point::new(10.0, 10.0)),
        Some(bottom_id)
    );
    assert_eq!(layout.hit_test(tree, Point::new(205.0, 60.0)), None);
}

#[test]
fn hit_test_overflow_clip_prunes_outside_descendants_while_visible_allows_overflow() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(OverflowHitTestPage);
    let tree = rt.widget_tree().expect("tree");

    let children = tree.get(root_id).unwrap().children();
    let outer_clip_id = children[0];
    let inner_clip_id = tree.get(outer_clip_id).unwrap().children()[0];
    let deep_clipped_child_id = tree.get(inner_clip_id).unwrap().children()[0];
    let visible_box_id = children[1];
    let overflowing_child_id = tree.get(visible_box_id).unwrap().children()[0];

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    layout.compute(Constraints::loose(), &measurer_10x20());

    assert_geom(
        &layout,
        outer_clip_id,
        (0.0, 0.0, 100.0, 60.0),
        "outer clip",
    );
    assert_geom(
        &layout,
        deep_clipped_child_id,
        (50.0, 0.0, 100.0, 100.0),
        "deep clipped",
    );
    assert_geom(
        &layout,
        visible_box_id,
        (160.0, 0.0, 60.0, 40.0),
        "visible box",
    );
    assert_geom(
        &layout,
        overflowing_child_id,
        (160.0, 0.0, 120.0, 90.0),
        "overflowing child",
    );

    assert_eq!(
        layout.hit_test(tree, Point::new(75.0, 30.0)),
        Some(deep_clipped_child_id)
    );
    assert_eq!(
        layout.hit_test(tree, Point::new(20.0, 30.0)),
        Some(outer_clip_id)
    );
    assert_eq!(
        layout.hit_test(tree, Point::new(120.0, 30.0)),
        Some(root_id)
    );
    assert_eq!(layout.hit_test(tree, Point::new(75.0, 80.0)), Some(root_id));
    assert_eq!(
        layout.hit_test(tree, Point::new(180.0, 20.0)),
        Some(overflowing_child_id)
    );
    assert_eq!(
        layout.hit_test(tree, Point::new(250.0, 70.0)),
        Some(overflowing_child_id)
    );
}
