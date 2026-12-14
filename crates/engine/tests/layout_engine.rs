use std::cell::RefCell;

use ironside_core::geometry::{Insets, Point, Rect, Size};
use ironside_core::style::Style;
use ironside_core::types::WidgetId;
use ironside_engine::layout::{
    ComputedGeometry, Constraints, FlexAlign, FlexDirection, FlexLayout, LayoutMode, LayoutTree,
    MonospaceTextMeasurer, Overflow, StackAlign, StackLayout, TextMeasurer,
};

const EPS: f32 = 1e-3;

fn assert_rect_approx(actual: Rect<f32>, expected: Rect<f32>, label: &str) {
    assert!(
        (actual.x - expected.x).abs() < EPS
            && (actual.y - expected.y).abs() < EPS
            && (actual.width - expected.width).abs() < EPS
            && (actual.height - expected.height).abs() < EPS,
        "{label}: expected {:?}, got {:?}",
        expected,
        actual
    );
}

fn id(n: u64) -> WidgetId {
    WidgetId::new(n)
}

fn fixed_box(width: f32, height: f32) -> Style {
    Style {
        width: Some(width),
        height: Some(height),
        ..Style::default()
    }
}

// ============================================================================
// Slice 1: Flex Column & Row 嵌套布局、gap / padding / margin 与全局逻辑坐标累加
// ============================================================================

#[test]
fn flex_nested_column_and_row_accumulates_global_logical_coordinates() {
    let mut tree = LayoutTree::new();
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);

    // Leaf 1 inside root column
    tree.upsert_leaf(
        id(2),
        Some(Style {
            width: Some(100.0),
            height: Some(30.0),
            margin: Some(Insets::new(4.0, 0.0, 6.0, 5.0)),
            ..Style::default()
        }),
        None,
    );

    // Grandchildren inside nested row
    tree.upsert_leaf(id(4), Some(fixed_box(40.0, 20.0)), None);
    tree.upsert_leaf(
        id(5),
        Some(Style {
            width: Some(50.0),
            height: Some(30.0),
            margin: Some(Insets::new(5.0, 0.0, 0.0, 4.0)),
            ..Style::default()
        }),
        None,
    );

    // Nested Row container
    tree.upsert_container(
        id(3),
        Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                gap: 10.0,
                ..FlexLayout::row()
            })),
            padding: Some(Insets::all(6.0)),
            margin: Some(Insets::new(2.0, 0.0, 0.0, 3.0)),
            ..Style::default()
        }),
        &[id(4), id(5)],
    );

    // Root Column container
    tree.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 8.0,
                ..FlexLayout::column()
            })),
            padding: Some(Insets::new(10.0, 12.0, 14.0, 16.0)),
            ..Style::default()
        }),
        &[id(2), id(3)],
    );
    tree.set_root(Some(id(1)));

    tree.compute(Constraints::loose(), &measurer);

    // Row content width: 40 + 10 (gap) + 4 (margin.left) + 50 = 104, + 12 padding = 116
    // Row content height: max(20, 5 + 30) = 35, + 12 padding = 47
    // Root content width: max(5 + 100, 3 + 116) = 119, + (16 + 12) padding = 147
    // Root content height: (4 + 30 + 6) + 8 (gap) + (2 + 47) = 97, + (10 + 14) padding = 121
    assert_rect_approx(
        tree.geometry(id(1)).unwrap().rect,
        Rect::new(0.0, 0.0, 147.0, 121.0),
        "root",
    );
    assert_rect_approx(
        tree.geometry(id(2)).unwrap().rect,
        Rect::new(21.0, 14.0, 100.0, 30.0),
        "leaf 1",
    );
    // Row global x = 16 (root pad left) + 3 (row margin left) = 19
    // Row global y = 10 (root pad top) + 4 + 30 + 6 + 8 (gap) + 2 (row margin top) = 60
    assert_rect_approx(
        tree.geometry(id(3)).unwrap().rect,
        Rect::new(19.0, 60.0, 116.0, 47.0),
        "nested row",
    );
    // Grandchild A global = (19 + 6, 60 + 6) = (25, 66)
    assert_rect_approx(
        tree.geometry(id(4)).unwrap().rect,
        Rect::new(25.0, 66.0, 40.0, 20.0),
        "grandchild A",
    );
    // Grandchild B global = (25 + 40 + 10 + 4, 60 + 6 + 5) = (79, 71)
    assert_rect_approx(
        tree.geometry(id(5)).unwrap().rect,
        Rect::new(79.0, 71.0, 50.0, 30.0),
        "grandchild B",
    );
}

#[test]
fn flex_default_style_uses_column_direction() {
    let mut tree = LayoutTree::new();
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);

    tree.upsert_leaf(id(2), Some(fixed_box(60.0, 25.0)), None);
    tree.upsert_leaf(id(3), Some(fixed_box(80.0, 35.0)), None);
    tree.upsert_container(id(1), None, &[id(2), id(3)]);
    tree.set_root(Some(id(1)));

    tree.compute(Constraints::loose(), &measurer);

    assert_rect_approx(
        tree.geometry(id(1)).unwrap().rect,
        Rect::new(0.0, 0.0, 80.0, 60.0),
        "default column root",
    );
    assert_rect_approx(
        tree.geometry(id(2)).unwrap().rect,
        Rect::new(0.0, 0.0, 60.0, 25.0),
        "child 1",
    );
    assert_rect_approx(
        tree.geometry(id(3)).unwrap().rect,
        Rect::new(0.0, 25.0, 80.0, 35.0),
        "child 2 stacked vertically",
    );
}

