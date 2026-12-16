use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::scene::{Clip, Color, DrawCall, ImageId, PathOp, RenderScene};
use ironside_core::style::{Border, BorderStyle};
use ironside_render_gpu::GpuRenderer;

fn assert_rgba_near(actual: [u8; 4], expected: [u8; 4], tol: u8, label: &str) {
    for i in 0..4 {
        assert!(
            actual[i].abs_diff(expected[i]) <= tol,
            "{label}: channel {i} expected {expected:?}, got {actual:?}"
        );
    }
}

#[test]
fn headless_gpu_renders_solid_rectangle_exact_pixels() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(10.0, 20.0, 40.0, 30.0),
        color: Color::rgb(220, 40, 80),
        corner_radius: 0.0,
        border: None,
    });

    let frame = renderer
        .render_to_rgba(&scene, Size::new(100.0, 80.0), 1.0)
        .expect("offscreen render");

    assert_eq!(frame.width, 100);
    assert_eq!(frame.height, 80);
    assert_rgba_near(frame.pixel(25, 35), [220, 40, 80, 255], 2, "inside rect");
    assert_rgba_near(frame.pixel(5, 5), [0, 0, 0, 0], 0, "outside rect");
    assert_rgba_near(frame.pixel(60, 35), [0, 0, 0, 0], 0, "right of rect");
}

#[test]
fn headless_gpu_renders_rounded_corners_and_border() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(10.0, 10.0, 80.0, 60.0),
        color: Color::rgb(30, 80, 200),
        corner_radius: 16.0,
        border: Some(Border {
            width: 4.0,
            color: Color::rgb(255, 220, 40),
            style: BorderStyle::Solid,
        }),
    });

    let frame = renderer
        .render_to_rgba(&scene, Size::new(100.0, 80.0), 1.0)
        .expect("offscreen render");

    assert_rgba_near(frame.pixel(50, 40), [30, 80, 200, 255], 2, "center fill");
    assert_rgba_near(frame.pixel(50, 11), [255, 220, 40, 255], 3, "top border");
    assert_rgba_near(frame.pixel(10, 10), [0, 0, 0, 0], 0, "rounded corner cut");
    assert_rgba_near(frame.pixel(89, 69), [0, 0, 0, 0], 0, "bottom-right cut");
}

#[test]
fn headless_gpu_enforces_push_clip_and_restores_on_pop_clip() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let mut scene = RenderScene::new();

    scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(20.0, 20.0, 40.0, 40.0),
        corner_radius: 0.0,
    }));
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 100.0, 100.0),
        color: Color::rgb(20, 200, 90),
        corner_radius: 0.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::PopClip);

    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(70.0, 70.0, 20.0, 20.0),
        color: Color::rgb(230, 50, 50),
        corner_radius: 0.0,
        border: None,
    });

    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(0.0, 0.0, 10.0, 10.0),
        image_id: ImageId(1),
    });
    scene.add_draw_call(DrawCall::Path {
        path: vec![
            PathOp::MoveTo(Point::new(5.0, 85.0)),
            PathOp::LineTo(Point::new(35.0, 85.0)),
        ],
        color: Color::white(),
        stroke_width: 4.0,
    });

    let frame = renderer
        .render_to_rgba(&scene, Size::new(100.0, 100.0), 1.0)
        .expect("offscreen render");

    assert_rgba_near(frame.pixel(40, 40), [20, 200, 90, 255], 2, "inside clip");
    assert_rgba_near(frame.pixel(10, 10), [0, 0, 0, 0], 0, "clipped outside");
    assert_rgba_near(frame.pixel(80, 80), [230, 50, 50, 255], 2, "after pop clip");
    if cfg!(feature = "vector") {
        assert_rgba_near(
            frame.pixel(20, 85),
            [255, 255, 255, 255],
            3,
            "path stroke rendered",
        );
    } else {
        assert_rgba_near(
            frame.pixel(20, 85),
            [0, 0, 0, 0],
            0,
            "path skipped without vector feature",
        );
    }
}
