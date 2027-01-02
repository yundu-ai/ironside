use ironside_core::geometry::{Insets, Size};
use ironside_core::style::{
    Border, BorderSides, BorderStyle, Color, FlexAlign, FlexDirection, FlexLayout, FlexWrap,
    GridLayout, GridTrack, GridTrackMax, LayoutDirection, LayoutMode, MarginAuto, Overflow,
    StackAlign, Style,
};

use super::super::geometry::Constraints;
use super::helpers::{map_cross_align, map_main_align, map_stack_align};
use super::{
    constraints_to_available_space, to_root_taffy_style, to_taffy_style,
    to_taffy_style_with_direction,
};

#[test]
fn dimension_and_box_spacing_mappings_use_taffy_016_compact_types() {
    let style = Style {
        width: Some(120.0),
        height: None,
        min_width: Some(40.0),
        min_height: None,
        max_width: Some(300.0),
        max_height: Some(200.0),
        padding: Some(Insets {
            top: 4.0,
            right: 8.0,
            bottom: 12.0,
            left: 16.0,
        }),
        margin: Some(Insets::all(6.0)),
        layout: Some(LayoutMode::Flex(FlexLayout {
            direction: FlexDirection::Row,
            main_align: FlexAlign::SpaceBetween,
            cross_align: FlexAlign::Center,
            gap: 10.0,
        })),
        ..Style::empty()
    };

    let mapped = to_taffy_style(Some(&style), false);
    assert_eq!(mapped.size.width, taffy::Dimension::length(120.0));
    assert_eq!(mapped.size.height, taffy::Dimension::auto());
    assert_eq!(
        mapped.min_size.width,
        taffy::LengthPercentageAuto::length(40.0)
    );
    assert_eq!(mapped.min_size.height, taffy::LengthPercentageAuto::auto());
    assert_eq!(
        mapped.max_size.width,
        taffy::LengthPercentageAuto::length(300.0)
    );
    assert_eq!(
        mapped.max_size.height,
        taffy::LengthPercentageAuto::length(200.0)
    );
    assert_eq!(mapped.padding.left, taffy::LengthPercentage::length(16.0));
    assert_eq!(mapped.padding.top, taffy::LengthPercentage::length(4.0));
    assert_eq!(mapped.margin.left, taffy::LengthPercentageAuto::length(6.0));
    assert_eq!(mapped.gap.width, taffy::LengthPercentage::length(10.0));
    assert_eq!(mapped.gap.height, taffy::LengthPercentage::length(10.0));
}

#[test]
fn dom_style_percent_wrap_basis_align_self_aspect_and_grid_span_mappings() {
    let style = Style {
        width_percent: Some(50.0),
        height_percent: Some(25.0),
        flex_wrap: Some(FlexWrap::WrapReverse),
        flex_basis: Some(80.0),
        align_self: Some(FlexAlign::End),
        aspect_ratio: Some(2.0),
        grid_column_span: Some(3),
        grid_row_span: Some(2),
        ..Style::empty()
    };

    let mapped = to_taffy_style(Some(&style), false);
    assert_eq!(mapped.size.width, taffy::Dimension::percent(0.5));
    assert_eq!(mapped.size.height, taffy::Dimension::percent(0.25));
    assert_eq!(mapped.flex_wrap, taffy::FlexWrap::WrapReverse);
    assert_eq!(mapped.flex_basis, taffy::Dimension::length(80.0));
    assert_eq!(mapped.align_self, Some(taffy::AlignSelf::FLEX_END));
    assert_eq!(mapped.aspect_ratio, Some(2.0));
    assert_eq!(mapped.grid_column, taffy::prelude::span(3));
    assert_eq!(mapped.grid_row, taffy::prelude::span(2));

    let in_stack = to_taffy_style(Some(&style), true);
    assert_eq!(in_stack.grid_column, taffy::prelude::line(1));
    assert_eq!(in_stack.grid_row, taffy::prelude::line(1));

    let invalid_ratio = Style {
        aspect_ratio: Some(-1.0),
        ..Style::empty()
    };
    assert_eq!(
        to_taffy_style(Some(&invalid_ratio), false).aspect_ratio,
        None
    );
}