// ============================================================================
// Slice 2: flex_grow / flex_shrink、min_* / max_*、main_align 与 cross_align
// ============================================================================

#[test]
fn flex_grow_and_shrink_respect_min_max_constraints() {
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);

    // 1. flex_grow with max_width cap
    let mut grow_tree = LayoutTree::new();
    grow_tree.upsert_leaf(id(2), Some(fixed_box(80.0, 40.0)), None);
    grow_tree.upsert_leaf(
        id(3),
        Some(Style {
            height: Some(40.0),
            flex_grow: Some(1.0),
            ..Style::default()
        }),
        None,
    );
    grow_tree.upsert_leaf(
        id(4),
        Some(Style {
            height: Some(40.0),
            flex_grow: Some(2.0),
            max_width: Some(150.0),
            ..Style::default()
        }),
        None,
    );
    grow_tree.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Row,
                gap: 10.0,
                ..FlexLayout::row()
            })),
            width: Some(400.0),
            height: Some(100.0),
            ..Style::default()
        }),
        &[id(2), id(3), id(4)],
    );
    grow_tree.set_root(Some(id(1)));
    grow_tree.compute(Constraints::loose(), &measurer);

    // Available after fixed 80 and 2 gaps (20) = 300; child 4 caps at 150, leaving 150 for child 3.
    assert_rect_approx(
        grow_tree.geometry(id(2)).unwrap().rect,
        Rect::new(0.0, 0.0, 80.0, 40.0),
        "grow fixed child",
    );
    assert_rect_approx(
        grow_tree.geometry(id(3)).unwrap().rect,
        Rect::new(90.0, 0.0, 150.0, 40.0),
        "grow child 1",
    );
    assert_rect_approx(
        grow_tree.geometry(id(4)).unwrap().rect,
        Rect::new(250.0, 0.0, 150.0, 40.0),
        "grow child 2 capped by max_width",
    );

    // 2. flex_shrink with min_width floor
    let mut shrink_tree = LayoutTree::new();
    shrink_tree.upsert_leaf(
        id(2),
        Some(Style {
            width: Some(150.0),
            height: Some(30.0),
            min_width: Some(120.0),
            flex_shrink: Some(1.0),
            ..Style::default()
        }),
        None,
    );
    shrink_tree.upsert_leaf(
        id(3),
        Some(Style {
            width: Some(150.0),
            height: Some(30.0),
            flex_shrink: Some(1.0),
            ..Style::default()
        }),
        None,
    );
    shrink_tree.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::row())),
            width: Some(200.0),
            height: Some(50.0),
            ..Style::default()
        }),
        &[id(2), id(3)],
    );
    shrink_tree.set_root(Some(id(1)));
    shrink_tree.compute(Constraints::loose(), &measurer);

    assert_rect_approx(
        shrink_tree.geometry(id(2)).unwrap().rect,
        Rect::new(0.0, 0.0, 120.0, 30.0),
        "shrink child 1 floored by min_width",
    );
    assert_rect_approx(
        shrink_tree.geometry(id(3)).unwrap().rect,
        Rect::new(120.0, 0.0, 80.0, 30.0),
        "shrink child 2 absorbs remainder",
    );

    // 3. min_height / max_height in Column
    let mut col_bounds_tree = LayoutTree::new();
    col_bounds_tree.upsert_leaf(
        id(2),
        Some(Style {
            width: Some(50.0),
            min_height: Some(40.0),
            ..Style::default()
        }),
        None,
    );
    col_bounds_tree.upsert_leaf(
        id(3),
        Some(Style {
            width: Some(50.0),
            height: Some(120.0),
            max_height: Some(60.0),
            ..Style::default()
        }),
        None,
    );
    col_bounds_tree.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            ..Style::default()
        }),
        &[id(2), id(3)],
    );
    col_bounds_tree.set_root(Some(id(1)));
    col_bounds_tree.compute(Constraints::loose(), &measurer);

    assert_rect_approx(
        col_bounds_tree.geometry(id(2)).unwrap().rect,
        Rect::new(0.0, 0.0, 50.0, 40.0),
        "min_height child",
    );
    assert_rect_approx(
        col_bounds_tree.geometry(id(3)).unwrap().rect,
        Rect::new(0.0, 40.0, 50.0, 60.0),
        "max_height child",
    );
}

