use ironside_core::geometry::Insets;
use ironside_core::style::{
    FlexAlign, FlexDirection, FlexLayout, GridLayout, GridTrack, LayoutMode, Overflow, Position,
    StackAlign, StackLayout, Style,
};
use taffy::prelude as tp;

use super::geometry::Constraints;

pub(crate) fn is_stack_layout(style: Option<&Style>) -> bool {
    matches!(
        style.and_then(|s| s.layout.as_ref()),
        Some(LayoutMode::Stack(_))
    )
}

pub(crate) fn to_taffy_style(style: Option<&Style>, parent_is_stack: bool) -> taffy::Style {
    let mut taffy_style = taffy::Style::default();

    let mode = style
        .and_then(|s| s.layout.as_ref())
        .cloned()
        .unwrap_or_default();

    if let Some(s) = style {
        taffy_style.size = taffy::Size {
            width: opt_dimension(s.width),
            height: opt_dimension(s.height),
        };
        taffy_style.min_size = taffy::Size {
            width: opt_length_auto(s.min_width),
            height: opt_length_auto(s.min_height),
        };
        taffy_style.max_size = taffy::Size {
            width: opt_length_auto(s.max_width),
            height: opt_length_auto(s.max_height),
        };
        taffy_style.padding = map_padding(s.padding);
        taffy_style.margin = map_margin(s.margin);
        taffy_style.flex_grow = s.flex_grow.unwrap_or(0.0);
        taffy_style.flex_shrink = s.flex_shrink.unwrap_or(1.0);
        taffy_style.overflow = map_overflow(s.overflow);
        if let Some(pos) = s.position {
            taffy_style.position = match pos {
                Position::Relative => taffy::Position::Relative,
                Position::Absolute => taffy::Position::Absolute,
            };
        }
        if let Some(inset) = s.inset {
            taffy_style.inset = taffy::Rect {
                top: opt_length_auto(inset.top),
                right: opt_length_auto(inset.right),
                bottom: opt_length_auto(inset.bottom),
                left: opt_length_auto(inset.left),
            };
        }
    }

    match mode {
        LayoutMode::Flex(flex) => apply_flex_layout(&mut taffy_style, &flex),
        LayoutMode::Stack(stack) => apply_stack_layout(&mut taffy_style, stack),
        LayoutMode::Grid(grid) => apply_grid_layout(&mut taffy_style, &grid),
    }

    // Taffy has no Stack mode; emulate it with a 1x1 Grid and pin all children to cell (1, 1) so they overlap.
    if parent_is_stack {
        taffy_style.grid_column = tp::line(1);
        taffy_style.grid_row = tp::line(1);
    }

    taffy_style
}

pub(crate) fn to_root_taffy_style(style: Option<&Style>, constraints: Constraints) -> taffy::Style {
    let mut taffy_style = to_taffy_style(style, false);

    apply_axis_constraints(
        &mut taffy_style.size.width,
        &mut taffy_style.min_size.width,
        &mut taffy_style.max_size.width,
        constraints.min_width,
        constraints.max_width,
    );
    apply_axis_constraints(
        &mut taffy_style.size.height,
        &mut taffy_style.min_size.height,
        &mut taffy_style.max_size.height,
        constraints.min_height,
        constraints.max_height,
    );

    if is_stack_layout(style) {
        update_stack_tracks(&mut taffy_style);
    }

    taffy_style
}

pub(crate) fn constraints_to_available_space(
    constraints: Constraints,
) -> taffy::Size<taffy::AvailableSpace> {
    let width = if constraints.max_width.is_finite() {
        taffy::AvailableSpace::Definite(constraints.max_width.max(0.0))
    } else {
        taffy::AvailableSpace::MaxContent
    };
    let height = if constraints.max_height.is_finite() {
        taffy::AvailableSpace::Definite(constraints.max_height.max(0.0))
    } else {
        taffy::AvailableSpace::MaxContent
    };

    taffy::Size { width, height }
}

fn apply_flex_layout(taffy_style: &mut taffy::Style, flex: &FlexLayout) {
    taffy_style.display = taffy::Display::Flex;
    taffy_style.flex_direction = match flex.direction {
        FlexDirection::Row => taffy::FlexDirection::Row,
        FlexDirection::Column => taffy::FlexDirection::Column,
    };
    taffy_style.justify_content = map_main_align(flex.main_align);
    taffy_style.align_items = map_cross_align(flex.cross_align);

    let gap = flex.gap.max(0.0);
    taffy_style.gap = taffy::Size {
        width: taffy::LengthPercentage::length(gap),
        height: taffy::LengthPercentage::length(gap),
    };
}

