use ironside_geometry::Insets;
use ironside_style::{
    FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, StackAlign, StackLayout, Style,
};
use taffy::prelude as tp;

use crate::geometry::Constraints;

/// 判断给定样式是否声明了 `StackLayout`。
pub(crate) fn is_stack_layout(style: Option<&Style>) -> bool {
    matches!(
        style.and_then(|s| s.layout.as_ref()),
        Some(LayoutMode::Stack(_))
    )
}

/// 将 `ironside_style::Style` 映射为 `taffy::Style`。
///
/// `parent_is_stack` 为 `true` 时，会把节点显式固定在父级 1x1 Grid 的 `(1, 1)` 单元格中，
/// 使同级子节点在 Stack 容器内按对齐方式重叠排布。
pub(crate) fn to_taffy_style(style: Option<&Style>, parent_is_stack: bool) -> taffy::Style {
    let mut taffy_style = taffy::Style::default();

    let mode = style
        .and_then(|s| s.layout.as_ref())
        .cloned()
        .unwrap_or_default();

    if let Some(s) = style {
        taffy_style.size = taffy::Size {
            width: opt_length(s.width),
            height: opt_length(s.height),
        };
        taffy_style.min_size = taffy::Size {
            width: opt_length(s.min_width),
            height: opt_length(s.min_height),
        };
        taffy_style.max_size = taffy::Size {
            width: opt_length(s.max_width),
            height: opt_length(s.max_height),
        };
        taffy_style.padding = map_padding(s.padding);
        taffy_style.margin = map_margin(s.margin);
        taffy_style.flex_grow = s.flex_grow.unwrap_or(0.0);
        taffy_style.flex_shrink = s.flex_shrink.unwrap_or(1.0);
        taffy_style.overflow = map_overflow(s.overflow);
    }

    match mode {
        LayoutMode::Flex(flex) => apply_flex_layout(&mut taffy_style, &flex),
        LayoutMode::Stack(stack) => apply_stack_layout(&mut taffy_style, stack),
    }

    if parent_is_stack {
        taffy_style.grid_column = tp::line(1);
        taffy_style.grid_row = tp::line(1);
    }

    taffy_style
}

/// 为根节点生成合并了视口 `Constraints` 的 `taffy::Style`。
///
/// 该映射不会修改节点保存的原始 `Style`，以便视口变化时可无副作用重算。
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

    // 若根节点是 Stack 且通过视口约束获得了确定尺寸，同步更新单轨 sizing，
    // 使固定尺寸容器内即使出现超出容器的子项也能严格按容器内容区对齐。
    if is_stack_layout(style) {
        update_stack_tracks(&mut taffy_style);
    }

    taffy_style
}

/// 将 `Constraints` 转换为 Taffy 根节点的 `AvailableSpace`。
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
    taffy_style.justify_content = Some(map_main_align(flex.main_align));
    taffy_style.align_items = Some(map_cross_align(flex.cross_align));

    let gap = flex.gap.max(0.0);
    taffy_style.gap = taffy::Size {
        width: taffy::LengthPercentage::Length(gap),
        height: taffy::LengthPercentage::Length(gap),
    };
}

fn apply_stack_layout(taffy_style: &mut taffy::Style, stack: StackLayout) {
    taffy_style.display = taffy::Display::Grid;
    taffy_style.justify_content = Some(taffy::AlignContent::Stretch);
    taffy_style.align_content = Some(taffy::AlignContent::Stretch);

    let (justify_items, align_items) = map_stack_align(stack.align);
    taffy_style.justify_items = Some(justify_items);
    taffy_style.align_items = Some(align_items);

    update_stack_tracks(taffy_style);
}

fn update_stack_tracks(taffy_style: &mut taffy::Style) {
    // 固定尺寸轴使用 minmax(0, 1fr) 保证单元格尺寸严格等于容器内容区；
    // 自动尺寸轴使用 auto() 保证容器贴合最大子项（并正确参与折行文本的交叉轴测算）。
    let col_track = if matches!(taffy_style.size.width, taffy::Dimension::Length(_)) {
        tp::minmax(tp::zero(), tp::fr(1.0_f32))
    } else {
        tp::auto()
    };
    let row_track = if matches!(taffy_style.size.height, taffy::Dimension::Length(_)) {
        tp::minmax(tp::zero(), tp::fr(1.0_f32))
    } else {
        tp::auto()
    };

    taffy_style.grid_template_columns = vec![col_track];
    taffy_style.grid_template_rows = vec![row_track];
}

