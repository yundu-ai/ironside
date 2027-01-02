mod helpers;
#[cfg(test)]
mod tests;

use ironside_core::style::{FlexWrap, LayoutDirection, LayoutMode, Position, Style};
use taffy::prelude as tp;

use super::geometry::Constraints;
use helpers::{
    apply_axis_constraints, apply_flex_layout, apply_grid_layout, apply_stack_layout, map_border,
    map_cross_align, map_margin, map_overflow, map_padding, opt_dimension_or_percent,
    opt_length_or_percent_auto, sanitize_non_negative, update_stack_tracks,
};

pub(crate) fn is_stack_layout(style: Option<&Style>) -> bool {
    matches!(
        style.and_then(|s| s.layout.as_ref()),
        Some(LayoutMode::Stack(_))
    )
}

pub(crate) fn to_taffy_style(style: Option<&Style>, parent_is_stack: bool) -> taffy::Style {
    to_taffy_style_with_direction(style, parent_is_stack, LayoutDirection::Ltr)
}

pub(crate) fn to_taffy_style_with_direction(
    style: Option<&Style>,
    parent_is_stack: bool,
    inherited_direction: LayoutDirection,
) -> taffy::Style {
    let mut taffy_style = taffy::Style::default();

    let direction = style
        .and_then(|s| s.direction)
        .unwrap_or(LayoutDirection::Inherit)
        .resolve(inherited_direction);
    taffy_style.direction = match direction {
        LayoutDirection::Rtl => taffy::Direction::Rtl,
        LayoutDirection::Ltr | LayoutDirection::Inherit => taffy::Direction::Ltr,
    };

    let mode = style
        .and_then(|s| s.layout.as_ref())
        .cloned()
        .unwrap_or_default();

    if let Some(s) = style {
        taffy_style.size = taffy::Size {
            width: opt_dimension_or_percent(s.width, s.width_percent),
            height: opt_dimension_or_percent(s.height, s.height_percent),
        };
        taffy_style.min_size = taffy::Size {
            width: opt_length_or_percent_auto(s.min_width, s.min_width_percent),
            height: opt_length_or_percent_auto(s.min_height, s.min_height_percent),
        };
        taffy_style.max_size = taffy::Size {
            width: opt_length_or_percent_auto(s.max_width, s.max_width_percent),
            height: opt_length_or_percent_auto(s.max_height, s.max_height_percent),
        };
        taffy_style.aspect_ratio = s.aspect_ratio.filter(|v| v.is_finite() && *v > 0.0);
        taffy_style.padding = map_padding(s.resolved_padding(direction), s.padding_percent);
        taffy_style.margin = map_margin(
            s.resolved_margin(direction),
            s.margin_percent,
            s.margin_auto,
        );
        taffy_style.border = map_border(s.border, s.resolved_border_sides(direction));
        if let Some(wrap) = s.flex_wrap {
            taffy_style.flex_wrap = match wrap {
                FlexWrap::NoWrap => taffy::FlexWrap::NoWrap,
                FlexWrap::Wrap => taffy::FlexWrap::Wrap,
                FlexWrap::WrapReverse => taffy::FlexWrap::WrapReverse,
            };
        }
        taffy_style.flex_grow = s.flex_grow.map_or(0.0, sanitize_non_negative);
        taffy_style.flex_shrink = s
            .flex_shrink
            .filter(|v| v.is_finite())
            .map_or(1.0, |v| v.max(0.0));
        if let Some(basis) = s.flex_basis.filter(|v| v.is_finite()) {
            taffy_style.flex_basis = taffy::Dimension::length(basis.max(0.0));
        }
        if let Some(align_self) = s.align_self {
            taffy_style.align_self = Some(map_cross_align(align_self));
        }
        taffy_style.overflow = map_overflow(s.overflow, s.overflow_x, s.overflow_y);
        if let Some(pos) = s.position {
            taffy_style.position = match pos {
                Position::Relative | Position::Sticky => taffy::Position::Relative,
                Position::Absolute => taffy::Position::Absolute,
            };
        }
        if !matches!(s.position, Some(Position::Sticky))
            && let Some(inset) = s.resolved_inset(direction)
        {
            taffy_style.inset = taffy::Rect {
                top: opt_length_or_percent_auto(inset.top, None),
                right: opt_length_or_percent_auto(inset.right, None),
                bottom: opt_length_or_percent_auto(inset.bottom, None),
                left: opt_length_or_percent_auto(inset.left, None),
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
    } else if let Some(s) = style {
        if let Some(span) = s.grid_column_span {
            taffy_style.grid_column = tp::span(span.max(1));
        }
        if let Some(span) = s.grid_row_span {
            taffy_style.grid_row = tp::span(span.max(1));
        }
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
