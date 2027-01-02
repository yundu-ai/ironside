use super::*;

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
        alt_text: None,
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

#[test]
fn headless_gpu_renders_sdf_shadow_diagonal_gradient_four_corner_radii_and_rounded_clip() {
    use ironside_core::style::{BoxShadow, CornerRadii, LinearGradient, TextModifiers};

    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let mut scene = RenderScene::new();

    // 1. Diagonal 135-deg linear gradient (top-left red -> bottom-right blue) with 4-corner radii.
    let grad_idx = scene.add_draw_call(DrawCall::GradientRect {
        rect: Rect::new(10.0, 10.0, 60.0, 60.0),
        gradient: LinearGradient {
            angle_deg: 135.0,
            start: Color::rgb(255, 0, 0),
            end: Color::rgb(0, 0, 255),
        },
        corner_radius: 0.0,
    });
    scene.set_corner_radii(
        grad_idx,
        CornerRadii {
            top_left: 18.0,
            top_right: 0.0,
            bottom_right: 0.0,
            bottom_left: 0.0,
        },
    );

    // 2. Analytical Gaussian SDF BoxShadow at (90, 20, 40, 40) with blur 10.
    scene.add_draw_call(DrawCall::BoxShadow {
        rect: Rect::new(90.0, 20.0, 40.0, 40.0),
        shadow: BoxShadow {
            offset_x: 0.0,
            offset_y: 0.0,
            blur_radius: 10.0,
            spread_radius: 0.0,
            color: Color::rgba(0, 0, 0, 200),
        },
        corner_radius: 6.0,
    });

    // 3. Rounded PushClip clips top-left corner of child rect.
    scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(10.0, 90.0, 50.0, 50.0),
        corner_radius: 20.0,
    }));
    let child_idx = scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(10.0, 90.0, 50.0, 50.0),
        color: Color::rgb(0, 220, 120),
        corner_radius: 0.0,
        border: None,
    });
    scene.set_opacity(child_idx, 0.5);
    scene.add_draw_call(DrawCall::PopClip);

    // 4. Bold underlined text draws underline pixels cleanly.
    scene.add_styled_text(
        Point::new(75.0, 100.0),
        "Hello",
        Color::white(),
        16.0,
        TextModifiers::BOLD.union(TextModifiers::UNDERLINE),
    );

    let frame = renderer
        .render_to_rgba(&scene, Size::new(160.0, 160.0), 1.0)
        .expect("offscreen render");

    // 4-corner radii: top-left (10,10) clipped to transparent; top-right (68,12) stays sharp & opaque.
    assert_eq!(frame.pixel(10, 10)[3], 0, "top-left corner must be rounded");
    assert!(
        frame.pixel(68, 12)[3] > 200,
        "top-right corner must stay sharp"
    );

    // 135-deg gradient: near top-left interior is reddish, near bottom-right interior is bluish.
    let tl = frame.pixel(22, 22);
    let br = frame.pixel(64, 64);
    assert!(tl[0] > tl[2], "top-left should lean red: {tl:?}");
    assert!(br[2] > br[0], "bottom-right should lean blue: {br:?}");

    // Gaussian SDF shadow emits soft non-zero halo outside rect edge (e.g. x=86 is 4px left of box).
    let halo = frame.pixel(86, 40);
    assert!(
        halo[3] > 5 && halo[3] < 200,
        "expected soft Gaussian shadow halo outside box, got {halo:?}"
    );

    // Rounded PushClip + 0.5 opacity.
    assert_eq!(
        frame.pixel(10, 90)[3],
        0,
        "rounded clip must cut top-left corner"
    );
    let mid_clip = frame.pixel(35, 115);
    assert!(
        mid_clip[3] > 100 && mid_clip[3] < 160,
        "expected ~50% opacity inside rounded clip, got {mid_clip:?}"
    );
}

