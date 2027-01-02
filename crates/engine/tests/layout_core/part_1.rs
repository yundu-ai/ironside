use super::*;

#[test]
fn flex_nested_column_and_row_accumulates_global_logical_coordinates() {
    let mut tree = LayoutTree::new();
    let measurer = measurer_10x20();

    tree.upsert_leaf(
        id(2),
        Some(Style {
            margin: Some(Insets::new(4.0, 0.0, 6.0, 5.0)),
            ..fixed_box(100.0, 30.0)
        }),
        None,
    );
    tree.upsert_leaf(id(4), Some(fixed_box(40.0, 20.0)), None);
    tree.upsert_leaf(
        id(5),
        Some(Style {
            margin: Some(Insets::new(5.0, 0.0, 0.0, 4.0)),
            ..fixed_box(50.0, 30.0)
        }),
        None,
    );
    tree.upsert_container(
        id(3),
        Some(Style {
            padding: Some(Insets::all(6.0)),
            margin: Some(Insets::new(2.0, 0.0, 0.0, 3.0)),
            ..flex_row(10.0)
        }),
        &[id(4), id(5)],
    );
    tree.upsert_container(
        id(1),
        Some(Style {
            padding: Some(Insets::new(10.0, 12.0, 14.0, 16.0)),
            ..flex_col(8.0)
        }),
        &[id(2), id(3)],
    );
    tree.set_root(Some(id(1)));
    tree.compute(Constraints::loose(), &measurer);

    assert_geom(&tree, id(1), (0.0, 0.0, 147.0, 121.0), "root");
    assert_geom(&tree, id(2), (21.0, 14.0, 100.0, 30.0), "leaf 1");
    assert_geom(&tree, id(3), (19.0, 60.0, 116.0, 47.0), "nested row");
    assert_geom(&tree, id(4), (25.0, 66.0, 40.0, 20.0), "grandchild A");
    assert_geom(&tree, id(5), (79.0, 71.0, 50.0, 30.0), "grandchild B");
}

#[test]
fn flex_default_style_uses_column_direction() {
    let mut tree = LayoutTree::new();
    tree.upsert_leaf(id(2), Some(fixed_box(60.0, 25.0)), None);
    tree.upsert_leaf(id(3), Some(fixed_box(80.0, 35.0)), None);
    tree.upsert_container(id(1), None, &[id(2), id(3)]);
    tree.set_root(Some(id(1)));
    tree.compute(Constraints::loose(), &measurer_10x20());

    assert_geom(&tree, id(1), (0.0, 0.0, 80.0, 60.0), "default column root");
    assert_geom(&tree, id(2), (0.0, 0.0, 60.0, 25.0), "child 1");
    assert_geom(
        &tree,
        id(3),
        (0.0, 25.0, 80.0, 35.0),
        "child 2 stacked vertically",
    );
}

