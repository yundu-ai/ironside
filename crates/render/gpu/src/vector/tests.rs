use ironside_core::geometry::Rect;
use ironside_core::semantic::{VectorGraphicData, VectorPrimitive};
use ironside_core::style::Color;

use crate::image::VECTOR_CACHE_ID_BIT;

use super::VectorRasterizer;
use super::path_parse::parse_svg_path;
use super::rasterize::{
    VectorSegment, ViewBoxMapping, rasterize_primitives_segment, split_vector_segments,
};

#[test]
fn view_box_mapping_uses_xmid_ymid_meet_and_rejects_invalid_boxes() {
    let m = ViewBoxMapping::compute(
        [0.0, 0.0, 200.0, 100.0],
        Rect::new(0.0, 0.0, 100.0, 100.0),
        2.0,
    )
    .expect("valid mapping");
    assert_eq!(m.fitted_logical_rect, Rect::new(0.0, 25.0, 100.0, 50.0));
    assert_eq!(m.phys_w, 200);
    assert_eq!(m.phys_h, 100);

    assert!(
        ViewBoxMapping::compute([0.0, 0.0, 0.0, 10.0], Rect::new(0.0, 0.0, 20.0, 20.0), 1.0)
            .is_none()
    );
    assert!(
        ViewBoxMapping::compute([0.0, 0.0, -5.0, 10.0], Rect::new(0.0, 0.0, 20.0, 20.0), 1.0)
            .is_none()
    );
    assert!(
        ViewBoxMapping::compute(
            [f32::NAN, 0.0, 10.0, 10.0],
            Rect::new(0.0, 0.0, 20.0, 20.0),
            1.0
        )
        .is_none()
    );
}

#[test]
fn svg_path_parser_handles_arcs_curves_relative_commands_and_invalid_inputs() {
    let arc_path =
        parse_svg_path("M 10 50 A 40 40 0 1 1 90 50 L 10 50 Z").expect("arc path parses");
    let bounds = arc_path.bounds();
    assert!(bounds.left() <= 10.5 && bounds.right() >= 89.5);
    assert!(bounds.top() <= 11.0 && bounds.bottom() >= 49.5);

    let curve_path =
        parse_svg_path("M 0 0 c 10 0 10 20 20 20 s 10 -20 20 -20 q 10 20 20 0 t 20 0 z")
            .expect("curves parse");
    assert!(curve_path.bounds().width() > 70.0);

    assert!(parse_svg_path("").is_none());
    assert!(parse_svg_path("M 0 invalid").is_none());
}

#[test]
fn rasterizer_hard_clips_overflowing_geometry_to_view_box_and_splits_text_in_painters_order() {
    let data = VectorGraphicData {
        title: "Layered".into(),
        description: None,
        view_box: [0.0, 0.0, 40.0, 40.0],
        primitives: vec![
            VectorPrimitive::Rect {
                x: -20.0,
                y: 0.0,
                width: 80.0,
                height: 40.0,
                rx: None,
                ry: None,
                fill: Some(Color::rgb(255, 0, 0).into()),
                stroke: None,
                stroke_width: None,
                stroke_linecap: None,
                stroke_linejoin: None,
                label: None,
            },
            VectorPrimitive::Text {
                x: 5.0,
                y: 10.0,
                content: "Mid".into(),
                fill: Some(Color::white().into()),
                font_size: Some(12.0),
            },
            VectorPrimitive::Circle {
                cx: 20.0,
                cy: 20.0,
                r: 10.0,
                fill: Some(Color::rgb(0, 255, 0).into()),
                stroke: None,
                stroke_width: None,
                stroke_linecap: None,
                stroke_linejoin: None,
                label: None,
            },
        ],
    };

    let mapping = ViewBoxMapping::compute(data.view_box, Rect::new(10.0, 10.0, 40.0, 40.0), 1.0)
        .expect("mapping");
    let segments = split_vector_segments(&data, &mapping, Color::black());
    assert_eq!(segments.len(), 3);
    assert!(matches!(segments[0], VectorSegment::Raster { .. }));
    assert!(matches!(segments[1], VectorSegment::Text { .. }));
    assert!(matches!(segments[2], VectorSegment::Raster { .. }));

    let pixmap = rasterize_primitives_segment(&data.primitives[0..1], &mapping, Color::black())
        .expect("pixmap");
    assert_eq!(pixmap.width(), 40);
    assert_eq!(pixmap.height(), 40);
    let center = pixmap.pixel(20, 20).expect("pixel");
    assert_eq!(
        (center.red(), center.green(), center.blue(), center.alpha()),
        (255, 0, 0, 255)
    );
}

