use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::render::Renderer;
use ironside_core::scene::{Clip, Color, DrawCall, PathOp, RenderScene};
use ironside_render_gpu::{GpuRenderer, GradientStop, VectorGradient};

use crate::assert_rgba_near;

#[test]
fn gpu_native_vector_linear_and_radial_gradients_with_rounded_clip_and_msaa() {
    let mut renderer = GpuRenderer::new_headless_msaa(4).expect("headless MSAA 4x GPU");
    assert!(renderer.supports("vector_gradient"));
    assert!(renderer.supports("pipeline_warmup"));

    let mut scene = RenderScene::new();

    // Call 0: Rounded clip around the first gradient polygon.
    scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(10.0, 10.0, 100.0, 80.0),
        corner_radius: 18.0,
    }));
    // Call 1: 3-stop horizontal linear gradient vector path (Red -> Green -> Blue) + solid stroke.
    let rect_path = vec![
        PathOp::MoveTo(Point::new(10.0, 10.0)),
        PathOp::LineTo(Point::new(110.0, 10.0)),
        PathOp::LineTo(Point::new(110.0, 90.0)),
        PathOp::LineTo(Point::new(10.0, 90.0)),
        PathOp::ClosePath,
    ];
    scene.add_draw_call(DrawCall::Path {
        path: rect_path,
        color: Color::rgb(20, 20, 20),
        stroke_width: 4.0,
    });
    // Call 2: PopClip.
    scene.add_draw_call(DrawCall::PopClip);

    // Call 3: 2-stop radial gradient vector path (White center -> Blue rim) on a Bezier dome.
    let dome_path = vec![
        PathOp::MoveTo(Point::new(130.0, 50.0)),
        PathOp::QuadraticCurveTo {
            control: Point::new(180.0, 0.0),
            end: Point::new(230.0, 50.0),
        },
        PathOp::QuadraticCurveTo {
            control: Point::new(180.0, 100.0),
            end: Point::new(130.0, 50.0),
        },
        PathOp::ClosePath,
    ];
    scene.add_draw_call(DrawCall::Path {
        path: dome_path,
        color: Color::transparent(),
        stroke_width: 0.0,
    });

    let linear_grad = VectorGradient::linear_stops(
        Point::new(10.5, 50.0),
        Point::new(110.5, 50.0),
        vec![
            GradientStop::new(0.0, Color::rgb(255, 0, 0)),
            GradientStop::new(0.5, Color::rgb(0, 255, 0)),
            GradientStop::new(1.0, Color::rgb(0, 0, 255)),
        ],
    );
    let radial_grad = VectorGradient::radial(
        Point::new(180.0, 50.0),
        45.0,
        Color::rgb(255, 255, 255),
        Color::rgb(0, 0, 255),
    );

    let frame = renderer
        .render_to_rgba_with_vector_gradients(
            &scene,
            Size::new(240.0, 100.0),
            1.0,
            &[(1, linear_grad), (3, radial_grad)],
        )
        .expect("render native GPU gradient vectors");

    let stats = renderer.vector_render_stats();
    assert_eq!(stats.gpu_direct_hits, 2);
    assert_eq!(stats.cpu_fallback_hits, 0);
    assert_eq!(renderer.texture_cache_stats().0, 0);

    // Rounded clip corner (11, 11) must be clipped out despite path covering (10..110, 10..90).
    assert_rgba_near(frame.pixel(11, 11), [0, 0, 0, 0], 0, "rounded clip corner");

    // 3-stop linear gradient checks (x=15 near Red, x=60 at Green midpoint, x=105 near Blue).
    let left_px = frame.pixel(18, 50);
    assert!(
        left_px[0] > 200 && left_px[2] < 30 && left_px[3] == 255,
        "expected red-dominant left stop, got {left_px:?}"
    );
    assert_rgba_near(
        frame.pixel(60, 50),
        [0, 255, 0, 255],
        12,
        "linear midpoint green",
    );
    let right_px = frame.pixel(102, 50);
    assert!(
        right_px[2] > 200 && right_px[0] < 30 && right_px[3] == 255,
        "expected blue-dominant right stop, got {right_px:?}"
    );

    // Solid dark stroke on top edge (x=60, y=10) rendered with gradient_slot = 0.
    assert_rgba_near(
        frame.pixel(60, 11),
        [20, 20, 20, 255],
        8,
        "solid stroke over gradient",
    );

    // Radial gradient center (180, 50) = White, outer ring (215, 50) = near Blue, outside = transparent.
    assert_rgba_near(
        frame.pixel(180, 50),
        [255, 255, 255, 255],
        8,
        "radial center white",
    );
    let radial_outer = frame.pixel(218, 50);
    assert!(
        radial_outer[2] > 235 && radial_outer[0] < 140 && radial_outer[3] == 255,
        "expected blue-shifted radial outer pixel, got {radial_outer:?}"
    );
    assert_rgba_near(
        frame.pixel(135, 15),
        [0, 0, 0, 0],
        0,
        "outside radial Bezier dome",
    );
}