#[test]
fn flex_main_align_and_cross_align_variants() {
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);

    let main_cases = [
        (FlexAlign::Start, 0.0, 40.0),
        (FlexAlign::Center, 110.0, 150.0),
        (FlexAlign::End, 220.0, 260.0),
        (FlexAlign::SpaceBetween, 0.0, 260.0),
        (FlexAlign::SpaceAround, 55.0, 205.0),
    ];

    for (align, expected_x1, expected_x2) in main_cases {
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
                width: Some(300.0),
                height: Some(60.0),
                ..Style::default()
            }),
            &[id(2), id(3)],
        );
        tree.set_root(Some(id(1)));
        tree.compute(Constraints::loose(), &measurer);

        assert_rect_approx(
            tree.geometry(id(2)).unwrap().rect,
            Rect::new(expected_x1, 0.0, 40.0, 20.0),
            &format!("main_align={align:?} child 1"),
        );
        assert_rect_approx(
            tree.geometry(id(3)).unwrap().rect,
            Rect::new(expected_x2, 0.0, 40.0, 20.0),
            &format!("main_align={align:?} child 2"),
        );
    }

    let cross_cases = [
        (FlexAlign::Start, 0.0, 30.0),
        (FlexAlign::Center, 35.0, 30.0),
        (FlexAlign::End, 70.0, 30.0),
    ];
    for (cross_align, expected_y, expected_h) in cross_cases {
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
                width: Some(200.0),
                height: Some(100.0),
                ..Style::default()
            }),
            &[id(2)],
        );
        tree.set_root(Some(id(1)));
        tree.compute(Constraints::loose(), &measurer);

        assert_rect_approx(
            tree.geometry(id(2)).unwrap().rect,
            Rect::new(0.0, expected_y, 40.0, expected_h),
            &format!("cross_align={cross_align:?}"),
        );
    }

    // Cross align Stretch stretches auto-height child while preserving explicit-height child
    let mut stretch_tree = LayoutTree::new();
    stretch_tree.upsert_leaf(
        id(2),
        Some(Style {
            width: Some(40.0),
            ..Style::default()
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
            width: Some(200.0),
            height: Some(100.0),
            ..Style::default()
        }),
        &[id(2), id(3)],
    );
    stretch_tree.set_root(Some(id(1)));
    stretch_tree.compute(Constraints::loose(), &measurer);

    assert_rect_approx(
        stretch_tree.geometry(id(2)).unwrap().rect,
        Rect::new(0.0, 0.0, 40.0, 100.0),
        "cross_align Stretch auto-height child",
    );
    assert_rect_approx(
        stretch_tree.geometry(id(3)).unwrap().rect,
        Rect::new(40.0, 0.0, 40.0, 30.0),
        "cross_align Stretch explicit-height child",
    );
}

// ============================================================================
// Slice 3: StackLayout — 固定尺寸、自动尺寸、9 向对齐与重叠校验
// ============================================================================