#[test]
fn flex_and_stack_alignment_mappings_preserve_semantics() {
    assert_eq!(
        map_main_align(FlexAlign::Start),
        taffy::JustifyContent::FLEX_START
    );
    assert_eq!(
        map_main_align(FlexAlign::Center),
        taffy::JustifyContent::CENTER
    );
    assert_eq!(
        map_main_align(FlexAlign::End),
        taffy::JustifyContent::FLEX_END
    );
    assert_eq!(
        map_main_align(FlexAlign::Stretch),
        taffy::JustifyContent::STRETCH
    );
    assert_eq!(
        map_main_align(FlexAlign::SpaceBetween),
        taffy::JustifyContent::SPACE_BETWEEN
    );
    assert_eq!(
        map_main_align(FlexAlign::SpaceAround),
        taffy::JustifyContent::SPACE_AROUND
    );

    assert_eq!(
        map_cross_align(FlexAlign::Start),
        taffy::AlignItems::FLEX_START
    );
    assert_eq!(
        map_cross_align(FlexAlign::Center),
        taffy::AlignItems::CENTER
    );
    assert_eq!(map_cross_align(FlexAlign::End), taffy::AlignItems::FLEX_END);
    assert_eq!(
        map_cross_align(FlexAlign::Stretch),
        taffy::AlignItems::STRETCH
    );
    assert_eq!(
        map_cross_align(FlexAlign::SpaceBetween),
        taffy::AlignItems::FLEX_START
    );
    assert_eq!(
        map_cross_align(FlexAlign::SpaceAround),
        taffy::AlignItems::FLEX_START
    );

    assert_eq!(
        map_stack_align(StackAlign::TopStart),
        (taffy::AlignItems::START, taffy::AlignItems::START)
    );
    assert_eq!(
        map_stack_align(StackAlign::Center),
        (taffy::AlignItems::CENTER, taffy::AlignItems::CENTER)
    );
    assert_eq!(
        map_stack_align(StackAlign::BottomEnd),
        (taffy::AlignItems::END, taffy::AlignItems::END)
    );
}

#[test]
fn root_constraint_merging_handles_tight_and_bounded_clamping() {
    let base = Style {
        min_width: Some(50.0),
        max_width: Some(500.0),
        min_height: Some(300.0),
        max_height: Some(600.0),
        ..Style::empty()
    };

    let tight = to_root_taffy_style(Some(&base), Constraints::tight(Size::new(200.0, 150.0)));
    assert_eq!(tight.size.width, taffy::Dimension::length(200.0));
    assert_eq!(
        tight.min_size.width,
        taffy::LengthPercentageAuto::length(200.0)
    );
    assert_eq!(
        tight.max_size.width,
        taffy::LengthPercentageAuto::length(200.0)
    );
    assert_eq!(tight.size.height, taffy::Dimension::length(150.0));

    let ranged = to_root_taffy_style(
        Some(&base),
        Constraints {
            min_width: 80.0,
            max_width: 400.0,
            min_height: 0.0,
            max_height: 250.0,
        },
    );
    assert_eq!(
        ranged.min_size.width,
        taffy::LengthPercentageAuto::length(80.0)
    );
    assert_eq!(
        ranged.max_size.width,
        taffy::LengthPercentageAuto::length(400.0)
    );
    assert_eq!(
        ranged.min_size.height,
        taffy::LengthPercentageAuto::length(250.0)
    );
    assert_eq!(
        ranged.max_size.height,
        taffy::LengthPercentageAuto::length(250.0)
    );
}

