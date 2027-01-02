//! Engine-drawn disclosure chevron shared by overlay pickers.

use std::sync::Arc;

use ironside_core::component::WidgetNode;
use ironside_core::semantic::{
    StrokeLineCap, StrokeLineJoin, VectorColor, VectorGraphicData, VectorPrimitive,
};
use ironside_core::style::{Color, Style};

/// Builds a small chevron icon (`▴`/`▾` replacement) drawn as a stroked path so trigger rows do
/// not depend on symbol-glyph coverage in the host font.
pub(crate) fn chevron_icon(up: bool, color: Color, size: f32) -> WidgetNode {
    let d = if up {
        "M 2 8 L 6 4 L 10 8"
    } else {
        "M 2 4 L 6 8 L 10 4"
    };
    let graphic = VectorGraphicData {
        title: if up {
            "Collapse".into()
        } else {
            "Expand".into()
        },
        description: None,
        view_box: [0.0, 0.0, 12.0, 12.0],
        primitives: vec![VectorPrimitive::Path {
            d: d.to_string(),
            fill: None,
            stroke: Some(VectorColor::fixed(color)),
            stroke_width: Some(1.6),
            stroke_linecap: Some(StrokeLineCap::Round),
            stroke_linejoin: Some(StrokeLineJoin::Round),
            label: None,
        }],
    };
    WidgetNode::vector_graphic(Arc::new(graphic)).with_style(Style {
        width: Some(size),
        height: Some(size),
        color: Some(color),
        flex_shrink: Some(0.0),
        ..Style::empty()
    })
}