fn apply_grid_layout(taffy_style: &mut taffy::Style, grid: &GridLayout) {
    taffy_style.display = taffy::Display::Grid;
    taffy_style.grid_template_columns = grid.columns.iter().copied().map(map_grid_track).collect();
    taffy_style.grid_template_rows = grid.rows.iter().copied().map(map_grid_track).collect();
    taffy_style.gap = taffy::Size {
        width: taffy::LengthPercentage::length(grid.column_gap.max(0.0)),
        height: taffy::LengthPercentage::length(grid.row_gap.max(0.0)),
    };
}

fn map_grid_track(track: GridTrack) -> taffy::GridTemplateComponent<String> {
    match track {
        GridTrack::Auto => tp::auto(),
        GridTrack::Px(v) => tp::length(v.max(0.0)),
        GridTrack::Fr(v) => tp::fr(v.max(0.0)),
    }
}

fn apply_stack_layout(taffy_style: &mut taffy::Style, stack: StackLayout) {
    taffy_style.display = taffy::Display::Grid;
    taffy_style.justify_content = taffy::AlignContent::STRETCH;
    taffy_style.align_content = taffy::AlignContent::STRETCH;

    let (justify_items, align_items) = map_stack_align(stack.align);
    taffy_style.justify_items = justify_items;
    taffy_style.align_items = align_items;

    update_stack_tracks(taffy_style);
}

fn update_stack_tracks(taffy_style: &mut taffy::Style) {
    // Taffy Grid needs minmax(0, 1fr) on fixed axes so oversized children do not expand the cell
    // past the container, and auto() on auto axes to shrink-wrap the largest child and wrap text.
    let col_track = if matches!(
        taffy_style.size.width.expand(),
        taffy::ExpandedDimension::Length(_)
    ) {
        tp::minmax(tp::zero(), tp::fr(1.0_f32))
    } else {
        tp::auto()
    };
    let row_track = if matches!(
        taffy_style.size.height.expand(),
        taffy::ExpandedDimension::Length(_)
    ) {
        tp::minmax(tp::zero(), tp::fr(1.0_f32))
    } else {
        tp::auto()
    };

    taffy_style.grid_template_columns = vec![col_track];
    taffy_style.grid_template_rows = vec![row_track];
}

fn apply_axis_constraints(
    size: &mut taffy::Dimension,
    min_size: &mut taffy::LengthPercentageAuto,
    max_size: &mut taffy::LengthPercentageAuto,
    c_min: f32,
    c_max: f32,
) {
    let c_min = if c_min.is_finite() {
        c_min.max(0.0)
    } else {
        0.0
    };
    let c_max = if c_max.is_finite() {
        c_max.max(c_min)
    } else {
        f32::INFINITY
    };

    if c_max.is_finite() && (c_max - c_min).abs() <= f32::EPSILON {
        *size = taffy::Dimension::length(c_min);
        let fixed_bound = taffy::LengthPercentageAuto::length(c_min);
        *min_size = fixed_bound;
        *max_size = fixed_bound;
        return;
    }

    let style_min = length_auto_value(*min_size);
    let style_max = length_auto_value(*max_size);

    if c_min > 0.0 {
        let merged_min = style_min.map_or(c_min, |s| s.max(c_min)).min(c_max);
        *min_size = taffy::LengthPercentageAuto::length(merged_min);
    } else if let Some(s) = style_min {
        *min_size = taffy::LengthPercentageAuto::length(s.min(c_max));
    }

    if c_max.is_finite() {
        let merged_max = style_max.map_or(c_max, |s| s.min(c_max)).max(c_min);
        *max_size = taffy::LengthPercentageAuto::length(merged_max);
    }
}

fn length_auto_value(dim: taffy::LengthPercentageAuto) -> Option<f32> {
    match dim.expand() {
        taffy::ExpandedLengthPercentageAuto::Length(v) => Some(v),
        _ => None,
    }
}

