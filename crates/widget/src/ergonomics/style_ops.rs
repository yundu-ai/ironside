//! In-place [`Style`] mutation helpers backing [`super::StyledNode`].
//!
//! Mutating the existing inline style in place prevents chained calls such as
//! `row([...]).justify_between().items_center().gap(12.0)` or `.px(14.0).py(8.0)` from clobbering
//! sibling fields inside `FlexLayout`, `GridLayout`, `Insets`, `Border`, or `StateStyle`.

use ironside_core::component::WidgetNode;
use ironside_core::geometry::{Insets, LogicalInsets};
use ironside_core::style::{
    Border, BorderStyle, Color, FlexAlign, FlexDirection, FlexLayout, GridLayout, GridTrack,
    LayoutMode, StackAlign, StackLayout, Style, TextModifiers,
};

pub(super) fn style_slot_mut(node: &mut WidgetNode) -> Option<&mut Option<Style>> {
    match node {
        WidgetNode::Empty => None,
        WidgetNode::Text { style, .. }
        | WidgetNode::RichText { style, .. }
        | WidgetNode::Container { style, .. }
        | WidgetNode::Placeholder { style, .. }
        | WidgetNode::Image { style, .. }
        | WidgetNode::VectorGraphic { style, .. }
        | WidgetNode::Component { style, .. }
        | WidgetNode::Overlay { style, .. } => Some(style),
    }
}

fn flex_mut(style: &mut Style) -> &mut FlexLayout {
    if !matches!(style.layout, Some(LayoutMode::Flex(_))) {
        style.layout = Some(LayoutMode::Flex(FlexLayout::default()));
    }
    match &mut style.layout {
        Some(LayoutMode::Flex(flex)) => flex,
        _ => unreachable!(),
    }
}

pub(super) fn set_flex_direction(style: &mut Style, direction: FlexDirection) {
    flex_mut(style).direction = direction;
}

pub(super) fn set_flex_main_align(style: &mut Style, align: FlexAlign) {
    flex_mut(style).main_align = align;
}

pub(super) fn set_flex_cross_align(style: &mut Style, align: FlexAlign) {
    flex_mut(style).cross_align = align;
}

pub(super) fn set_gap(style: &mut Style, gap: f32) {
    match &mut style.layout {
        Some(LayoutMode::Flex(flex)) => flex.gap = gap,
        Some(LayoutMode::Grid(grid)) => {
            grid.row_gap = gap;
            grid.column_gap = gap;
        }
        _ => {
            style.layout = Some(LayoutMode::Flex(FlexLayout {
                gap,
                ..FlexLayout::default()
            }));
        }
    }
}

pub(super) fn set_row_gap(style: &mut Style, gap: f32) {
    match &mut style.layout {
        Some(LayoutMode::Grid(grid)) => grid.row_gap = gap,
        Some(LayoutMode::Flex(flex)) => flex.gap = gap,
        _ => {
            style.layout = Some(LayoutMode::Flex(FlexLayout {
                gap,
                ..FlexLayout::default()
            }));
        }
    }
}

pub(super) fn set_col_gap(style: &mut Style, gap: f32) {
    match &mut style.layout {
        Some(LayoutMode::Grid(grid)) => grid.column_gap = gap,
        Some(LayoutMode::Flex(flex)) => flex.gap = gap,
        _ => {
            style.layout = Some(LayoutMode::Flex(FlexLayout {
                gap,
                ..FlexLayout::default()
            }));
        }
    }
}

pub(super) fn set_grid_columns(style: &mut Style, columns: Vec<GridTrack>) {
    match &mut style.layout {
        Some(LayoutMode::Grid(grid)) => grid.columns = columns,
        _ => {
            style.layout = Some(LayoutMode::Grid(GridLayout::columns(columns)));
        }
    }
}

pub(super) fn set_stack(style: &mut Style, align: Option<StackAlign>) {
    match (&mut style.layout, align) {
        (Some(LayoutMode::Stack(stack)), Some(a)) => stack.align = a,
        (Some(LayoutMode::Stack(_)), None) => {}
        (_, Some(a)) => style.layout = Some(LayoutMode::Stack(StackLayout { align: a })),
        (_, None) => style.layout = Some(LayoutMode::Stack(StackLayout::default())),
    }
}

fn clear_logical_x(logical: &mut Option<LogicalInsets<Option<f32>>>) {
    if let Some(l) = logical {
        l.start = None;
        l.end = None;
    }
}

fn clear_logical_y(logical: &mut Option<LogicalInsets<Option<f32>>>) {
    if let Some(l) = logical {
        l.top = None;
        l.bottom = None;
    }
}

fn set_insets_side(
    phys: &mut Option<Insets<f32>>,
    logical: &mut Option<LogicalInsets<Option<f32>>>,
    side: u8,
    v: f32,
) {
    let slot = phys.get_or_insert_with(Insets::zero);
    match side {
        0 => {
            slot.top = v;
            if let Some(l) = logical {
                l.top = None;
            }
        }
        1 => {
            slot.right = v;
            clear_logical_x(logical);
        }
        2 => {
            slot.bottom = v;
            if let Some(l) = logical {
                l.bottom = None;
            }
        }
        _ => {
            slot.left = v;
            clear_logical_x(logical);
        }
    }
}