#[test]
fn stack_fixed_size_all_nine_alignments_overlap_in_container() {
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);

    // Container 200x100 with padding 10 -> inner content box (10, 10, 180, 80)
    // Large child 100x40, small child 40x20
    let cases = [
        (StackAlign::TopStart, (10.0, 10.0), (10.0, 10.0)),
        (StackAlign::TopCenter, (50.0, 10.0), (80.0, 10.0)),
        (StackAlign::TopEnd, (90.0, 10.0), (150.0, 10.0)),
        (StackAlign::CenterStart, (10.0, 30.0), (10.0, 40.0)),
        (StackAlign::Center, (50.0, 30.0), (80.0, 40.0)),
        (StackAlign::CenterEnd, (90.0, 30.0), (150.0, 40.0)),
        (StackAlign::BottomStart, (10.0, 50.0), (10.0, 70.0)),
        (StackAlign::BottomCenter, (50.0, 50.0), (80.0, 70.0)),
        (StackAlign::BottomEnd, (90.0, 50.0), (150.0, 70.0)),
    ];

    for (align, (lx, ly), (sx, sy)) in cases {
        let mut tree = LayoutTree::new();
        tree.upsert_leaf(id(2), Some(fixed_box(100.0, 40.0)), None);
        tree.upsert_leaf(id(3), Some(fixed_box(40.0, 20.0)), None);
        tree.upsert_container(
            id(1),
            Some(Style {
                layout: Some(LayoutMode::Stack(StackLayout { align })),
                width: Some(200.0),
                height: Some(100.0),
                padding: Some(Insets::all(10.0)),
                ..Style::default()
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

        // Verify small child overlaps with large child inside the container
        let small_center = Point::new(
            small.rect.x + small.rect.width * 0.5,
            small.rect.y + small.rect.height * 0.5,
        );
        assert!(
            large.contains(small_center),
            "fixed stack {align:?}: small child {:?} should overlap large child {:?}",
            small.rect,
            large.rect
        );
    }
}

#[test]
fn stack_auto_sized_fits_max_child_plus_padding_under_loose_and_bounded_constraints() {
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);

    for constraints in [Constraints::loose(), Constraints::bounded(500.0, 500.0)] {
        let mut tree = LayoutTree::new();
        tree.upsert_leaf(id(2), Some(fixed_box(120.0, 30.0)), None);
        tree.upsert_leaf(id(3), Some(fixed_box(50.0, 80.0)), None);
        tree.upsert_container(
            id(1),
            Some(Style {
                layout: Some(LayoutMode::Stack(StackLayout {
                    align: StackAlign::Center,
                })),
                padding: Some(Insets::all(10.0)),
                ..Style::default()
            }),
            &[id(2), id(3)],
        );
        tree.set_root(Some(id(1)));
        tree.compute(constraints, &measurer);

        // Container size = max(120, 50) + 20 = 140, max(30, 80) + 20 = 100
        assert_rect_approx(
            tree.geometry(id(1)).unwrap().rect,
            Rect::new(0.0, 0.0, 140.0, 100.0),
            "auto stack container",
        );
        // Content box = (10, 10, 120, 80)
        assert_rect_approx(
            tree.geometry(id(2)).unwrap().rect,
            Rect::new(10.0, 35.0, 120.0, 30.0),
            "auto stack wide child centered vertically",
        );
        assert_rect_approx(
            tree.geometry(id(3)).unwrap().rect,
            Rect::new(45.0, 10.0, 50.0, 80.0),
            "auto stack tall child centered horizontally",
        );

        // Re-align same auto-sized stack to BottomEnd
        tree.upsert_container(
            id(1),
            Some(Style {
                layout: Some(LayoutMode::Stack(StackLayout {
                    align: StackAlign::BottomEnd,
                })),
                padding: Some(Insets::all(10.0)),
                ..Style::default()
            }),
            &[id(2), id(3)],
        );
        tree.compute(constraints, &measurer);

        assert_rect_approx(
            tree.geometry(id(1)).unwrap().rect,
            Rect::new(0.0, 0.0, 140.0, 100.0),
            "auto stack BottomEnd container",
        );
        assert_rect_approx(
            tree.geometry(id(2)).unwrap().rect,
            Rect::new(10.0, 60.0, 120.0, 30.0),
            "auto stack BottomEnd child 1",
        );
        assert_rect_approx(
            tree.geometry(id(3)).unwrap().rect,
            Rect::new(80.0, 10.0, 50.0, 80.0),
            "auto stack BottomEnd child 2",
        );
    }
}

#[test]
fn stack_nested_in_flex_accumulates_global_coords_and_switches_back_to_flex() {
    let mut tree = LayoutTree::new();
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);

    tree.upsert_leaf(id(2), Some(fixed_box(100.0, 40.0)), None);
    tree.upsert_leaf(id(4), Some(fixed_box(80.0, 60.0)), None);
    tree.upsert_leaf(id(5), Some(fixed_box(20.0, 20.0)), None);

    tree.upsert_container(
        id(3),
        Some(Style {
            layout: Some(LayoutMode::Stack(StackLayout {
                align: StackAlign::TopEnd,
            })),
            ..Style::default()
        }),
        &[id(4), id(5)],
    );

    tree.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 10.0,
                ..FlexLayout::column()
            })),
            padding: Some(Insets::new(10.0, 0.0, 0.0, 20.0)),
            ..Style::default()
        }),
        &[id(2), id(3)],
    );
    tree.set_root(Some(id(1)));
    tree.compute(Constraints::loose(), &measurer);

    // Stack sits at (20, 10 + 40 + 10) = (20, 60), sized 80x60
    assert_rect_approx(
        tree.geometry(id(3)).unwrap().rect,
        Rect::new(20.0, 60.0, 80.0, 60.0),
        "nested stack",
    );
    assert_rect_approx(
        tree.geometry(id(4)).unwrap().rect,
        Rect::new(20.0, 60.0, 80.0, 60.0),
        "stack background",
    );
    // Badge anchored at TopEnd inside stack -> x = 20 + (80 - 20) = 80, y = 60
    assert_rect_approx(
        tree.geometry(id(5)).unwrap().rect,
        Rect::new(80.0, 60.0, 20.0, 20.0),
        "stack TopEnd badge",
    );

    // Switch container 3 from Stack to Flex Row; children should now sit side-by-side
    tree.upsert_container(
        id(3),
        Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::row())),
            ..Style::default()
        }),
        &[id(4), id(5)],
    );
    tree.compute(Constraints::loose(), &measurer);

    assert_rect_approx(
        tree.geometry(id(3)).unwrap().rect,
        Rect::new(20.0, 60.0, 100.0, 60.0),
        "switched to flex row",
    );
    assert_rect_approx(
        tree.geometry(id(4)).unwrap().rect,
        Rect::new(20.0, 60.0, 80.0, 60.0),
        "row child 1",
    );
    assert_rect_approx(
        tree.geometry(id(5)).unwrap().rect,
        Rect::new(100.0, 60.0, 20.0, 20.0),
        "row child 2",
    );
}

// ============================================================================
// Slice 4: TextMeasurer — 单行测量、自动折行、显式换行与自定义测量器注入
// ============================================================================

