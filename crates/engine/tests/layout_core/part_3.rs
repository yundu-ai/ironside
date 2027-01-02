use super::*;

#[test]
fn overflow_clip_containers_keep_layout_stable_with_oversized_children() {
    let measurer = measurer_10x20();

    let mut tree = LayoutTree::new();
    tree.upsert_leaf(id(3), Some(fixed_box(240.0, 120.0)), None);
    tree.upsert_container(
        id(2),
        Some(Style {
            overflow: Some(Overflow::Clip),
            ..fixed_box(100.0, 50.0)
        }),
        &[id(3)],
    );
    tree.upsert_leaf(id(4), Some(fixed_box(100.0, 30.0)), None);
    tree.upsert_container(id(1), Some(flex_col(0.0)), &[id(2), id(4)]);
    tree.set_root(Some(id(1)));
    tree.compute(Constraints::loose(), &measurer);

    assert_geom(
        &tree,
        id(2),
        (0.0, 0.0, 100.0, 50.0),
        "fixed clip container",
    );
    assert_geom(
        &tree,
        id(4),
        (0.0, 50.0, 100.0, 30.0),
        "sibling unaffected by clip",
    );

    let mut flex_clip_tree = LayoutTree::new();
    flex_clip_tree.upsert_leaf(id(3), Some(fixed_box(500.0, 30.0)), None);
    flex_clip_tree.upsert_container(
        id(2),
        Some(Style {
            flex_grow: Some(1.0),
            overflow: Some(Overflow::Clip),
            ..Style::empty()
        }),
        &[id(3)],
    );
    flex_clip_tree.upsert_leaf(
        id(4),
        Some(Style {
            flex_shrink: Some(0.0),
            ..fixed_box(60.0, 30.0)
        }),
        None,
    );
    flex_clip_tree.upsert_container(
        id(1),
        Some(Style {
            width: Some(200.0),
            height: Some(40.0),
            ..flex_row(0.0)
        }),
        &[id(2), id(4)],
    );
    flex_clip_tree.set_root(Some(id(1)));
    flex_clip_tree.compute(Constraints::loose(), &measurer);

    assert_geom(
        &flex_clip_tree,
        id(2),
        (0.0, 0.0, 140.0, 30.0),
        "flex clip container",
    );
    assert_geom(
        &flex_clip_tree,
        id(4),
        (140.0, 0.0, 60.0, 30.0),
        "trailing button at x=140",
    );
}

#[test]
fn remove_node_cleans_up_state_and_recomputes_parent_layout() {
    let mut tree = LayoutTree::new();
    let measurer = measurer_10x20();
    assert!(tree.is_empty());

    for n in [2, 3, 4] {
        tree.upsert_leaf(id(n), Some(fixed_box(50.0, 20.0)), None);
    }
    tree.upsert_container(id(1), Some(flex_row(0.0)), &[id(2), id(3), id(4)]);
    tree.set_root(Some(id(1)));
    assert_eq!(tree.len(), 4);
    assert_eq!(tree.root(), Some(id(1)));

    tree.compute(Constraints::loose(), &measurer);
    assert_geom(&tree, id(1), (0.0, 0.0, 150.0, 20.0), "initial row width");
    assert_geom(
        &tree,
        id(4),
        (100.0, 0.0, 50.0, 20.0),
        "initial third child",
    );

    tree.remove_node(id(3));
    assert_eq!(tree.len(), 3);
    assert_eq!(tree.geometry(id(3)), None);

    tree.compute(Constraints::loose(), &measurer);
    assert_geom(&tree, id(1), (0.0, 0.0, 100.0, 20.0), "row after remove");
    assert_geom(
        &tree,
        id(4),
        (50.0, 0.0, 50.0, 20.0),
        "third child shifts left",
    );

    tree.remove_node(id(1));
    assert_eq!(tree.root(), None);
    tree.compute(Constraints::loose(), &measurer);
    assert_eq!(tree.geometry(id(1)), None);
    assert_eq!(tree.geometry(id(2)), None);

    let g = ComputedGeometry::new(Rect::new(10.0, 20.0, 30.0, 40.0));
    assert_eq!(g.position(), Point::new(10.0, 20.0));
    assert_eq!(g.size(), Size::new(30.0, 40.0));
    assert!(g.contains(Point::new(25.0, 35.0)));
}

