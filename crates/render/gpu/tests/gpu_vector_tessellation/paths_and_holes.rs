use std::sync::Arc;

use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::scene::{Color, DrawCall, PathOp, RenderScene};
use ironside_core::semantic::{VectorGraphicData, VectorPrimitive};
use ironside_render_gpu::GpuRenderer;

use crate::assert_rgba_near;

#[test]
fn gpu_native_vector_tessellation_renders_concave_polygon_curves_and_strokes() {
    let mut renderer = GpuRenderer::new_headless_msaa(4).expect("headless MSAA 4x GPU");
    assert_eq!(renderer.sample_count(), 4);

    let mut scene = RenderScene::new();

    // 1. Concave L-shaped filled polygon (tests Earcut triangulation on concave geometry).
    let concave_l = vec![
        PathOp::MoveTo(Point::new(10.0, 10.0)),
        PathOp::LineTo(Point::new(70.0, 10.0)),
        PathOp::LineTo(Point::new(70.0, 30.0)),
        PathOp::LineTo(Point::new(30.0, 30.0)),
        PathOp::LineTo(Point::new(30.0, 70.0)),
        PathOp::LineTo(Point::new(10.0, 70.0)),
        PathOp::ClosePath,
    ];
    scene.push_filled_path(
        concave_l,
        Some(Color::rgb(220, 45, 65)),
        Color::transparent(),
        0.0,
    );

    // 2. Closed Bezier dome (quadratic + cubic curves) filled in blue.
    let bezier_shape = vec![
        PathOp::MoveTo(Point::new(90.0, 60.0)),
        PathOp::QuadraticCurveTo {
            control: Point::new(130.0, 5.0),
            end: Point::new(170.0, 60.0),
        },
        PathOp::CubicCurveTo {
            control1: Point::new(170.0, 85.0),
            control2: Point::new(90.0, 85.0),
            end: Point::new(90.0, 60.0),
        },
        PathOp::ClosePath,
    ];
    scene.push_filled_path(
        bezier_shape,
        Some(Color::rgb(35, 115, 235)),
        Color::transparent(),
        0.0,
    );

    // 3. Diagonal stroked polyline (tests stroke extrusion and MSAA 4x diagonal anti-aliasing).
    let diag_stroke = vec![
        PathOp::MoveTo(Point::new(20.0, 100.0)),
        PathOp::LineTo(Point::new(160.0, 130.0)),
    ];
    scene.push_filled_path(diag_stroke, None, Color::rgb(40, 210, 95), 8.0);

    let frame = renderer
        .render_to_rgba(&scene, Size::new(200.0, 150.0), 1.0)
        .expect("render native GPU vectors");

    let stats = renderer.vector_render_stats();
    assert_eq!(
        stats.gpu_direct_hits, 3,
        "all 3 vector paths must hit native GPU tessellation"
    );
    assert_eq!(
        stats.cpu_fallback_hits, 0,
        "no CPU tiny-skia fallback expected for simple paths"
    );
    assert_eq!(
        renderer.texture_cache_stats().0,
        0,
        "native GPU vector tessellation must upload zero CPU textures"
    );
    assert_eq!(
        renderer.extended_blend_pipeline_count(),
        0,
        "default Alpha rendering must compile zero extended blend pipelines"
    );

    // Concave L-shape interior vs cutout exterior.
    assert_rgba_near(frame.pixel(20, 20), [220, 45, 65, 255], 3, "L top-left");
    assert_rgba_near(frame.pixel(55, 20), [220, 45, 65, 255], 3, "L top-right");
    assert_rgba_near(frame.pixel(20, 55), [220, 45, 65, 255], 3, "L bottom-left");
    assert_rgba_near(
        frame.pixel(55, 55),
        [0, 0, 0, 0],
        0,
        "L concave cutout must remain transparent",
    );

    // Bezier dome interior vs outside.
    assert_rgba_near(
        frame.pixel(130, 52),
        [35, 115, 235, 255],
        3,
        "Bezier interior",
    );
    assert_rgba_near(frame.pixel(130, 12), [0, 0, 0, 0], 0, "above Bezier apex");

    // Diagonal stroke center hit.
    assert_rgba_near(
        frame.pixel(90, 115),
        [40, 210, 95, 255],
        3,
        "diagonal stroke center",
    );

    // Verify MSAA 4x anti-aliasing produces intermediate alpha coverage along the diagonal edge.
    let mut partial_alpha_pixels = 0usize;
    for y in 95..140 {
        for x in 25..155 {
            let a = frame.pixel(x, y)[3];
            if a > 0 && a < 255 {
                partial_alpha_pixels += 1;
            }
        }
    }
    assert!(
        partial_alpha_pixels > 10,
        "expected MSAA 4x anti-aliased partial coverage pixels along diagonal stroke, found {partial_alpha_pixels}"
    );
}