#[test]
fn text_single_line_and_explicit_newlines_in_unconstrained_layout() {
    let mut tree = LayoutTree::new();
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);

    tree.upsert_leaf(id(2), None, Some("hello world".to_string()));
    tree.upsert_leaf(id(3), None, Some("line1\nsecond line\n3".to_string()));
    tree.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 5.0,
                ..FlexLayout::column()
            })),
            ..Style::default()
        }),
        &[id(2), id(3)],
    );
    tree.set_root(Some(id(1)));
    tree.compute(Constraints::loose(), &measurer);

    assert_rect_approx(
        tree.geometry(id(2)).unwrap().rect,
        Rect::new(0.0, 0.0, 110.0, 20.0),
        "single-line text",
    );
    assert_rect_approx(
        tree.geometry(id(3)).unwrap().rect,
        Rect::new(0.0, 25.0, 110.0, 60.0),
        "multi-line text with explicit newlines",
    );
    assert_rect_approx(
        tree.geometry(id(1)).unwrap().rect,
        Rect::new(0.0, 0.0, 110.0, 85.0),
        "container wraps both text leaves",
    );
}

#[test]
fn text_auto_wraps_under_constrained_container_width_and_handles_narrow_bounds() {
    let mut tree = LayoutTree::new();
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);

    // Container width 80 with 10px horizontal padding -> 60px content width (6 chars/line)
    tree.upsert_leaf(id(2), None, Some("hello world".to_string()));
    tree.upsert_leaf(id(3), None, Some("abcdefghij".to_string()));
    tree.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout {
                direction: FlexDirection::Column,
                gap: 4.0,
                ..FlexLayout::column()
            })),
            width: Some(80.0),
            padding: Some(Insets::horizontal(10.0)),
            ..Style::default()
        }),
        &[id(2), id(3)],
    );
    tree.set_root(Some(id(1)));
    tree.compute(Constraints::loose(), &measurer);

    // "hello world" wraps into "hello" (50) + "world" (50) -> 50x40
    assert_rect_approx(
        tree.geometry(id(2)).unwrap().rect,
        Rect::new(10.0, 0.0, 50.0, 40.0),
        "word-wrapped text",
    );
    // "abcdefghij" wraps into 6 + 4 chars -> 60x40
    assert_rect_approx(
        tree.geometry(id(3)).unwrap().rect,
        Rect::new(10.0, 44.0, 60.0, 40.0),
        "char-wrapped long word",
    );
    assert_rect_approx(
        tree.geometry(id(1)).unwrap().rect,
        Rect::new(0.0, 0.0, 80.0, 84.0),
        "container expands vertically for wrapped text",
    );

    // Extremely narrow width (< char_width): must not panic and places 1 char per line
    let mut narrow_tree = LayoutTree::new();
    narrow_tree.upsert_leaf(id(2), None, Some("abc".to_string()));
    narrow_tree.upsert_container(
        id(1),
        Some(Style {
            width: Some(5.0),
            ..Style::default()
        }),
        &[id(2)],
    );
    narrow_tree.set_root(Some(id(1)));
    narrow_tree.compute(Constraints::loose(), &measurer);

    assert_rect_approx(
        narrow_tree.geometry(id(2)).unwrap().rect,
        Rect::new(0.0, 0.0, 10.0, 60.0),
        "narrow text falls back to 1 char per line",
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
                    let lines = (raw_width / limit).ceil();
                    Size::new(limit, lines * scale * 2.0)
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
            ..Style::default()
        }),
        Some("hello".to_string()), // raw_width = 5 * 20 = 100
    );
    tree.upsert_leaf(id(3), Some(fixed_box(30.0, 15.0)), None);
    tree.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            width: Some(50.0),
            ..Style::default()
        }),
        &[id(2), id(3)],
    );
    tree.set_root(Some(id(1)));
    tree.compute(Constraints::loose(), &measurer);

    // At max_width=50: lines = ceil(100 / 50) = 2 -> size = (50, 2 * 40 = 80)
    assert_rect_approx(
        tree.geometry(id(2)).unwrap().rect,
        Rect::new(0.0, 0.0, 50.0, 80.0),
        "custom measured text",
    );
    assert_rect_approx(
        tree.geometry(id(3)).unwrap().rect,
        Rect::new(0.0, 80.0, 30.0, 15.0),
        "sibling positioned below custom measured text",
    );

    let calls = measurer.calls.borrow();
    assert!(
        calls.iter().any(|call| {
            call.text == "hello" && call.font_size == Some(20.0) && call.max_width == Some(50.0)
        }),
        "expected measure call with font_size=Some(20.0) and max_width=Some(50.0), got {:?}",
        *calls
    );
}

// ============================================================================
// Slice 5: Viewport Constraints 重算、Overflow::Clip 布局稳定性与 remove_node
// ============================================================================