#[test]
fn flex_grow_and_shrink_respect_min_max_constraints() {
    let measurer = measurer_10x20();

    let mut grow_tree = LayoutTree::new();
    grow_tree.upsert_leaf(id(2), Some(fixed_box(80.0, 40.0)), None);
    grow_tree.upsert_leaf(
        id(3),
        Some(Style {
            height: Some(40.0),
            flex_grow: Some(1.0),
            ..Style::empty()
        }),
        None,
    );
    grow_tree.upsert_leaf(
        id(4),
        Some(Style {
            height: Some(40.0),
            flex_grow: Some(2.0),
            max_width: Some(150.0),
            ..Style::empty()
        }),
        None,
    );
    grow_tree.upsert_container(
        id(1),
        Some(Style {
            width: Some(400.0),
            height: Some(100.0),
            ..flex_row(10.0)
        }),
        &[id(2), id(3), id(4)],
    );
    grow_tree.set_root(Some(id(1)));
    grow_tree.compute(Constraints::loose(), &measurer);

    assert_geom(
        &grow_tree,
        id(2),
        (0.0, 0.0, 80.0, 40.0),
        "grow fixed child",
    );
    assert_geom(&grow_tree, id(3), (90.0, 0.0, 150.0, 40.0), "grow child 1");
    assert_geom(
        &grow_tree,
        id(4),
        (250.0, 0.0, 150.0, 40.0),
        "grow child 2 capped by max_width",
    );

    let mut shrink_tree = LayoutTree::new();
    shrink_tree.upsert_leaf(
        id(2),
        Some(Style {
            min_width: Some(120.0),
            flex_shrink: Some(1.0),
            ..fixed_box(150.0, 30.0)
        }),
        None,
    );
    shrink_tree.upsert_leaf(
        id(3),
        Some(Style {
            flex_shrink: Some(1.0),
            ..fixed_box(150.0, 30.0)
        }),
        None,
    );
    shrink_tree.upsert_container(
        id(1),
        Some(Style {
            width: Some(200.0),
            height: Some(50.0),
            ..flex_row(0.0)
        }),
        &[id(2), id(3)],
    );
    shrink_tree.set_root(Some(id(1)));
    shrink_tree.compute(Constraints::loose(), &measurer);

    assert_geom(
        &shrink_tree,
        id(2),
        (0.0, 0.0, 120.0, 30.0),
        "shrink child 1 floored by min_width",
    );
    assert_geom(
        &shrink_tree,
        id(3),
        (120.0, 0.0, 80.0, 30.0),
        "shrink child 2 absorbs remainder",
    );

    let mut col_bounds_tree = LayoutTree::new();
    col_bounds_tree.upsert_leaf(
        id(2),
        Some(Style {
            width: Some(50.0),
            min_height: Some(40.0),
            ..Style::empty()
        }),
        None,
    );
    col_bounds_tree.upsert_leaf(
        id(3),
        Some(Style {
            max_height: Some(60.0),
            ..fixed_box(50.0, 120.0)
        }),
        None,
    );
    col_bounds_tree.upsert_container(id(1), Some(flex_col(0.0)), &[id(2), id(3)]);
    col_bounds_tree.set_root(Some(id(1)));
    col_bounds_tree.compute(Constraints::loose(), &measurer);

    assert_geom(
        &col_bounds_tree,
        id(2),
        (0.0, 0.0, 50.0, 40.0),
        "min_height child",
    );
    assert_geom(
        &col_bounds_tree,
        id(3),
        (0.0, 40.0, 50.0, 60.0),
        "max_height child",
    );
}

#[test]
fn flex_main_align_and_cross_align_variants() {
    let measurer = measurer_10x20();

    for (align, x1, x2) in [
        (FlexAlign::Start, 0.0, 40.0),
        (FlexAlign::Center, 110.0, 150.0),
        (FlexAlign::End, 220.0, 260.0),
        (FlexAlign::SpaceBetween, 0.0, 260.0),
        (FlexAlign::SpaceAround, 55.0, 205.0),
    ] {
        let mut tree = LayoutTree::new();
        tree.upsert_leaf(id(2), Some(fixed_box(40.0, 20.0)), None);
        tree.upsert_leaf(id(3), Some(fixed_box(40.0, 20.0)), None);
        tree.upsert_container(
            id(1),
            Some(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Row,
                    main_align: align,
                    cross_align: FlexAlign::Start,
                    gap: 0.0,
                })),
                ..fixed_box(300.0, 60.0)
            }),
            &[id(2), id(3)],
        );
        tree.set_root(Some(id(1)));
        tree.compute(Constraints::loose(), &measurer);

        assert_geom(
            &tree,
            id(2),
            (x1, 0.0, 40.0, 20.0),
            &format!("main_align={align:?} child 1"),
        );
        assert_geom(
            &tree,
            id(3),
            (x2, 0.0, 40.0, 20.0),
            &format!("main_align={align:?} child 2"),
        );
    }

    for (cross_align, expected_y, expected_h) in [
        (FlexAlign::Start, 0.0, 30.0),
        (FlexAlign::Center, 35.0, 30.0),
        (FlexAlign::End, 70.0, 30.0),
    ] {
        let mut tree = LayoutTree::new();
        tree.upsert_leaf(id(2), Some(fixed_box(40.0, 30.0)), None);
        tree.upsert_container(
            id(1),
            Some(Style {
                layout: Some(LayoutMode::Flex(FlexLayout {
                    direction: FlexDirection::Row,
                    main_align: FlexAlign::Start,
                    cross_align,
                    gap: 0.0,
                })),
                ..fixed_box(200.0, 100.0)
            }),
            &[id(2)],
        );
        tree.set_root(Some(id(1)));
        tree.compute(Constraints::loose(), &measurer);

        assert_geom(
            &tree,
            id(2),
            (0.0, expected_y, 40.0, expected_h),
            &format!("cross_align={cross_align:?}"),
        );
    }

    let mut stretch_tree = LayoutTree::new();
    stretch_tree.upsert_leaf(
        id(2),
        Some(Style {
            width: Some(40.0),
            ..Style::empty()
        }),
        None,
    );
    stretch_tree.upsert_leaf(id(3), Some(fixed_box(40.0, 30.0)), None);
    stretch_tree.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                main_align: FlexAlign::Start,
                cross_align: FlexAlign::Stretch,
                gap: 0.0,
            })),
            ..fixed_box(200.0, 100.0)
        }),
        &[id(2), id(3)],
    );
    stretch_tree.set_root(Some(id(1)));
    stretch_tree.compute(Constraints::loose(), &measurer);

    assert_geom(
        &stretch_tree,
        id(2),
        (0.0, 0.0, 40.0, 100.0),
        "cross_align Stretch auto-height child",
    );
    assert_geom(
        &stretch_tree,
        id(3),
        (40.0, 0.0, 40.0, 30.0),
        "cross_align Stretch explicit-height child",
    );
}

