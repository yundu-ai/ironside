use ironside_core::geometry::Insets;
use ironside_core::style::{
    FlexAlign, FlexDirection, FlexLayout, LayoutMode, Overflow, StackAlign, StackLayout, Style,
};
use taffy::prelude as tp;

use super::geometry::Constraints;

/// 判断给定样式是否声明了 `StackLayout`。
pub(crate) fn is_stack_layout(style: Option<&Style>) -> bool {
    matches!(
        style.and_then(|s| s.layout.as_ref()),
        Some(LayoutMode::Stack(_))
    )
}

/// 将 `ironside_core::style::Style` 映射为 `taffy::Style`。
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
    taffy_style.justify_content = map_main_align(flex.main_align);
    taffy_style.align_items = map_cross_align(flex.cross_align);

    let gap = flex.gap.max(0.0);
    taffy_style.gap = taffy::Size {
        width: taffy::LengthPercentage::length(gap),
        height: taffy::LengthPercentage::length(gap),
    };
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
    // 固定尺寸轴使用 minmax(0, 1fr) 保证单元格尺寸严格等于容器内容区；
    // 自动尺寸轴使用 auto() 保证容器贴合最大子项（并正确参与折行文本的交叉轴测算）。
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
        // 交叉轴单项对齐不含 SpaceBetween / SpaceAround 语义，回退到起始对齐。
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

        // 紧凑视口约束强制锁死 size / min_size / max_size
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

        // 范围约束：合并 min 取大并钳制至 c_max，max 取小并保底 c_min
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
        // style min_height=300 被钳制到 c_max=250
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