fn apply_axis_constraints(
    size: &mut taffy::Dimension,
    min_size: &mut taffy::Dimension,
    max_size: &mut taffy::Dimension,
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
        let fixed = taffy::Dimension::Length(c_min);
        *size = fixed;
        *min_size = fixed;
        *max_size = fixed;
        return;
    }

    let style_min = dimension_length(*min_size);
    let style_max = dimension_length(*max_size);

    if c_min > 0.0 {
        let merged_min = style_min.map_or(c_min, |s| s.max(c_min)).min(c_max);
        *min_size = taffy::Dimension::Length(merged_min);
    } else if let Some(s) = style_min {
        *min_size = taffy::Dimension::Length(s.min(c_max));
    }

    if c_max.is_finite() {
        let merged_max = style_max.map_or(c_max, |s| s.min(c_max)).max(c_min);
        *max_size = taffy::Dimension::Length(merged_max);
    }
}

fn dimension_length(dim: taffy::Dimension) -> Option<f32> {
    match dim {
        taffy::Dimension::Length(v) => Some(v),
        _ => None,
    }
}

fn opt_length(value: Option<f32>) -> taffy::Dimension {
    match value {
        Some(v) => taffy::Dimension::Length(v),
        None => taffy::Dimension::Auto,
    }
}

fn map_padding(padding: Option<Insets<f32>>) -> taffy::Rect<taffy::LengthPercentage> {
    match padding {
        Some(p) => taffy::Rect {
            left: taffy::LengthPercentage::Length(p.left),
            right: taffy::LengthPercentage::Length(p.right),
            top: taffy::LengthPercentage::Length(p.top),
            bottom: taffy::LengthPercentage::Length(p.bottom),
        },
        None => taffy::Rect::zero(),
    }
}

fn map_margin(margin: Option<Insets<f32>>) -> taffy::Rect<taffy::LengthPercentageAuto> {
    match margin {
        Some(m) => taffy::Rect {
            left: taffy::LengthPercentageAuto::Length(m.left),
            right: taffy::LengthPercentageAuto::Length(m.right),
            top: taffy::LengthPercentageAuto::Length(m.top),
            bottom: taffy::LengthPercentageAuto::Length(m.bottom),
        },
        None => taffy::Rect::zero(),
    }
}

fn map_overflow(overflow: Option<Overflow>) -> taffy::Point<taffy::Overflow> {
    // Overflow::Clip 映射为 Taffy 的 Hidden（自动最小尺寸为 0，避免超宽子项撑破裁剪容器）。
    let mapped = match overflow.unwrap_or_default() {
        Overflow::Visible => taffy::Overflow::Visible,
        Overflow::Clip => taffy::Overflow::Hidden,
    };
    taffy::Point {
        x: mapped,
        y: mapped,
    }
}

fn map_main_align(align: FlexAlign) -> taffy::JustifyContent {
    match align {
        FlexAlign::Start => taffy::JustifyContent::FlexStart,
        FlexAlign::Center => taffy::JustifyContent::Center,
        FlexAlign::End => taffy::JustifyContent::FlexEnd,
        FlexAlign::Stretch => taffy::JustifyContent::Stretch,
        FlexAlign::SpaceBetween => taffy::JustifyContent::SpaceBetween,
        FlexAlign::SpaceAround => taffy::JustifyContent::SpaceAround,
    }
}

fn map_cross_align(align: FlexAlign) -> taffy::AlignItems {
    match align {
        FlexAlign::Start => taffy::AlignItems::FlexStart,
        FlexAlign::Center => taffy::AlignItems::Center,
        FlexAlign::End => taffy::AlignItems::FlexEnd,
        FlexAlign::Stretch => taffy::AlignItems::Stretch,
        // 交叉轴单项对齐不含 SpaceBetween / SpaceAround 语义，回退到起始对齐。
        FlexAlign::SpaceBetween | FlexAlign::SpaceAround => taffy::AlignItems::FlexStart,
    }
}

fn map_stack_align(align: StackAlign) -> (taffy::AlignItems, taffy::AlignItems) {
    match align {
        StackAlign::TopStart => (taffy::AlignItems::Start, taffy::AlignItems::Start),
        StackAlign::TopCenter => (taffy::AlignItems::Center, taffy::AlignItems::Start),
        StackAlign::TopEnd => (taffy::AlignItems::End, taffy::AlignItems::Start),
        StackAlign::CenterStart => (taffy::AlignItems::Start, taffy::AlignItems::Center),
        StackAlign::Center => (taffy::AlignItems::Center, taffy::AlignItems::Center),
        StackAlign::CenterEnd => (taffy::AlignItems::End, taffy::AlignItems::Center),
        StackAlign::BottomStart => (taffy::AlignItems::Start, taffy::AlignItems::End),
        StackAlign::BottomCenter => (taffy::AlignItems::Center, taffy::AlignItems::End),
        StackAlign::BottomEnd => (taffy::AlignItems::End, taffy::AlignItems::End),
    }
}
