use super::*;

#[test]
fn full_sync_nested_styled_widget_tree_computes_exact_global_geometry() {
    let mut rt = Runtime::new();
    let root_id = rt.mount(NestedStyledPage);
    let tree = rt.widget_tree().expect("mounted tree");

    let header_id = tree.get(root_id).unwrap().children()[0];
    let body_id = tree.get(root_id).unwrap().children()[1];
    let header_children = tree.get(header_id).unwrap().children();
    let (icon_id, title_id, badge_id) =
        (header_children[0], header_children[1], header_children[2]);
    let body_text_id = tree.get(body_id).unwrap().children()[0];

    let measurer = measurer_10x20();
    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    assert_eq!(layout.len(), 7);
    layout.compute(Size::new(300.0, 200.0), &measurer);

    assert_geom(&layout, root_id, (0.0, 0.0, 300.0, 200.0), "root");
    assert_geom(&layout, header_id, (10.0, 10.0, 280.0, 40.0), "header row");
    assert_geom(&layout, icon_id, (10.0, 10.0, 40.0, 40.0), "icon");
    assert_geom(&layout, title_id, (62.0, 10.0, 156.0, 20.0), "title");
    assert_geom(&layout, badge_id, (230.0, 10.0, 60.0, 40.0), "badge");
    assert_geom(
        &layout,
        body_id,
        (10.0, 58.0, 280.0, 132.0),
        "body container",
    );
    assert_geom(&layout, body_text_id, (16.0, 64.0, 50.0, 20.0), "body text");
    assert_eq!(layout.geometry(WidgetId::new(999_999)), None);

    let new_root = rt.mount(SimpleLeafComponent("fresh"));
    let new_tree = rt.widget_tree().expect("new mounted tree");
    layout.sync_widget_tree(new_tree);
    assert_eq!(layout.len(), 1);
    assert_eq!(layout.geometry(root_id), None);
    assert_eq!(layout.geometry(title_id), None);

    layout.compute(Size::new(120.0, 40.0), &measurer);
    assert_geom(
        &layout,
        new_root,
        (0.0, 0.0, 120.0, 40.0),
        "re-synced new root",
    );
}

#[test]
fn transparent_component_wrappers_preserve_flex_grow_stack_and_alias_geometry() {
    let measurer = measurer_10x20();

    let mut rt = Runtime::new();
    let root_id = rt.mount(RowWithNestedWrapper);
    let tree = rt.widget_tree().expect("tree");

    let row_children = tree.get(root_id).unwrap().children();
    let (left_id, outer_wrapper_id, right_id) = (row_children[0], row_children[1], row_children[2]);
    let inner_wrapper_id = tree.get(outer_wrapper_id).unwrap().children()[0];
    let concrete_box_id = tree.get(inner_wrapper_id).unwrap().children()[0];
    let label_id = tree.get(concrete_box_id).unwrap().children()[0];

    assert_eq!(
        tree.get(outer_wrapper_id).unwrap().kind(),
        &WidgetKind::Component
    );
    assert_eq!(
        tree.get(inner_wrapper_id).unwrap().kind(),
        &WidgetKind::Component
    );
    assert_eq!(
        tree.get(concrete_box_id).unwrap().kind(),
        &WidgetKind::Container
    );

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    assert_eq!(layout.len(), 5);
    layout.compute(Size::new(300.0, 60.0), &measurer);

    assert_geom(&layout, left_id, (0.0, 0.0, 80.0, 60.0), "left box");
    assert_geom(
        &layout,
        concrete_box_id,
        (90.0, 0.0, 150.0, 60.0),
        "concrete inner box",
    );
    assert_eq!(
        layout.geometry(outer_wrapper_id),
        layout.geometry(concrete_box_id)
    );
    assert_eq!(
        layout.geometry(inner_wrapper_id),
        layout.geometry(concrete_box_id)
    );
    assert_geom(
        &layout,
        label_id,
        (95.0, 5.0, 40.0, 20.0),
        "label inside wrapped box",
    );
    assert_geom(&layout, right_id, (250.0, 0.0, 50.0, 60.0), "right box");

    let wrapper_root = rt.mount(OuterTransparentWrapper);
    let tree = rt.widget_tree().expect("wrapper root tree");
    let mid_wrapper = tree.get(wrapper_root).unwrap().children()[0];
    let root_concrete = tree.get(mid_wrapper).unwrap().children()[0];
    let root_label = tree.get(root_concrete).unwrap().children()[0];

    layout.sync_widget_tree(tree);
    assert_eq!(layout.len(), 2);
    assert_eq!(layout.root(), Some(root_concrete));
    layout.compute(Size::new(200.0, 100.0), &measurer);

    assert_geom(
        &layout,
        root_concrete,
        (0.0, 0.0, 200.0, 100.0),
        "concrete root",
    );
    assert_eq!(
        layout.geometry(wrapper_root),
        layout.geometry(root_concrete)
    );
    assert_eq!(layout.geometry(mid_wrapper), layout.geometry(root_concrete));
    assert_geom(
        &layout,
        root_label,
        (5.0, 5.0, 40.0, 20.0),
        "label inside root wrapper",
    );

    let stack_root = rt.mount(StackWithTransparentWrapper);
    let tree = rt.widget_tree().expect("stack tree");
    let stack_wrapper = tree.get(stack_root).unwrap().children()[1];
    let stack_mid = tree.get(stack_wrapper).unwrap().children()[0];
    let stack_concrete = tree.get(stack_mid).unwrap().children()[0];

    layout.sync_widget_tree(tree);
    layout.compute(Size::new(160.0, 80.0), &measurer);
    assert_geom(
        &layout,
        stack_concrete,
        (120.0, 60.0, 40.0, 20.0),
        "wrapped child in Stack",
    );
    assert_eq!(
        layout.geometry(stack_wrapper),
        layout.geometry(stack_concrete)
    );
}