#[test]
fn headless_gpu_renders_dashed_dotted_and_double_border_patterns() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let mut scene = RenderScene::new();

    // 1. Dashed border (8px dash / 5px gap, period 13px)
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(10.0, 10.0, 80.0, 30.0),
        color: Color::transparent(),
        corner_radius: 0.0,
        border: Some(Border {
            width: 4.0,
            color: Color::rgb(255, 60, 40),
            style: BorderStyle::Dashed,
        }),
    });

    // 2. Dotted border (2px dot / 4px gap, period 6px)
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(10.0, 50.0, 80.0, 30.0),
        color: Color::transparent(),
        corner_radius: 0.0,
        border: Some(Border {
            width: 4.0,
            color: Color::rgb(40, 220, 120),
            style: BorderStyle::Dotted,
        }),
    });

    // 3. Double border (width 9px => 3px outer stroke, 3px transparent middle, 3px inner stroke)
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(10.0, 90.0, 80.0, 40.0),
        color: Color::transparent(),
        corner_radius: 0.0,
        border: Some(Border {
            width: 9.0,
            color: Color::rgb(60, 140, 255),
            style: BorderStyle::Double,
        }),
    });

    let frame = renderer
        .render_to_rgba(&scene, Size::new(100.0, 140.0), 1.0)
        .expect("offscreen render");

    // Dashed top edge (y = 11): x=12 (local 2.5 => dash), x=20 (local 10.5 => gap), x=25 (phase 2.5 => dash)
    assert_rgba_near(frame.pixel(12, 11), [255, 60, 40, 255], 3, "dashed dash 1");
    assert_rgba_near(frame.pixel(20, 11), [0, 0, 0, 0], 0, "dashed gap 1");
    assert_rgba_near(frame.pixel(25, 11), [255, 60, 40, 255], 3, "dashed dash 2");
    assert_rgba_near(frame.pixel(33, 11), [0, 0, 0, 0], 0, "dashed gap 2");

    // Dotted top edge (y = 51): x=11 (local 1.5 => dot), x=13 (local 3.5 => gap), x=16 (phase 0.5 => dot)
    assert_rgba_near(frame.pixel(11, 51), [40, 220, 120, 255], 3, "dotted dot 1");
    assert_rgba_near(frame.pixel(13, 51), [0, 0, 0, 0], 0, "dotted gap 1");
    assert_rgba_near(frame.pixel(16, 51), [40, 220, 120, 255], 3, "dotted dot 2");

    // Double top edge (x = 50): y=91 (outer third), y=94 (middle gap), y=97 (inner third), y=105 (interior)
    assert_rgba_near(
        frame.pixel(50, 91),
        [60, 140, 255, 255],
        3,
        "double outer top",
    );
    assert_rgba_near(
        frame.pixel(50, 94),
        [0, 0, 0, 0],
        0,
        "double middle gap top",
    );
    assert_rgba_near(
        frame.pixel(50, 97),
        [60, 140, 255, 255],
        3,
        "double inner top",
    );
    assert_rgba_near(frame.pixel(50, 105), [0, 0, 0, 0], 0, "double interior");

    // Double left edge (y = 110): x=11 (outer third), x=14 (middle gap), x=17 (inner third)
    assert_rgba_near(
        frame.pixel(11, 110),
        [60, 140, 255, 255],
        3,
        "double outer left",
    );
    assert_rgba_near(
        frame.pixel(14, 110),
        [0, 0, 0, 0],
        0,
        "double middle gap left",
    );
    assert_rgba_near(
        frame.pixel(17, 110),
        [60, 140, 255, 255],
        3,
        "double inner left",
    );
}

#[test]
fn headless_gpu_renders_radial_gradient_center_to_corner() {
    use ironside_core::style::RadialGradient;

    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::RadialGradientRect {
        rect: Rect::new(10.0, 10.0, 80.0, 80.0),
        gradient: RadialGradient {
            center: (0.5, 0.5),
            start: Color::rgb(255, 20, 20),
            end: Color::rgb(20, 40, 255),
        },
        corner_radius: 0.0,
    });

    let frame = renderer
        .render_to_rgba(&scene, Size::new(100.0, 100.0), 1.0)
        .expect("offscreen render");

    let center = frame.pixel(50, 50);
    let corner = frame.pixel(11, 11);
    let outside = frame.pixel(2, 2);

    assert!(
        center[0] > 235 && center[2] < 45 && center[3] == 255,
        "radial center should match start red: {center:?}"
    );
    // At pixel (11,11) inside (10..90)^2, normalized radius t ≈ 0.9625; in linear sRGB space
    // R = srgb(lerp(1.0, linear(20/255), 0.9625)) ≈ 59 and B ≈ 251.
    assert!(
        corner[2] > 240 && corner[0].abs_diff(59) <= 6 && corner[3] == 255,
        "radial corner should match linear-light blend near end blue: {corner:?}"
    );
    assert_eq!(outside, [0, 0, 0, 0], "outside radial rect must stay clear");
}
