#![allow(dead_code)]

use ironside_core::geometry::Rect;
use ironside_core::style::Style;
use ironside_core::types::WidgetId;
use ironside_engine::layout::{
    FlexDirection, FlexLayout, LayoutMode, LayoutTree, MonospaceTextMeasurer, StackAlign,
    StackLayout,
};

pub const EPS: f32 = 1e-3;

pub fn id(n: u64) -> WidgetId {
    WidgetId::new(n)
}

pub fn measurer_10x20() -> MonospaceTextMeasurer {
    MonospaceTextMeasurer::fixed(10.0, 20.0)
}

pub fn assert_rect_approx(actual: Rect<f32>, expected: Rect<f32>, label: &str) {
    assert!(
        (actual.x - expected.x).abs() < EPS
            && (actual.y - expected.y).abs() < EPS
            && (actual.width - expected.width).abs() < EPS
            && (actual.height - expected.height).abs() < EPS,
        "{label}: expected {expected:?}, got {actual:?}",
    );
}

pub fn assert_geom(
    tree: &LayoutTree,
    target: WidgetId,
    expected: (f32, f32, f32, f32),
    label: &str,
) {
    let actual = tree
        .geometry(target)
        .unwrap_or_else(|| panic!("{label}: missing geometry for {target:?}"))
        .rect;
    assert_rect_approx(
        actual,
        Rect::new(expected.0, expected.1, expected.2, expected.3),
        label,
    );
}

pub fn fixed_box(width: f32, height: f32) -> Style {
    Style {
        width: Some(width),
        height: Some(height),
        ..Style::empty()
    }
}

pub fn flex_row(gap: f32) -> Style {
    Style {
        layout: Some(LayoutMode::Flex(FlexLayout {
            direction: FlexDirection::Row,
            gap,
            ..FlexLayout::row()
        })),
        ..Style::empty()
    }
}

pub fn flex_col(gap: f32) -> Style {
    Style {
        layout: Some(LayoutMode::Flex(FlexLayout {
            direction: FlexDirection::Column,
            gap,
            ..FlexLayout::column()
        })),
        ..Style::empty()
    }
}

pub fn stack_style(align: StackAlign) -> Style {
    Style {
        layout: Some(LayoutMode::Stack(StackLayout { align })),
        ..Style::empty()
    }
}