#[test]
fn empty_widget_omits_phantom_gap_and_empty_root_has_no_geometry() {
    let measurer = measurer_10x20();
    let mut rt = Runtime::new();
    let root_id = rt.mount(ColumnWithEmptyBranches);
    let tree = rt.widget_tree().expect("tree");

    let children = tree.get(root_id).unwrap().children();
    let (a_id, inline_empty_id, wrapped_empty_id, b_id) =
        (children[0], children[1], children[2], children[3]);

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(tree);
    assert_eq!(layout.len(), 3);
    layout.compute(Size::new(100.0, 100.0), &measurer);

    assert_geom(&layout, a_id, (0.0, 0.0, 10.0, 20.0), "A");
    assert_geom(
        &layout,
        b_id,
        (0.0, 30.0, 10.0, 20.0),
        "B positioned after single gap",
    );
    assert_eq!(layout.geometry(inline_empty_id), None);
    assert_eq!(layout.geometry(wrapped_empty_id), None);

    let empty_root = rt.mount(WrappedEmptyComponent);
    layout.sync_widget_tree(rt.widget_tree().expect("empty tree"));
    assert!(layout.is_empty());
    assert_eq!(layout.root(), None);
    layout.compute(Size::new(200.0, 100.0), &measurer);
    assert_eq!(layout.geometry(empty_root), None);
}

#[test]
fn incremental_sync_changes_adds_removes_reorders_and_updates_without_leaks() {
    let measurer = measurer_10x20();
    let item_a = ItemSpec::new("a", "A", 100.0, true);
    let item_b = ItemSpec::new("b", "BB", 140.0, false);
    let item_c = ItemSpec::new("c", "CCC", 180.0, true);
    let item_a2 = ItemSpec::new("a", "AAAA", 220.0, true);

    let items = signal(vec![item_a.clone(), item_b.clone()]);
    let mut rt = Runtime::new();
    let root_id = rt.mount(DynamicListApp { items });
    let (last_changes, _sub) = capture_changes(&rt);

    let mut layout = LayoutTree::new();
    layout.sync_widget_tree(rt.widget_tree().unwrap());
    assert_eq!(layout.len(), 7);
    layout.compute(Size::new(300.0, 200.0), &measurer);

    let initial_children = rt.get_widget(root_id).unwrap().children().to_vec();
    let (a_id, b_id) = (initial_children[0], initial_children[1]);
    assert_geom(&layout, a_id, (0.0, 0.0, 100.0, 30.0), "initial A");
    assert_geom(&layout, b_id, (0.0, 40.0, 140.0, 30.0), "initial B");

    items.set(vec![item_a.clone(), item_b.clone(), item_c.clone()]);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("add changes");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 11);
    layout.compute(Size::new(300.0, 200.0), &measurer);

    let c_id = rt.get_widget(root_id).unwrap().children()[2];
    let c_children = rt.get_widget(c_id).unwrap().children().to_vec();
    let (c_text_id, c_badge_id) = (c_children[0], c_children[1]);
    let c_badge_text_id = rt.get_widget(c_badge_id).unwrap().children()[0];
    assert_geom(&layout, c_id, (0.0, 80.0, 180.0, 30.0), "added C");

    items.set(vec![item_c.clone(), item_a.clone(), item_b.clone()]);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("reorder changes");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 11);
    assert_eq!(
        rt.get_widget(root_id).unwrap().children(),
        &[c_id, a_id, b_id]
    );
    layout.compute(Size::new(300.0, 200.0), &measurer);

    assert_geom(&layout, c_id, (0.0, 0.0, 180.0, 30.0), "reordered C first");
    assert_geom(
        &layout,
        a_id,
        (0.0, 40.0, 100.0, 30.0),
        "reordered A second",
    );
    assert_geom(&layout, b_id, (0.0, 80.0, 140.0, 30.0), "reordered B third");

    items.set(vec![item_c, item_a2.clone(), item_b.clone()]);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("update changes");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 11);
    layout.compute(Size::new(300.0, 200.0), &measurer);

    let a_text_id = rt.get_widget(a_id).unwrap().children()[0];
    assert_geom(&layout, a_id, (0.0, 40.0, 220.0, 30.0), "updated A width");
    assert_geom(
        &layout,
        a_text_id,
        (0.0, 40.0, 40.0, 20.0),
        "updated A text length",
    );

    items.set(vec![item_a2, item_b]);
    rt.update();
    let changes = last_changes.borrow_mut().take().expect("remove changes");
    layout.sync_changes(rt.widget_tree().unwrap(), &changes);
    assert_eq!(layout.len(), 7);
    for removed in [c_id, c_text_id, c_badge_id, c_badge_text_id] {
        assert_eq!(layout.geometry(removed), None);
    }

    layout.compute(Size::new(300.0, 200.0), &measurer);
    assert_geom(&layout, a_id, (0.0, 0.0, 220.0, 30.0), "A shifted up");
    assert_geom(&layout, b_id, (0.0, 40.0, 140.0, 30.0), "B shifted up");
}