fn opt_dimension(value: Option<f32>) -> taffy::Dimension {
    match value {
        Some(v) => taffy::Dimension::length(v),
        None => taffy::Dimension::auto(),
    }
}

fn opt_length_auto(value: Option<f32>) -> taffy::LengthPercentageAuto {
    match value {
        Some(v) => taffy::LengthPercentageAuto::length(v),
        None => taffy::LengthPercentageAuto::auto(),
    }
}

fn map_padding(padding: Option<Insets<f32>>) -> taffy::Rect<taffy::LengthPercentage> {
    match padding {
        Some(p) => taffy::Rect {
            left: taffy::LengthPercentage::length(p.left),
            right: taffy::LengthPercentage::length(p.right),
            top: taffy::LengthPercentage::length(p.top),
            bottom: taffy::LengthPercentage::length(p.bottom),
        },
        None => taffy::Rect::zero(),
    }
}

fn map_margin(margin: Option<Insets<f32>>) -> taffy::Rect<taffy::LengthPercentageAuto> {
    match margin {
        Some(m) => taffy::Rect {
            left: taffy::LengthPercentageAuto::length(m.left),
            right: taffy::LengthPercentageAuto::length(m.right),
            top: taffy::LengthPercentageAuto::length(m.top),
            bottom: taffy::LengthPercentageAuto::length(m.bottom),
        },
        None => taffy::Rect::zero(),
    }
}

fn map_overflow(overflow: Option<Overflow>) -> taffy::Point<taffy::Overflow> {
    // Map to Taffy's Overflow::Hidden so Taffy sets automatic min-size to 0 and oversized children cannot expand clipped containers.
    let mapped = match overflow.unwrap_or_default() {
        Overflow::Visible => taffy::Overflow::Visible,
        Overflow::Clip => taffy::Overflow::Hidden,
        Overflow::Scroll | Overflow::Auto => taffy::Overflow::Scroll,
    };
    taffy::Point {
        x: mapped,
        y: mapped,
    }
}

fn map_main_align(align: FlexAlign) -> taffy::JustifyContent {
    match align {
        FlexAlign::Start => taffy::JustifyContent::FLEX_START,
        FlexAlign::Center => taffy::JustifyContent::CENTER,
        FlexAlign::End => taffy::JustifyContent::FLEX_END,
        FlexAlign::Stretch => taffy::JustifyContent::STRETCH,
        FlexAlign::SpaceBetween => taffy::JustifyContent::SPACE_BETWEEN,
        FlexAlign::SpaceAround => taffy::JustifyContent::SPACE_AROUND,
    }
}

fn map_cross_align(align: FlexAlign) -> taffy::AlignItems {
    match align {
        FlexAlign::Start => taffy::AlignItems::FLEX_START,
        FlexAlign::Center => taffy::AlignItems::CENTER,
        FlexAlign::End => taffy::AlignItems::FLEX_END,
        FlexAlign::Stretch => taffy::AlignItems::STRETCH,
        // Taffy's AlignItems has no SpaceBetween/SpaceAround semantics; fall back to FLEX_START.
        FlexAlign::SpaceBetween | FlexAlign::SpaceAround => taffy::AlignItems::FLEX_START,
    }
}

fn map_stack_align(align: StackAlign) -> (taffy::AlignItems, taffy::AlignItems) {
    match align {
        StackAlign::TopStart => (taffy::AlignItems::START, taffy::AlignItems::START),
        StackAlign::TopCenter => (taffy::AlignItems::CENTER, taffy::AlignItems::START),
        StackAlign::TopEnd => (taffy::AlignItems::END, taffy::AlignItems::START),
        StackAlign::CenterStart => (taffy::AlignItems::START, taffy::AlignItems::CENTER),
        StackAlign::Center => (taffy::AlignItems::CENTER, taffy::AlignItems::CENTER),
        StackAlign::CenterEnd => (taffy::AlignItems::END, taffy::AlignItems::CENTER),
        StackAlign::BottomStart => (taffy::AlignItems::START, taffy::AlignItems::END),
        StackAlign::BottomCenter => (taffy::AlignItems::CENTER, taffy::AlignItems::END),
        StackAlign::BottomEnd => (taffy::AlignItems::END, taffy::AlignItems::END),
    }
}

#[cfg(test)]
mod tests {
    use ironside_core::geometry::Size;

    use super::*;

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
}