#[test]
fn viewport_constraints_tight_bounded_loose_and_resize_recompute_deterministically() {
    let mut tree = LayoutTree::new();
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);

    // Column with a wrapping text leaf and a flex_grow spacer box (base height 20)
    tree.upsert_leaf(id(2), None, Some("hello world".to_string()));
    tree.upsert_leaf(
        id(3),
        Some(Style {
            height: Some(20.0),
            flex_grow: Some(1.0),
            ..Style::default()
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
            ..Style::default()
        }),
        &[id(2), id(3)],
    );
    tree.set_root(Some(id(1)));

    // 1. Tight wide viewport 400x200 -> text stays single line (height 20), spacer takes 180
    tree.compute(Constraints::tight(Size::new(400.0, 200.0)), &measurer);
    assert_rect_approx(
        tree.geometry(id(1)).unwrap().rect,
        Rect::new(0.0, 0.0, 400.0, 200.0),
        "tight 400x200 root",
    );
    assert_rect_approx(
        tree.geometry(id(2)).unwrap().rect,
        Rect::new(0.0, 0.0, 400.0, 20.0),
        "tight 400x200 stretched single-line text",
    );
    assert_rect_approx(
        tree.geometry(id(3)).unwrap().rect,
        Rect::new(0.0, 20.0, 400.0, 180.0),
        "tight 400x200 spacer",
    );

    // 2. Resize to tight narrow viewport 80x200 -> text wraps to 2 lines (height 40), spacer takes 160
    tree.compute(Constraints::tight(Size::new(80.0, 200.0)), &measurer);
    assert_rect_approx(
        tree.geometry(id(1)).unwrap().rect,
        Rect::new(0.0, 0.0, 80.0, 200.0),
        "tight 80x200 root",
    );
    assert_rect_approx(
        tree.geometry(id(2)).unwrap().rect,
        Rect::new(0.0, 0.0, 80.0, 40.0),
        "tight 80x200 wrapped text",
    );
    assert_rect_approx(
        tree.geometry(id(3)).unwrap().rect,
        Rect::new(0.0, 40.0, 80.0, 160.0),
        "tight 80x200 spacer",
    );

    // 3. Switch to bounded(80, 500) -> root shrinks to content (width 50, height 40 + 20 = 60)
    tree.compute(Constraints::bounded(80.0, 500.0), &measurer);
    assert_rect_approx(
        tree.geometry(id(1)).unwrap().rect,
        Rect::new(0.0, 0.0, 50.0, 60.0),
        "bounded 80x500 root shrinks to wrapped content",
    );
    assert_rect_approx(
        tree.geometry(id(2)).unwrap().rect,
        Rect::new(0.0, 0.0, 50.0, 40.0),
        "bounded 80x500 wrapped text",
    );
    assert_rect_approx(
        tree.geometry(id(3)).unwrap().rect,
        Rect::new(0.0, 40.0, 50.0, 20.0),
        "bounded 80x500 spacer at min_height",
    );

    // 4. Switch to loose() -> previous tight/bounded constraints do not leak; text returns to 110x20
    tree.compute(Constraints::loose(), &measurer);
    assert_rect_approx(
        tree.geometry(id(1)).unwrap().rect,
        Rect::new(0.0, 0.0, 110.0, 40.0),
        "loose root restores natural unconstrained size",
    );
    assert_rect_approx(
        tree.geometry(id(2)).unwrap().rect,
        Rect::new(0.0, 0.0, 110.0, 20.0),
        "loose text single line",
    );
    assert_rect_approx(
        tree.geometry(id(3)).unwrap().rect,
        Rect::new(0.0, 20.0, 110.0, 20.0),
        "loose spacer",
    );
}

#[test]
fn overflow_clip_containers_keep_layout_stable_with_oversized_children() {
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);

    // 1. Fixed-size Overflow::Clip container with oversized child does not push sibling
    let mut tree = LayoutTree::new();
    tree.upsert_leaf(id(3), Some(fixed_box(240.0, 120.0)), None);
    tree.upsert_container(
        id(2),
        Some(Style {
            width: Some(100.0),
            height: Some(50.0),
            overflow: Some(Overflow::Clip),
            ..Style::default()
        }),
        &[id(3)],
    );
    tree.upsert_leaf(id(4), Some(fixed_box(100.0, 30.0)), None);
    tree.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            ..Style::default()
        }),
        &[id(2), id(4)],
    );
    tree.set_root(Some(id(1)));
    tree.compute(Constraints::loose(), &measurer);

    assert_rect_approx(
        tree.geometry(id(2)).unwrap().rect,
        Rect::new(0.0, 0.0, 100.0, 50.0),
        "fixed clip container",
    );
    assert_rect_approx(
        tree.geometry(id(4)).unwrap().rect,
        Rect::new(0.0, 50.0, 100.0, 30.0),
        "sibling unaffected by clipped overflow",
    );

    // 2. Flexible Overflow::Clip pane in Row does not blow past parent bounds
    let mut flex_clip_tree = LayoutTree::new();
    flex_clip_tree.upsert_leaf(id(3), Some(fixed_box(500.0, 30.0)), None);
    flex_clip_tree.upsert_container(
        id(2),
        Some(Style {
            flex_grow: Some(1.0),
            overflow: Some(Overflow::Clip),
            ..Style::default()
        }),
        &[id(3)],
    );
    flex_clip_tree.upsert_leaf(
        id(4),
        Some(Style {
            width: Some(60.0),
            height: Some(30.0),
            flex_shrink: Some(0.0),
            ..Style::default()
        }),
        None,
    );
    flex_clip_tree.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::row())),
            width: Some(200.0),
            height: Some(40.0),
            ..Style::default()
        }),
        &[id(2), id(4)],
    );
    flex_clip_tree.set_root(Some(id(1)));
    flex_clip_tree.compute(Constraints::loose(), &measurer);

    assert_rect_approx(
        flex_clip_tree.geometry(id(2)).unwrap().rect,
        Rect::new(0.0, 0.0, 140.0, 30.0),
        "flex clip container stays within 140px",
    );
    assert_rect_approx(
        flex_clip_tree.geometry(id(4)).unwrap().rect,
        Rect::new(140.0, 0.0, 60.0, 30.0),
        "trailing button stays anchored at x=140",
    );
}