#[test]
fn border_and_border_sides_map_into_taffy_border_rect() {
    let solid = |width| Border {
        width,
        color: Color::black(),
        style: BorderStyle::Solid,
    };

    let uniform = Style {
        border: Some(solid(3.0)),
        ..Style::empty()
    };
    let mapped = to_taffy_style(Some(&uniform), false);
    assert_eq!(mapped.border.top, taffy::LengthPercentage::length(3.0));
    assert_eq!(mapped.border.right, taffy::LengthPercentage::length(3.0));
    assert_eq!(mapped.border.bottom, taffy::LengthPercentage::length(3.0));
    assert_eq!(mapped.border.left, taffy::LengthPercentage::length(3.0));

    let mixed = Style {
        border: Some(solid(2.0)),
        border_sides: Some(BorderSides {
            top: Some(solid(6.0)),
            right: None,
            bottom: Some(solid(-4.0)),
            left: Some(solid(f32::NAN)),
        }),
        ..Style::empty()
    };
    let mapped_mixed = to_taffy_style(Some(&mixed), false);
    assert_eq!(
        mapped_mixed.border.top,
        taffy::LengthPercentage::length(6.0)
    );
    assert_eq!(
        mapped_mixed.border.right,
        taffy::LengthPercentage::length(2.0)
    );
    assert_eq!(
        mapped_mixed.border.bottom,
        taffy::LengthPercentage::length(0.0)
    );
    assert_eq!(
        mapped_mixed.border.left,
        taffy::LengthPercentage::length(0.0)
    );
}

#[test]
fn independent_overflow_axes_margin_auto_and_percentages_map_accurately() {
    let style = Style {
        min_width_percent: Some(20.0),
        max_height_percent: Some(80.0),
        padding_percent: Some(Insets::new(5.0, 10.0, 15.0, 20.0)),
        margin: Some(Insets::vertical(8.0)),
        margin_auto: Some(MarginAuto::horizontal()),
        overflow: Some(Overflow::Clip),
        overflow_x: Some(Overflow::Visible),
        overflow_y: Some(Overflow::Scroll),
        ..Style::empty()
    };

    let mapped = to_taffy_style(Some(&style), false);
    assert_eq!(
        mapped.min_size.width,
        taffy::LengthPercentageAuto::percent(0.2)
    );
    assert_eq!(
        mapped.max_size.height,
        taffy::LengthPercentageAuto::percent(0.8)
    );
    assert_eq!(mapped.padding.top, taffy::LengthPercentage::percent(0.05));
    assert_eq!(mapped.padding.right, taffy::LengthPercentage::percent(0.1));
    assert_eq!(
        mapped.padding.bottom,
        taffy::LengthPercentage::percent(0.15)
    );
    assert_eq!(mapped.padding.left, taffy::LengthPercentage::percent(0.2));
    assert_eq!(mapped.margin.top, taffy::LengthPercentageAuto::length(8.0));
    assert_eq!(
        mapped.margin.bottom,
        taffy::LengthPercentageAuto::length(8.0)
    );
    assert_eq!(mapped.margin.left, taffy::LengthPercentageAuto::auto());
    assert_eq!(mapped.margin.right, taffy::LengthPercentageAuto::auto());
    assert_eq!(mapped.overflow.x, taffy::Overflow::Visible);
    assert_eq!(mapped.overflow.y, taffy::Overflow::Scroll);
}

