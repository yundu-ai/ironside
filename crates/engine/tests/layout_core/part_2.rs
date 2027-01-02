use super::*;

#[test]
fn stack_auto_sized_fits_max_child_plus_padding_under_loose_and_bounded_constraints() {
    let measurer = measurer_10x20();

    for constraints in [Constraints::loose(), Constraints::bounded(500.0, 500.0)] {
        let mut tree = LayoutTree::new();
        tree.upsert_leaf(id(2), Some(fixed_box(120.0, 30.0)), None);
        tree.upsert_leaf(id(3), Some(fixed_box(50.0, 80.0)), None);
        tree.upsert_container(
            id(1),
            Some(Style {
                padding: Some(Insets::all(10.0)),
                ..stack_style(StackAlign::Center)
            }),
            &[id(2), id(3)],
        );
        tree.set_root(Some(id(1)));
        tree.compute(constraints, &measurer);

        assert_geom(
            &tree,
            id(1),
            (0.0, 0.0, 140.0, 100.0),
            "auto stack container",
        );
        assert_geom(
            &tree,
            id(2),
            (10.0, 35.0, 120.0, 30.0),
            "auto stack wide child",
        );
        assert_geom(
            &tree,
            id(3),
            (45.0, 10.0, 50.0, 80.0),
            "auto stack tall child",
        );

        tree.upsert_container(
            id(1),
            Some(Style {
                padding: Some(Insets::all(10.0)),
                ..stack_style(StackAlign::BottomEnd)
            }),
            &[id(2), id(3)],
        );
        tree.compute(constraints, &measurer);

        assert_geom(
            &tree,
            id(1),
            (0.0, 0.0, 140.0, 100.0),
            "auto stack BottomEnd container",
        );
        assert_geom(
            &tree,
            id(2),
            (10.0, 60.0, 120.0, 30.0),
            "auto stack BottomEnd child 1",
        );
        assert_geom(
            &tree,
            id(3),
            (80.0, 10.0, 50.0, 80.0),
            "auto stack BottomEnd child 2",
        );
    }
}

#[test]
fn stack_nested_in_flex_accumulates_global_coords_and_switches_back_to_flex() {
    let mut tree = LayoutTree::new();
    let measurer = measurer_10x20();

    tree.upsert_leaf(id(2), Some(fixed_box(100.0, 40.0)), None);
    tree.upsert_leaf(id(4), Some(fixed_box(80.0, 60.0)), None);
    tree.upsert_leaf(id(5), Some(fixed_box(20.0, 20.0)), None);
    tree.upsert_container(
        id(3),
        Some(stack_style(StackAlign::TopEnd)),
        &[id(4), id(5)],
    );
    tree.upsert_container(
        id(1),
        Some(Style {
            padding: Some(Insets::new(10.0, 0.0, 0.0, 20.0)),
            ..flex_col(10.0)
        }),
        &[id(2), id(3)],
    );
    tree.set_root(Some(id(1)));
    tree.compute(Constraints::loose(), &measurer);

    assert_geom(&tree, id(3), (20.0, 60.0, 80.0, 60.0), "nested stack");
    assert_geom(&tree, id(4), (20.0, 60.0, 80.0, 60.0), "stack background");
    assert_geom(&tree, id(5), (80.0, 60.0, 20.0, 20.0), "stack TopEnd badge");

    tree.upsert_container(id(3), Some(flex_row(0.0)), &[id(4), id(5)]);
    tree.compute(Constraints::loose(), &measurer);

    assert_geom(
        &tree,
        id(3),
        (20.0, 60.0, 100.0, 60.0),
        "switched to flex row",
    );
    assert_geom(&tree, id(4), (20.0, 60.0, 80.0, 60.0), "row child 1");
    assert_geom(&tree, id(5), (100.0, 60.0, 20.0, 20.0), "row child 2");
}

#[test]
fn text_single_line_and_explicit_newlines_in_unconstrained_layout() {
    let mut tree = LayoutTree::new();
    tree.upsert_leaf(id(2), None, Some("hello world".into()));
    tree.upsert_leaf(id(3), None, Some("line1\nsecond line\n3".into()));
    tree.upsert_container(id(1), Some(flex_col(5.0)), &[id(2), id(3)]);
    tree.set_root(Some(id(1)));
    tree.compute(Constraints::loose(), &measurer_10x20());

    assert_geom(&tree, id(2), (0.0, 0.0, 110.0, 20.0), "single-line text");
    assert_geom(&tree, id(3), (0.0, 25.0, 110.0, 60.0), "multi-line text");
    assert_geom(
        &tree,
        id(1),
        (0.0, 0.0, 110.0, 85.0),
        "container wraps text leaves",
    );
}