#[test]
fn stack_fixed_size_all_nine_alignments_overlap_in_container() {
    let measurer = measurer_10x20();

    for (align, (lx, ly), (sx, sy)) in [
        (StackAlign::TopStart, (10.0, 10.0), (10.0, 10.0)),
        (StackAlign::TopCenter, (50.0, 10.0), (80.0, 10.0)),
        (StackAlign::TopEnd, (90.0, 10.0), (150.0, 10.0)),
        (StackAlign::CenterStart, (10.0, 30.0), (10.0, 40.0)),
        (StackAlign::Center, (50.0, 30.0), (80.0, 40.0)),
        (StackAlign::CenterEnd, (90.0, 30.0), (150.0, 40.0)),
        (StackAlign::BottomStart, (10.0, 50.0), (10.0, 70.0)),
        (StackAlign::BottomCenter, (50.0, 50.0), (80.0, 70.0)),
        (StackAlign::BottomEnd, (90.0, 50.0), (150.0, 70.0)),
    ] {
        let mut tree = LayoutTree::new();
        tree.upsert_leaf(id(2), Some(fixed_box(100.0, 40.0)), None);
        tree.upsert_leaf(id(3), Some(fixed_box(40.0, 20.0)), None);
        tree.upsert_container(
            id(1),
            Some(Style {
                width: Some(200.0),
                height: Some(100.0),
                padding: Some(Insets::all(10.0)),
                ..stack_style(align)
            }),
            &[id(2), id(3)],
        );
        tree.set_root(Some(id(1)));
        tree.compute(Constraints::loose(), &measurer);

        let container = tree.geometry(id(1)).unwrap();
        let large = tree.geometry(id(2)).unwrap();
        let small = tree.geometry(id(3)).unwrap();

        assert_rect_approx(
            container.rect,
            Rect::new(0.0, 0.0, 200.0, 100.0),
            &format!("fixed stack {align:?} container"),
        );
        assert_rect_approx(
            large.rect,
            Rect::new(lx, ly, 100.0, 40.0),
            &format!("fixed stack {align:?} large child"),
        );
        assert_rect_approx(
            small.rect,
            Rect::new(sx, sy, 40.0, 20.0),
            &format!("fixed stack {align:?} small child"),
        );

        let small_center = Point::new(
            small.rect.x + small.rect.width * 0.5,
            small.rect.y + small.rect.height * 0.5,
        );
        assert!(
            large.contains(small_center),
            "fixed stack {align:?}: small should overlap large"
        );
    }
}