#[test]
fn flex_reverse_alignments_grid_tracks_and_rtl_direction_mappings() {
    assert_eq!(
        map_main_align(FlexAlign::SpaceEvenly),
        taffy::JustifyContent::SPACE_EVENLY
    );
    assert_eq!(
        map_cross_align(FlexAlign::Baseline),
        taffy::AlignItems::BASELINE
    );
    assert_eq!(
        map_cross_align(FlexAlign::SpaceEvenly),
        taffy::AlignItems::FLEX_START
    );

    let flex_style = Style {
        layout: Some(LayoutMode::Flex(FlexLayout {
            direction: FlexDirection::RowReverse,
            main_align: FlexAlign::SpaceEvenly,
            cross_align: FlexAlign::Baseline,
            gap: 4.0,
        })),
        direction: Some(LayoutDirection::Rtl),
        align_self: Some(FlexAlign::Baseline),
        ..Style::empty()
    };
    let mapped_flex = to_taffy_style(Some(&flex_style), false);
    assert_eq!(mapped_flex.flex_direction, taffy::FlexDirection::RowReverse);
    assert_eq!(mapped_flex.direction, taffy::Direction::Rtl);
    assert_eq!(mapped_flex.align_self, Some(taffy::AlignSelf::BASELINE));

    let inherited = to_taffy_style_with_direction(None, false, LayoutDirection::Rtl);
    assert_eq!(inherited.direction, taffy::Direction::Rtl);

    let grid_style = Style {
        layout: Some(LayoutMode::Grid(GridLayout {
            columns: vec![
                GridTrack::MinMax {
                    min_px: 80.0,
                    max: GridTrackMax::Fr(1.0),
                },
                GridTrack::AutoFit { min_px: 100.0 },
                GridTrack::AutoFill { min_px: 120.0 },
            ],
            rows: vec![GridTrack::MinMax {
                min_px: 40.0,
                max: GridTrackMax::Px(90.0),
            }],
            column_gap: 8.0,
            row_gap: 6.0,
        })),
        ..Style::empty()
    };
    let mapped_grid = to_taffy_style(Some(&grid_style), false);
    assert_eq!(mapped_grid.grid_template_columns.len(), 3);
    assert_eq!(mapped_grid.grid_template_rows.len(), 1);
}

#[test]
fn logical_padding_margin_inset_border_and_inherit_resolve_by_direction() {
    let start_border = Border {
        width: 4.0,
        color: Color::rgb(255, 0, 0),
        style: BorderStyle::Solid,
    };
    let end_border = Border {
        width: 1.0,
        color: Color::rgb(0, 0, 255),
        style: BorderStyle::Solid,
    };
    let style = Style::new()
        .direction_inherit()
        .padding_start(16.0)
        .padding_end(4.0)
        .margin_start(12.0)
        .margin_end(2.0)
        .inset_start(20.0)
        .inset_end(6.0)
        .border_start(start_border)
        .border_end(end_border);

    let ltr = to_taffy_style_with_direction(Some(&style), false, LayoutDirection::Ltr);
    assert_eq!(ltr.direction, taffy::Direction::Ltr);
    assert_eq!(ltr.padding.left, taffy::LengthPercentage::length(16.0));
    assert_eq!(ltr.padding.right, taffy::LengthPercentage::length(4.0));
    assert_eq!(ltr.margin.left, taffy::LengthPercentageAuto::length(12.0));
    assert_eq!(ltr.margin.right, taffy::LengthPercentageAuto::length(2.0));
    assert_eq!(ltr.inset.left, taffy::LengthPercentageAuto::length(20.0));
    assert_eq!(ltr.inset.right, taffy::LengthPercentageAuto::length(6.0));
    assert_eq!(ltr.border.left, taffy::LengthPercentage::length(4.0));
    assert_eq!(ltr.border.right, taffy::LengthPercentage::length(1.0));

    let rtl = to_taffy_style_with_direction(Some(&style), false, LayoutDirection::Rtl);
    assert_eq!(rtl.direction, taffy::Direction::Rtl);
    assert_eq!(rtl.padding.right, taffy::LengthPercentage::length(16.0));
    assert_eq!(rtl.padding.left, taffy::LengthPercentage::length(4.0));
    assert_eq!(rtl.margin.right, taffy::LengthPercentageAuto::length(12.0));
    assert_eq!(rtl.margin.left, taffy::LengthPercentageAuto::length(2.0));
    assert_eq!(rtl.inset.right, taffy::LengthPercentageAuto::length(20.0));
    assert_eq!(rtl.inset.left, taffy::LengthPercentageAuto::length(6.0));
    assert_eq!(rtl.border.right, taffy::LengthPercentage::length(4.0));
    assert_eq!(rtl.border.left, taffy::LengthPercentage::length(1.0));

    // Explicit physical insets remain unmirrored even under RTL (e.g. code gutters).
    let physical_only = Style {
        padding: Some(Insets::new(0.0, 4.0, 0.0, 24.0)),
        ..Style::empty()
    };
    let rtl_phys = to_taffy_style_with_direction(Some(&physical_only), false, LayoutDirection::Rtl);
    assert_eq!(rtl_phys.padding.left, taffy::LengthPercentage::length(24.0));
    assert_eq!(rtl_phys.padding.right, taffy::LengthPercentage::length(4.0));
}