#[test]
fn remove_node_cleans_up_state_and_recomputes_parent_layout() {
    let mut tree = LayoutTree::new();
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);
    assert!(tree.is_empty());

    tree.upsert_leaf(id(2), Some(fixed_box(50.0, 20.0)), None);
    tree.upsert_leaf(id(3), Some(fixed_box(50.0, 20.0)), None);
    tree.upsert_leaf(id(4), Some(fixed_box(50.0, 20.0)), None);
    tree.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::row())),
            ..Style::default()
        }),
        &[id(2), id(3), id(4)],
    );
    tree.set_root(Some(id(1)));
    assert_eq!(tree.len(), 4);
    assert_eq!(tree.root(), Some(id(1)));

    tree.compute(Constraints::loose(), &measurer);
    assert_rect_approx(
        tree.geometry(id(1)).unwrap().rect,
        Rect::new(0.0, 0.0, 150.0, 20.0),
        "initial row width",
    );
    assert_rect_approx(
        tree.geometry(id(4)).unwrap().rect,
        Rect::new(100.0, 0.0, 50.0, 20.0),
        "initial third child",
    );

    // Removing middle child should dirty parent and immediately shrink row on recompute
    tree.remove_node(id(3));
    assert_eq!(tree.len(), 3);
    assert_eq!(tree.geometry(id(3)), None);

    tree.compute(Constraints::loose(), &measurer);
    assert_rect_approx(
        tree.geometry(id(1)).unwrap().rect,
        Rect::new(0.0, 0.0, 100.0, 20.0),
        "row width after removing middle child",
    );
    assert_rect_approx(
        tree.geometry(id(4)).unwrap().rect,
        Rect::new(50.0, 0.0, 50.0, 20.0),
        "third child shifts left",
    );

    // Removing root clears root and yields no geometries
    tree.remove_node(id(1));
    assert_eq!(tree.root(), None);
    tree.compute(Constraints::loose(), &measurer);
    assert_eq!(tree.geometry(id(1)), None);
    assert_eq!(tree.geometry(id(2)), None);

    // Ensure ComputedGeometry helper methods work end-to-end
    let g = ComputedGeometry::new(Rect::new(10.0, 20.0, 30.0, 40.0));
    assert_eq!(g.position(), Point::new(10.0, 20.0));
    assert_eq!(g.size(), Size::new(30.0, 40.0));
    assert!(g.contains(Point::new(25.0, 35.0)));
}

#[test]
fn stack_root_under_tight_viewport_and_wrapping_text_and_reverse_upsert_order() {
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);

    // 1. Root Stack without explicit size under tight viewport, inserted parent-before-child
    let mut tight_stack = LayoutTree::new();
    tight_stack.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Stack(StackLayout {
                align: StackAlign::BottomEnd,
            })),
            padding: Some(Insets::all(10.0)),
            ..Style::default()
        }),
        &[id(2), id(3)],
    );
    tight_stack.upsert_leaf(id(2), Some(fixed_box(100.0, 50.0)), None);
    tight_stack.upsert_leaf(id(3), Some(fixed_box(60.0, 30.0)), None);
    tight_stack.set_root(Some(id(1)));
    tight_stack.compute(Constraints::tight(Size::new(300.0, 200.0)), &measurer);

    assert_rect_approx(
        tight_stack.geometry(id(1)).unwrap().rect,
        Rect::new(0.0, 0.0, 300.0, 200.0),
        "tight root stack",
    );
    assert_rect_approx(
        tight_stack.geometry(id(2)).unwrap().rect,
        Rect::new(190.0, 140.0, 100.0, 50.0),
        "tight root stack child 1 at BottomEnd",
    );
    assert_rect_approx(
        tight_stack.geometry(id(3)).unwrap().rect,
        Rect::new(230.0, 160.0, 60.0, 30.0),
        "tight root stack child 2 overlapping at BottomEnd",
    );

    // 2. Fixed-width auto-height Stack containing wrapped text + badge
    let mut text_stack = LayoutTree::new();
    text_stack.upsert_leaf(id(2), None, Some("hello world".to_string()));
    text_stack.upsert_leaf(id(3), Some(fixed_box(20.0, 10.0)), None);
    text_stack.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Stack(StackLayout {
                align: StackAlign::TopEnd,
            })),
            width: Some(80.0),
            padding: Some(Insets::horizontal(10.0)),
            ..Style::default()
        }),
        &[id(2), id(3)],
    );
    text_stack.set_root(Some(id(1)));
    text_stack.compute(Constraints::loose(), &measurer);

    assert_rect_approx(
        text_stack.geometry(id(1)).unwrap().rect,
        Rect::new(0.0, 0.0, 80.0, 40.0),
        "fixed-width auto-height stack with wrapped text",
    );
    assert_rect_approx(
        text_stack.geometry(id(2)).unwrap().rect,
        Rect::new(20.0, 0.0, 50.0, 40.0),
        "wrapped text aligned TopEnd inside 60px inner width",
    );
    assert_rect_approx(
        text_stack.geometry(id(3)).unwrap().rect,
        Rect::new(50.0, 0.0, 20.0, 10.0),
        "badge aligned TopEnd inside 60px inner width",
    );

    // 3. Fixed-size Stack with oversized child + Overflow::Clip keeps container box intact
    let mut clip_stack = LayoutTree::new();
    clip_stack.upsert_leaf(id(2), Some(fixed_box(200.0, 100.0)), None);
    clip_stack.upsert_container(
        id(1),
        Some(Style {
            layout: Some(LayoutMode::Stack(StackLayout {
                align: StackAlign::Center,
            })),
            width: Some(100.0),
            height: Some(60.0),
            overflow: Some(Overflow::Clip),
            ..Style::default()
        }),
        &[id(2)],
    );
    clip_stack.set_root(Some(id(1)));
    clip_stack.compute(Constraints::loose(), &measurer);

    assert_rect_approx(
        clip_stack.geometry(id(1)).unwrap().rect,
        Rect::new(0.0, 0.0, 100.0, 60.0),
        "fixed clip stack retains size",
    );
    assert_rect_approx(
        clip_stack.geometry(id(2)).unwrap().rect,
        Rect::new(-50.0, -20.0, 200.0, 100.0),
        "oversized child centered relative to fixed stack bounds",
    );
}