#[test]
fn vector_rasterizer_allocates_high_bit_namespace_ids() {
    let mut r = VectorRasterizer::with_capacity(4);
    let id1 = r.allocate_id();
    let id2 = r.allocate_id();
    assert_ne!(id1, id2);
    assert_ne!(id1.0 & VECTOR_CACHE_ID_BIT, 0);
    assert_ne!(id2.0 & VECTOR_CACHE_ID_BIT, 0);
}

#[test]
fn rasterize_draw_call_path_supports_fill_only_and_fill_plus_stroke_in_tight_bounds() {
    use ironside_core::geometry::Point;
    use ironside_core::scene::PathOp;

    use super::rasterize::rasterize_draw_call_path;

    let ops = vec![
        PathOp::MoveTo(Point::new(20.0, 30.0)),
        PathOp::LineTo(Point::new(60.0, 30.0)),
        PathOp::LineTo(Point::new(60.0, 70.0)),
        PathOp::LineTo(Point::new(20.0, 70.0)),
        PathOp::ClosePath,
    ];

    // Fill-only path (zero stroke width) rasterizes tight local bounds independent of any window size.
    let (fill_rect, fill_pm) = rasterize_draw_call_path(
        &ops,
        Some(Color::rgb(30, 190, 80)),
        Color::transparent(),
        0.0,
        1.0,
    )
    .expect("fill-only path rasterizes");
    assert!((fill_rect.x - 18.0).abs() <= 0.1);
    assert!((fill_rect.y - 28.0).abs() <= 0.1);
    assert!((fill_rect.width - 44.0).abs() <= 0.1);
    assert!((fill_rect.height - 44.0).abs() <= 0.1);
    let center = fill_pm
        .pixel(fill_pm.width() / 2, fill_pm.height() / 2)
        .expect("center pixel");
    assert_eq!(
        (center.red(), center.green(), center.blue(), center.alpha()),
        (30, 190, 80, 255)
    );

    // Fill + stroke path renders interior fill and perimeter stroke cleanly.
    let (both_rect, both_pm) = rasterize_draw_call_path(
        &ops,
        Some(Color::rgb(20, 90, 220)),
        Color::rgb(240, 200, 30),
        6.0,
        1.0,
    )
    .expect("fill+stroke path rasterizes");
    let cx = ((40.0 - both_rect.x) as u32).min(both_pm.width() - 1);
    let cy = ((50.0 - both_rect.y) as u32).min(both_pm.height() - 1);
    let interior = both_pm.pixel(cx, cy).expect("interior");
    assert_eq!(
        (
            interior.red(),
            interior.green(),
            interior.blue(),
            interior.alpha()
        ),
        (20, 90, 220, 255)
    );
    let edge_x = ((40.0 - both_rect.x) as u32).min(both_pm.width() - 1);
    let edge_y = ((30.0 - both_rect.y) as u32).min(both_pm.height() - 1);
    let edge = both_pm.pixel(edge_x, edge_y).expect("edge");
    assert_eq!(
        (edge.red(), edge.green(), edge.blue(), edge.alpha()),
        (240, 200, 30, 255)
    );
}