#[test]
fn non_finite_style_floats_are_sanitized_and_layout_produces_finite_rects() {
    let hostile = Style {
        width: Some(f32::NAN),
        height: Some(f32::INFINITY),
        min_width: Some(f32::NEG_INFINITY),
        min_height: Some(f32::NAN),
        max_width: Some(f32::INFINITY),
        max_height: Some(f32::NAN),
        padding: Some(Insets::new(
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            -5.0,
        )),
        margin: Some(Insets::new(
            f32::NAN,
            f32::INFINITY,
            f32::NEG_INFINITY,
            -8.0,
        )),
        flex_grow: Some(f32::NAN),
        flex_shrink: Some(f32::INFINITY),
        flex_basis: Some(f32::INFINITY),
        layout: Some(LayoutMode::Flex(FlexLayout {
            direction: FlexDirection::Row,
            main_align: FlexAlign::Start,
            cross_align: FlexAlign::Start,
            gap: f32::INFINITY,
        })),
        ..Style::empty()
    };

    let mapped = to_taffy_style(Some(&hostile), false);
    assert_eq!(mapped.size.width, taffy::Dimension::auto());
    assert_eq!(mapped.size.height, taffy::Dimension::auto());
    assert_eq!(mapped.min_size.width, taffy::LengthPercentageAuto::auto());
    assert_eq!(mapped.max_size.width, taffy::LengthPercentageAuto::auto());
    assert_eq!(mapped.padding, taffy::Rect::zero());
    assert_eq!(mapped.margin.top, taffy::LengthPercentageAuto::length(0.0));
    assert_eq!(
        mapped.margin.right,
        taffy::LengthPercentageAuto::length(0.0)
    );
    assert_eq!(
        mapped.margin.bottom,
        taffy::LengthPercentageAuto::length(0.0)
    );
    assert_eq!(
        mapped.margin.left,
        taffy::LengthPercentageAuto::length(-8.0)
    );
    assert_eq!(mapped.flex_grow, 0.0);
    assert_eq!(mapped.flex_shrink, 1.0);
    assert_eq!(mapped.gap.width, taffy::LengthPercentage::length(0.0));

    let neg_flex = to_taffy_style(
        Some(&Style {
            flex_grow: Some(-3.0),
            flex_shrink: Some(-2.0),
            ..Style::empty()
        }),
        false,
    );
    assert_eq!(neg_flex.flex_grow, 0.0);
    assert_eq!(neg_flex.flex_shrink, 0.0);

    let mut tree: taffy::TaffyTree<()> = taffy::TaffyTree::new();
    let child = tree.new_leaf(mapped).expect("child leaf");
    let constraints = Constraints::tight(Size::new(320.0, 240.0));
    let root_style = to_root_taffy_style(Some(&hostile), constraints);
    let root = tree.new_with_children(root_style, &[child]).expect("root");
    tree.compute_layout(root, constraints_to_available_space(constraints))
        .expect("compute layout");
    for node in [root, child] {
        let layout = tree.layout(node).expect("node layout");
        assert!(layout.location.x.is_finite());
        assert!(layout.location.y.is_finite());
        assert!(layout.size.width.is_finite());
        assert!(layout.size.height.is_finite());
    }
}