#[test]
fn changing_root_restores_previous_root_original_style() {
    let mut tree = LayoutTree::new();
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);

    // Initially node 1 is root with natural size 50x20, forced to 400x300 via tight constraints
    tree.upsert_leaf(id(1), Some(fixed_box(50.0, 20.0)), None);
    tree.set_root(Some(id(1)));
    tree.compute(Constraints::tight(Size::new(400.0, 300.0)), &measurer);
    assert_rect_approx(
        tree.geometry(id(1)).unwrap().rect,
        Rect::new(0.0, 0.0, 400.0, 300.0),
        "old root under tight constraints",
    );

    // Now wrap node 1 inside a new root container 2 under loose constraints
    tree.upsert_container(
        id(2),
        Some(Style {
            layout: Some(LayoutMode::Flex(FlexLayout::column())),
            ..Style::default()
        }),
        &[id(1)],
    );
    tree.set_root(Some(id(2)));
    tree.compute(Constraints::loose(), &measurer);

    assert_rect_approx(
        tree.geometry(id(1)).unwrap().rect,
        Rect::new(0.0, 0.0, 50.0, 20.0),
        "demoted old root restores original 50x20 size",
    );
    assert_rect_approx(
        tree.geometry(id(2)).unwrap().rect,
        Rect::new(0.0, 0.0, 50.0, 20.0),
        "new root wraps demoted node",
    );
}

#[test]
fn text_wrapping_respects_explicit_width_even_with_larger_max_width() {
    let mut tree = LayoutTree::new();
    let measurer = MonospaceTextMeasurer::fixed(10.0, 20.0);

    // 8 chars = 80px unwrapped; explicit width=40px with larger max_width=200px must wrap to 2 lines (height=40px).
    tree.upsert_leaf(
        id(1),
        Some(Style {
            width: Some(40.0),
            max_width: Some(200.0),
            ..Style::default()
        }),
        Some("abcdefgh".to_string()),
    );
    tree.set_root(Some(id(1)));
    tree.compute(Constraints::loose(), &measurer);

    assert_rect_approx(
        tree.geometry(id(1)).unwrap().rect,
        Rect::new(0.0, 0.0, 40.0, 40.0),
        "explicit width wraps text even when max_width is wider",
    );
}

#[test]
fn swapping_text_measurer_recomputes_text_geometry_under_same_constraints() {
    let mut tree = LayoutTree::new();
    tree.upsert_leaf(id(1), None, Some("hello".to_string()));
    tree.set_root(Some(id(1)));

    let narrow = MonospaceTextMeasurer::fixed(10.0, 16.0);
    let wide = MonospaceTextMeasurer::fixed(20.0, 32.0);

    tree.compute(Constraints::loose(), &narrow);
    assert_rect_approx(
        tree.geometry(id(1)).unwrap().rect,
        Rect::new(0.0, 0.0, 50.0, 16.0),
        "first measurer dimensions",
    );

    tree.compute(Constraints::loose(), &wide);
    assert_rect_approx(
        tree.geometry(id(1)).unwrap().rect,
        Rect::new(0.0, 0.0, 100.0, 32.0),
        "swapped measurer recomputes dimensions",
    );
}