#[test]
fn stack_root_under_tight_viewport_and_wrapping_text_and_reverse_upsert_order() {
    let measurer = measurer_10x20();

    let mut tight_stack = LayoutTree::new();
    tight_stack.upsert_container(
        id(1),
        Some(Style {
            padding: Some(Insets::all(10.0)),
            ..stack_style(StackAlign::BottomEnd)
        }),
        &[id(2), id(3)],
    );
    tight_stack.upsert_leaf(id(2), Some(fixed_box(100.0, 50.0)), None);
    tight_stack.upsert_leaf(id(3), Some(fixed_box(60.0, 30.0)), None);
    tight_stack.set_root(Some(id(1)));
    tight_stack.compute(Constraints::tight(Size::new(300.0, 200.0)), &measurer);

    assert_geom(
        &tight_stack,
        id(1),
        (0.0, 0.0, 300.0, 200.0),
        "tight root stack",
    );
    assert_geom(
        &tight_stack,
        id(2),
        (190.0, 140.0, 100.0, 50.0),
        "tight root stack child 1",
    );
    assert_geom(
        &tight_stack,
        id(3),
        (230.0, 160.0, 60.0, 30.0),
        "tight root stack child 2",
    );

    let mut text_stack = LayoutTree::new();
    text_stack.upsert_leaf(id(2), None, Some("hello world".into()));
    text_stack.upsert_leaf(id(3), Some(fixed_box(20.0, 10.0)), None);
    text_stack.upsert_container(
        id(1),
        Some(Style {
            width: Some(80.0),
            padding: Some(Insets::horizontal(10.0)),
            ..stack_style(StackAlign::TopEnd)
        }),
        &[id(2), id(3)],
    );
    text_stack.set_root(Some(id(1)));
    text_stack.compute(Constraints::loose(), &measurer);

    assert_geom(
        &text_stack,
        id(1),
        (0.0, 0.0, 80.0, 40.0),
        "text stack root",
    );
    assert_geom(
        &text_stack,
        id(2),
        (20.0, 0.0, 50.0, 40.0),
        "wrapped text TopEnd",
    );
    assert_geom(&text_stack, id(3), (50.0, 0.0, 20.0, 10.0), "badge TopEnd");

    let mut clip_stack = LayoutTree::new();
    clip_stack.upsert_leaf(id(2), Some(fixed_box(200.0, 100.0)), None);
    clip_stack.upsert_container(
        id(1),
        Some(Style {
            width: Some(100.0),
            height: Some(60.0),
            overflow: Some(Overflow::Clip),
            ..stack_style(StackAlign::Center)
        }),
        &[id(2)],
    );
    clip_stack.set_root(Some(id(1)));
    clip_stack.compute(Constraints::loose(), &measurer);

    assert_geom(
        &clip_stack,
        id(1),
        (0.0, 0.0, 100.0, 60.0),
        "fixed clip stack",
    );
    assert_geom(
        &clip_stack,
        id(2),
        (-50.0, -20.0, 200.0, 100.0),
        "oversized child centered",
    );
}

#[test]
fn changing_root_restores_previous_root_original_style() {
    let mut tree = LayoutTree::new();
    let measurer = measurer_10x20();

    tree.upsert_leaf(id(1), Some(fixed_box(50.0, 20.0)), None);
    tree.set_root(Some(id(1)));
    tree.compute(Constraints::tight(Size::new(400.0, 300.0)), &measurer);
    assert_geom(&tree, id(1), (0.0, 0.0, 400.0, 300.0), "old root tight");

    tree.upsert_container(id(2), Some(flex_col(0.0)), &[id(1)]);
    tree.set_root(Some(id(2)));
    tree.compute(Constraints::loose(), &measurer);

    assert_geom(
        &tree,
        id(1),
        (0.0, 0.0, 50.0, 20.0),
        "demoted root restores natural size",
    );
    assert_geom(
        &tree,
        id(2),
        (0.0, 0.0, 50.0, 20.0),
        "new root wraps demoted node",
    );
}

#[test]
fn text_wrapping_respects_explicit_width_even_with_larger_max_width() {
    let mut tree = LayoutTree::new();
    tree.upsert_leaf(
        id(1),
        Some(Style {
            width: Some(40.0),
            max_width: Some(200.0),
            ..Style::empty()
        }),
        Some("abcdefgh".into()),
    );
    tree.set_root(Some(id(1)));
    tree.compute(Constraints::loose(), &measurer_10x20());
    assert_geom(
        &tree,
        id(1),
        (0.0, 0.0, 40.0, 40.0),
        "explicit width wraps text",
    );
}

#[test]
fn swapping_text_measurer_recomputes_text_geometry_under_same_constraints() {
    let mut tree = LayoutTree::new();
    tree.upsert_leaf(id(1), None, Some("hello".into()));
    tree.set_root(Some(id(1)));

    tree.compute(
        Constraints::loose(),
        &MonospaceTextMeasurer::fixed(10.0, 16.0),
    );
    assert_geom(&tree, id(1), (0.0, 0.0, 50.0, 16.0), "first measurer");

    tree.compute(
        Constraints::loose(),
        &MonospaceTextMeasurer::fixed(20.0, 32.0),
    );
    assert_geom(&tree, id(1), (0.0, 0.0, 100.0, 32.0), "swapped measurer");
}