#[test]
fn text_auto_wraps_under_constrained_container_width_and_handles_narrow_bounds() {
    let measurer = measurer_10x20();

    let mut tree = LayoutTree::new();
    tree.upsert_leaf(id(2), None, Some("hello world".into()));
    tree.upsert_leaf(id(3), None, Some("abcdefghij".into()));
    tree.upsert_container(
        id(1),
        Some(Style {
            width: Some(80.0),
            padding: Some(Insets::horizontal(10.0)),
            ..flex_col(4.0)
        }),
        &[id(2), id(3)],
    );
    tree.set_root(Some(id(1)));
    tree.compute(Constraints::loose(), &measurer);

    assert_geom(&tree, id(2), (10.0, 0.0, 50.0, 40.0), "word-wrapped text");
    assert_geom(
        &tree,
        id(3),
        (10.0, 44.0, 60.0, 40.0),
        "char-wrapped long word",
    );
    assert_geom(
        &tree,
        id(1),
        (0.0, 0.0, 80.0, 84.0),
        "container expands vertically",
    );

    let mut narrow_tree = LayoutTree::new();
    narrow_tree.upsert_leaf(id(2), None, Some("abc".into()));
    narrow_tree.upsert_container(
        id(1),
        Some(Style {
            width: Some(5.0),
            ..Style::empty()
        }),
        &[id(2)],
    );
    narrow_tree.set_root(Some(id(1)));
    narrow_tree.compute(Constraints::loose(), &measurer);

    assert_geom(
        &narrow_tree,
        id(2),
        (0.0, 0.0, 10.0, 60.0),
        "narrow text falls back to 1 char/line",
    );
}

#[test]
fn custom_injected_text_measurer_receives_style_and_max_width() {
    #[derive(Debug)]
    struct MeasureCall {
        text: String,
        font_size: Option<f32>,
        max_width: Option<f32>,
    }

    struct RecordingMeasurer {
        calls: RefCell<Vec<MeasureCall>>,
    }

    impl TextMeasurer for RecordingMeasurer {
        fn measure(&self, text: &str, style: Option<&Style>, max_width: Option<f32>) -> Size<f32> {
            let font_size = style.and_then(|s| s.font_size);
            self.calls.borrow_mut().push(MeasureCall {
                text: text.to_string(),
                font_size,
                max_width,
            });
            let scale = font_size.unwrap_or(10.0);
            let raw_width = text.chars().count() as f32 * scale;
            match max_width {
                Some(limit) if raw_width > limit && limit > 0.0 => {
                    Size::new(limit, (raw_width / limit).ceil() * scale * 2.0)
                }
                _ => Size::new(raw_width, scale * 2.0),
            }
        }
    }

    let measurer = RecordingMeasurer {
        calls: RefCell::new(Vec::new()),
    };
    let mut tree = LayoutTree::new();
    tree.upsert_leaf(
        id(2),
        Some(Style {
            font_size: Some(20.0),
            ..Style::empty()
        }),
        Some("hello".into()),
    );
    tree.upsert_leaf(id(3), Some(fixed_box(30.0, 15.0)), None);
    tree.upsert_container(
        id(1),
        Some(Style {
            width: Some(50.0),
            ..flex_col(0.0)
        }),
        &[id(2), id(3)],
    );
    tree.set_root(Some(id(1)));
    tree.compute(Constraints::loose(), &measurer);

    assert_geom(&tree, id(2), (0.0, 0.0, 50.0, 80.0), "custom measured text");
    assert_geom(
        &tree,
        id(3),
        (0.0, 80.0, 30.0, 15.0),
        "sibling below custom text",
    );
    assert!(
        measurer
            .calls
            .borrow()
            .iter()
            .any(|c| c.text == "hello" && c.font_size == Some(20.0) && c.max_width == Some(50.0))
    );
}

#[test]
fn viewport_constraints_tight_bounded_loose_and_resize_recompute_deterministically() {
    let mut tree = LayoutTree::new();
    let measurer = measurer_10x20();

    tree.upsert_leaf(id(2), None, Some("hello world".into()));
    tree.upsert_leaf(
        id(3),
        Some(Style {
            height: Some(20.0),
            flex_grow: Some(1.0),
            ..Style::empty()
        }),
        None,
    );
    tree.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                cross_align: FlexAlign::Stretch,
                ..FlexLayout::column()
            })),
            ..Style::empty()
        }),
        &[id(2), id(3)],
    );
    tree.set_root(Some(id(1)));

    tree.compute(Constraints::tight(Size::new(400.0, 200.0)), &measurer);
    assert_geom(&tree, id(1), (0.0, 0.0, 400.0, 200.0), "tight 400x200 root");
    assert_geom(&tree, id(2), (0.0, 0.0, 400.0, 20.0), "tight 400x200 text");
    assert_geom(
        &tree,
        id(3),
        (0.0, 20.0, 400.0, 180.0),
        "tight 400x200 spacer",
    );

    tree.compute(Constraints::tight(Size::new(80.0, 200.0)), &measurer);
    assert_geom(&tree, id(1), (0.0, 0.0, 80.0, 200.0), "tight 80x200 root");
    assert_geom(
        &tree,
        id(2),
        (0.0, 0.0, 80.0, 40.0),
        "tight 80x200 wrapped text",
    );
    assert_geom(
        &tree,
        id(3),
        (0.0, 40.0, 80.0, 160.0),
        "tight 80x200 spacer",
    );

    tree.compute(Constraints::bounded(80.0, 500.0), &measurer);
    assert_geom(&tree, id(1), (0.0, 0.0, 50.0, 60.0), "bounded 80x500 root");
    assert_geom(
        &tree,
        id(2),
        (0.0, 0.0, 50.0, 40.0),
        "bounded 80x500 wrapped text",
    );
    assert_geom(
        &tree,
        id(3),
        (0.0, 40.0, 50.0, 20.0),
        "bounded 80x500 spacer",
    );

    tree.compute(Constraints::loose(), &measurer);
    assert_geom(&tree, id(1), (0.0, 0.0, 110.0, 40.0), "loose root");
    assert_geom(&tree, id(2), (0.0, 0.0, 110.0, 20.0), "loose text");
    assert_geom(&tree, id(3), (0.0, 20.0, 110.0, 20.0), "loose spacer");
}
