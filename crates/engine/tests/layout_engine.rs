mod common;

use std::cell::RefCell;

use common::{
    assert_geom, assert_rect_approx, fixed_box, flex_col, flex_row, id, measurer_10x20, stack_style,
};
use ironside_core::geometry::{Insets, Point, Rect, Size};
use ironside_core::style::Style;
use ironside_engine::layout::{
    ComputedGeometry, Constraints, FlexAlign, FlexDirection, FlexLayout, LayoutMode, LayoutTree,
    MonospaceTextMeasurer, Overflow, StackAlign, TextMeasurer,
};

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

    // 1. flex_grow with max_width cap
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

    // 2. flex_shrink with min_width floor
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

    // 3. min_height / max_height in Column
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