#[test]
fn gpu_vector_graphic_hits_gpu_directly_for_compound_donut_hole() {
    let mut renderer = GpuRenderer::new_headless_msaa(4).expect("headless MSAA 4x GPU");

    // Simple SVG triangle -> direct GPU tessellation.
    let simple = Arc::new(VectorGraphicData {
        title: "SimpleTriangle".into(),
        description: None,
        view_box: [0.0, 0.0, 100.0, 100.0],
        primitives: vec![VectorPrimitive::Path {
            d: "M 50 10 L 90 90 L 10 90 Z".into(),
            fill: Some(Color::rgb(240, 160, 30).into()),
            stroke: Some(Color::rgb(20, 20, 20).into()),
            stroke_width: Some(4.0),
            stroke_linecap: None,
            stroke_linejoin: None,
            label: None,
        }],
    });

    // Compound path with inner hole -> direct GPU Earcut hole bridging (no CPU fallback).
    let donut = Arc::new(VectorGraphicData {
        title: "HoleSquare".into(),
        description: None,
        view_box: [0.0, 0.0, 100.0, 100.0],
        primitives: vec![VectorPrimitive::Path {
            d: "M 10 10 L 90 10 L 90 90 L 10 90 Z M 30 30 L 30 70 L 70 70 L 70 30 Z".into(),
            fill: Some(Color::rgb(140, 60, 220).into()),
            stroke: None,
            stroke_width: None,
            stroke_linecap: None,
            stroke_linejoin: None,
            label: None,
        }],
    });

    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(0.0, 0.0, 100.0, 100.0),
        data: simple,
        current_color: Color::black(),
    });
    scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(100.0, 0.0, 100.0, 100.0),
        data: donut,
        current_color: Color::black(),
    });

    let frame = renderer
        .render_to_rgba(&scene, Size::new(200.0, 100.0), 1.0)
        .expect("render native GPU compound hole SVG");

    let stats = renderer.vector_render_stats();
    assert!(
        stats.gpu_direct_hits >= 2,
        "both simple and compound-hole SVG paths must hit GPU direct, got {}",
        stats.gpu_direct_hits
    );
    assert_eq!(
        stats.cpu_fallback_hits, 0,
        "compound hole SVG path must render directly on GPU without CPU tiny-skia fallback"
    );
    assert_eq!(
        renderer.texture_cache_stats().0,
        0,
        "zero CPU textures should be uploaded for bridged compound holes"
    );

    assert_rgba_near(frame.pixel(50, 65), [240, 160, 30, 255], 4, "triangle fill");
    assert_rgba_near(
        frame.pixel(118, 50),
        [140, 60, 220, 255],
        4,
        "donut ring fill (left)",
    );
    assert_rgba_near(
        frame.pixel(182, 50),
        [140, 60, 220, 255],
        4,
        "donut ring fill (right)",
    );
    assert_rgba_near(
        frame.pixel(150, 50),
        [0, 0, 0, 0],
        0,
        "donut center hole must stay strictly transparent on GPU",
    );
}

#[test]
fn gpu_native_tessellation_handles_multi_hole_and_curved_donut() {
    let mut renderer = GpuRenderer::new_headless_msaa(4).expect("headless MSAA 4x GPU");

    // 1. Multi-hole badge (outer rect with two side-by-side square holes).
    let multi_hole = Arc::new(VectorGraphicData {
        title: "TwoHoleBadge".into(),
        description: None,
        view_box: [0.0, 0.0, 120.0, 80.0],
        primitives: vec![VectorPrimitive::Path {
            d: "M 5 5 L 115 5 L 115 75 L 5 75 Z \
                M 20 20 L 20 60 L 50 60 L 50 20 Z \
                M 70 20 L 70 60 L 100 60 L 100 20 Z"
                .into(),
            fill: Some(Color::rgb(30, 175, 160).into()),
            stroke: None,
            stroke_width: None,
            stroke_linecap: None,
            stroke_linejoin: None,
            label: None,
        }],
    });

    // 2. Curved circular donut (outer SVG arc circle CW + inner SVG arc circle CCW).
    let curved_donut = Arc::new(VectorGraphicData {
        title: "CurvedDonut".into(),
        description: None,
        view_box: [0.0, 0.0, 100.0, 100.0],
        primitives: vec![VectorPrimitive::Path {
            d: "M 90 50 A 40 40 0 1 1 10 50 A 40 40 0 1 1 90 50 Z \
                M 70 50 A 20 20 0 1 0 30 50 A 20 20 0 1 0 70 50 Z"
                .into(),
            fill: Some(Color::rgb(235, 95, 50).into()),
            stroke: None,
            stroke_width: None,
            stroke_linecap: None,
            stroke_linejoin: None,
            label: None,
        }],
    });

    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(0.0, 0.0, 120.0, 80.0),
        data: multi_hole,
        current_color: Color::black(),
    });
    scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(130.0, 0.0, 100.0, 100.0),
        data: curved_donut,
        current_color: Color::black(),
    });

    let frame = renderer
        .render_to_rgba(&scene, Size::new(240.0, 100.0), 1.0)
        .expect("render multi-hole and curved donut");

    let stats = renderer.vector_render_stats();
    assert_eq!(stats.gpu_direct_hits, 2);
    assert_eq!(stats.cpu_fallback_hits, 0);

    // Multi-hole badge: center bridge solid, both holes strictly transparent.
    assert_rgba_near(frame.pixel(60, 40), [30, 175, 160, 255], 3, "center pillar");
    assert_rgba_near(
        frame.pixel(35, 40),
        [0, 0, 0, 0],
        0,
        "left hole transparent",
    );
    assert_rgba_near(
        frame.pixel(85, 40),
        [0, 0, 0, 0],
        0,
        "right hole transparent",
    );

    // Curved circular donut: ring solid at all 4 quadrants, center strictly transparent.
    assert_rgba_near(
        frame.pixel(180, 20),
        [235, 95, 50, 255],
        3,
        "curved ring top",
    );
    assert_rgba_near(
        frame.pixel(180, 80),
        [235, 95, 50, 255],
        3,
        "curved ring bottom",
    );
    assert_rgba_near(
        frame.pixel(150, 50),
        [235, 95, 50, 255],
        3,
        "curved ring left",
    );
    assert_rgba_near(
        frame.pixel(210, 50),
        [235, 95, 50, 255],
        3,
        "curved ring right",
    );
    assert_rgba_near(frame.pixel(180, 50), [0, 0, 0, 0], 0, "curved donut hole");
}
