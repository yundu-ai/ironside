use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::scene::{Color, DrawCall, PathOp, RenderScene};
use ironside_render_gpu::{BlendMode, GpuRenderer, PipelineCacheConfig};

use crate::{assert_rgba_near, linear_to_srgb_u8, srgb_u8_to_linear};

#[test]
fn gpu_extended_blend_modes_multiply_and_screen_match_linear_math() {
    let mut renderer = GpuRenderer::new_headless_msaa(4).expect("headless MSAA 4x GPU");
    assert_eq!(renderer.extended_blend_pipeline_count(), 0);

    let dst_color = Color::rgb(200, 120, 80);
    let src_color = Color::rgb(100, 180, 220);

    let mut scene = RenderScene::new();
    // Call 0: solid backdrop rectangle (default Alpha).
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 160.0, 80.0),
        color: dst_color,
        corner_radius: 0.0,
        border: None,
    });
    // Call 1: Multiply-blended rectangle on the left half.
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(10.0, 10.0, 60.0, 60.0),
        color: src_color,
        corner_radius: 0.0,
        border: None,
    });
    // Call 2: Screen-blended native GPU vector path on the right half.
    scene.push_filled_path(
        vec![
            PathOp::MoveTo(Point::new(90.0, 10.0)),
            PathOp::LineTo(Point::new(150.0, 10.0)),
            PathOp::LineTo(Point::new(150.0, 70.0)),
            PathOp::LineTo(Point::new(90.0, 70.0)),
            PathOp::ClosePath,
        ],
        Some(src_color),
        Color::transparent(),
        0.0,
    );

    let frame = renderer
        .render_to_rgba_with_blends(
            &scene,
            Size::new(160.0, 80.0),
            1.0,
            &[(1, BlendMode::Multiply), (2, BlendMode::Screen)],
        )
        .expect("render Multiply + Screen blend modes");

    // Only the two actually-used extended pipelines (rect Multiply + vector Screen) were compiled.
    assert_eq!(renderer.extended_blend_pipeline_count(), 2);
    assert_eq!(renderer.vector_render_stats().gpu_direct_hits, 1);

    let dst_lin = [
        srgb_u8_to_linear(dst_color.r),
        srgb_u8_to_linear(dst_color.g),
        srgb_u8_to_linear(dst_color.b),
    ];
    let src_lin = [
        srgb_u8_to_linear(src_color.r),
        srgb_u8_to_linear(src_color.g),
        srgb_u8_to_linear(src_color.b),
    ];

    let expected_multiply = [
        linear_to_srgb_u8(dst_lin[0] * src_lin[0]),
        linear_to_srgb_u8(dst_lin[1] * src_lin[1]),
        linear_to_srgb_u8(dst_lin[2] * src_lin[2]),
        255,
    ];
    let expected_screen = [
        linear_to_srgb_u8(dst_lin[0] + src_lin[0] - dst_lin[0] * src_lin[0]),
        linear_to_srgb_u8(dst_lin[1] + src_lin[1] - dst_lin[1] * src_lin[1]),
        linear_to_srgb_u8(dst_lin[2] + src_lin[2] - dst_lin[2] * src_lin[2]),
        255,
    ];

    // Unblended backdrop pixel.
    assert_rgba_near(frame.pixel(5, 5), [200, 120, 80, 255], 2, "backdrop alpha");
    // Left half: Multiply rect.
    assert_rgba_near(frame.pixel(40, 40), expected_multiply, 3, "Multiply rect");
    // Right half: Screen GPU vector.
    assert_rgba_near(frame.pixel(120, 40), expected_screen, 3, "Screen vector");
}

#[test]
fn gpu_extended_blend_modes_darken_and_lighten_match_linear_math() {
    let mut renderer = GpuRenderer::new_headless_msaa(4).expect("headless MSAA 4x GPU");

    let dst_color = Color::rgb(200, 90, 160);
    let src_color = Color::rgb(80, 210, 120);

    let mut scene = RenderScene::new();
    // Call 0: solid backdrop rectangle.
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 160.0, 80.0),
        color: dst_color,
        corner_radius: 0.0,
        border: None,
    });
    // Call 1: Darken rectangle on left half.
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(10.0, 10.0, 60.0, 60.0),
        color: src_color,
        corner_radius: 0.0,
        border: None,
    });
    // Call 2: Lighten GPU vector on right half.
    scene.push_filled_path(
        vec![
            PathOp::MoveTo(Point::new(90.0, 10.0)),
            PathOp::LineTo(Point::new(150.0, 10.0)),
            PathOp::LineTo(Point::new(150.0, 70.0)),
            PathOp::LineTo(Point::new(90.0, 70.0)),
            PathOp::ClosePath,
        ],
        Some(src_color),
        Color::transparent(),
        0.0,
    );

    let frame = renderer
        .render_to_rgba_with_blends(
            &scene,
            Size::new(160.0, 80.0),
            1.0,
            &[(1, BlendMode::Darken), (2, BlendMode::Lighten)],
        )
        .expect("render Darken + Lighten blend modes");

    let expected_darken = [
        dst_color.r.min(src_color.r),
        dst_color.g.min(src_color.g),
        dst_color.b.min(src_color.b),
        255,
    ];
    let expected_lighten = [
        dst_color.r.max(src_color.r),
        dst_color.g.max(src_color.g),
        dst_color.b.max(src_color.b),
        255,
    ];

    assert_rgba_near(frame.pixel(40, 40), expected_darken, 3, "Darken rect");
    assert_rgba_near(frame.pixel(120, 40), expected_lighten, 3, "Lighten vector");
}

#[test]
fn gpu_pipeline_warmup_is_idempotent_and_persists_cache() {
    use std::time::{SystemTime, UNIX_EPOCH};

    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir = std::env::temp_dir().join(format!("ironside-warmup-test-{nanos}"));
    std::fs::create_dir_all(&dir).unwrap();

    let mut renderer =
        GpuRenderer::new_headless_msaa_with_cache(4, PipelineCacheConfig::with_dir(&dir))
            .expect("headless MSAA 4x GPU with cache");
    assert_eq!(renderer.extended_blend_pipeline_count(), 0);

    let first = renderer.warm_up_pipelines();
    assert_eq!(first.core_pipelines, 9);
    assert_eq!(first.newly_compiled, 8);
    assert_eq!(first.total_pipelines, 17);
    assert!(!first.was_already_warm());
    assert_eq!(renderer.extended_blend_pipeline_count(), 8);

    // Second warm-up call is strictly idempotent with zero new compilations.
    let second = renderer.warm_up_pipelines();
    assert_eq!(second.core_pipelines, 9);
    assert_eq!(second.newly_compiled, 0);
    assert_eq!(second.total_pipelines, 17);
    assert!(second.was_already_warm());
    assert!(!second.cache_persisted);

    let _ = std::fs::remove_dir_all(&dir);
}