pub(super) fn set_padding_all(style: &mut Style, all: f32) {
    style.padding = Some(Insets::all(all));
    style.padding_logical = None;
}

pub(super) fn set_padding_insets(style: &mut Style, insets: Insets<f32>) {
    style.padding = Some(insets);
    style.padding_logical = None;
}

pub(super) fn set_padding_x(style: &mut Style, x: f32) {
    let p = style.padding.get_or_insert_with(Insets::zero);
    p.left = x;
    p.right = x;
    clear_logical_x(&mut style.padding_logical);
}

pub(super) fn set_padding_y(style: &mut Style, y: f32) {
    let p = style.padding.get_or_insert_with(Insets::zero);
    p.top = y;
    p.bottom = y;
    clear_logical_y(&mut style.padding_logical);
}

pub(super) fn set_padding_top(style: &mut Style, v: f32) {
    set_insets_side(&mut style.padding, &mut style.padding_logical, 0, v);
}

pub(super) fn set_padding_right(style: &mut Style, v: f32) {
    set_insets_side(&mut style.padding, &mut style.padding_logical, 1, v);
}

pub(super) fn set_padding_bottom(style: &mut Style, v: f32) {
    set_insets_side(&mut style.padding, &mut style.padding_logical, 2, v);
}

pub(super) fn set_padding_left(style: &mut Style, v: f32) {
    set_insets_side(&mut style.padding, &mut style.padding_logical, 3, v);
}

pub(super) fn set_padding_start(style: &mut Style, start: f32) {
    style
        .padding_logical
        .get_or_insert_with(LogicalInsets::none)
        .start = Some(start);
}

pub(super) fn set_padding_end(style: &mut Style, end: f32) {
    style
        .padding_logical
        .get_or_insert_with(LogicalInsets::none)
        .end = Some(end);
}

pub(super) fn set_margin_all(style: &mut Style, all: f32) {
    style.margin = Some(Insets::all(all));
    style.margin_logical = None;
}

pub(super) fn set_margin_insets(style: &mut Style, insets: Insets<f32>) {
    style.margin = Some(insets);
    style.margin_logical = None;
}

pub(super) fn set_margin_x(style: &mut Style, x: f32) {
    let m = style.margin.get_or_insert_with(Insets::zero);
    m.left = x;
    m.right = x;
    clear_logical_x(&mut style.margin_logical);
}

pub(super) fn set_margin_y(style: &mut Style, y: f32) {
    let m = style.margin.get_or_insert_with(Insets::zero);
    m.top = y;
    m.bottom = y;
    clear_logical_y(&mut style.margin_logical);
}

pub(super) fn set_margin_top(style: &mut Style, v: f32) {
    set_insets_side(&mut style.margin, &mut style.margin_logical, 0, v);
}

pub(super) fn set_margin_right(style: &mut Style, v: f32) {
    set_insets_side(&mut style.margin, &mut style.margin_logical, 1, v);
}

pub(super) fn set_margin_bottom(style: &mut Style, v: f32) {
    set_insets_side(&mut style.margin, &mut style.margin_logical, 2, v);
}

pub(super) fn set_margin_left(style: &mut Style, v: f32) {
    set_insets_side(&mut style.margin, &mut style.margin_logical, 3, v);
}

pub(super) fn set_margin_start(style: &mut Style, start: f32) {
    style
        .margin_logical
        .get_or_insert_with(LogicalInsets::none)
        .start = Some(start);
}

pub(super) fn set_margin_end(style: &mut Style, end: f32) {
    style
        .margin_logical
        .get_or_insert_with(LogicalInsets::none)
        .end = Some(end);
}

pub(super) fn set_inset_top(style: &mut Style, v: f32) {
    style.inset.get_or_insert_with(Default::default).top = Some(v);
}

pub(super) fn set_inset_right(style: &mut Style, v: f32) {
    style.inset.get_or_insert_with(Default::default).right = Some(v);
}

pub(super) fn set_inset_bottom(style: &mut Style, v: f32) {
    style.inset.get_or_insert_with(Default::default).bottom = Some(v);
}

pub(super) fn set_inset_left(style: &mut Style, v: f32) {
    style.inset.get_or_insert_with(Default::default).left = Some(v);
}

pub(super) fn set_border_width(style: &mut Style, width: f32) {
    match &mut style.border {
        Some(border) => border.width = width,
        None => {
            style.border = Some(Border {
                width,
                color: Color::transparent(),
                style: BorderStyle::Solid,
            });
        }
    }
}

pub(super) fn set_border_color(style: &mut Style, color: Color) {
    match &mut style.border {
        Some(border) => border.color = color,
        None => {
            style.border = Some(Border {
                width: 1.0,
                color,
                style: BorderStyle::Solid,
            });
        }
    }
}

pub(super) fn add_text_modifier(style: &mut Style, modifier: TextModifiers) {
    style.text_modifiers = Some(match style.text_modifiers {
        Some(prev) => prev.union(modifier),
        None => modifier,
    });
}
