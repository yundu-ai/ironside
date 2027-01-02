use super::*;

#[test]
fn headless_gpu_renders_inset_shadow_strictly_inside_box() {
    use ironside_core::style::BoxShadow;

    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::InsetShadow {
        rect: Rect::new(20.0, 20.0, 80.0, 80.0),
        shadow: BoxShadow {
            offset_x: 0.0,
            offset_y: 0.0,
            blur_radius: 12.0,
            spread_radius: 4.0,
            color: Color::rgba(0, 0, 0, 220),
        },
        corner_radius: 8.0,
    });

    let frame = renderer
        .render_to_rgba(&scene, Size::new(120.0, 120.0), 1.0)
        .expect("offscreen render");

    // Just inside the top edge should be strongly darkened by the inset shadow.
    let inner_edge = frame.pixel(60, 22);
    // Deep center of the box should be much lighter than the inner edge.
    let center = frame.pixel(60, 60);
    // Immediately outside the box and outside rounded corner must stay completely transparent.
    let outside_top = frame.pixel(60, 18);
    let outside_corner = frame.pixel(20, 20);

    assert!(
        inner_edge[3] > 100,
        "expected visible inset shadow near inner edge, got {inner_edge:?}"
    );
    assert!(
        inner_edge[3] > center[3] + 60,
        "inset shadow must fade toward center: edge={inner_edge:?} center={center:?}"
    );
    assert_eq!(
        outside_top[3], 0,
        "inset shadow must stay transparent outside top edge: {outside_top:?}"
    );
    assert_eq!(
        outside_corner[3], 0,
        "inset shadow must clip outside rounded corner: {outside_corner:?}"
    );
}

#[test]
fn headless_gpu_push_layer_opacity_group_eliminates_overlap_seam() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let mut scene = RenderScene::new();

    scene.add_draw_call(DrawCall::PushLayer {
        rect: Rect::new(0.0, 0.0, 120.0, 80.0),
        opacity: 0.5,
        backdrop_blur: 0.0,
        corner_radius: 0.0,
    });
    // Two overlapping opaque red rectangles inside a single 0.5 opacity group.
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(10.0, 10.0, 50.0, 50.0),
        color: Color::rgb(255, 0, 0),
        corner_radius: 0.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(40.0, 10.0, 50.0, 50.0),
        color: Color::rgb(255, 0, 0),
        corner_radius: 0.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::PopLayer);

    let frame = renderer
        .render_to_rgba(&scene, Size::new(120.0, 80.0), 1.0)
        .expect("offscreen render");

    let left_only = frame.pixel(20, 35);
    let overlap = frame.pixel(50, 35);
    let right_only = frame.pixel(80, 35);

    // Every covered pixel must have ~50% alpha (~128) with NO double-blended seam (~191) in overlap!
    assert!(
        left_only[3].abs_diff(128) <= 4,
        "left-only pixel should be ~50% alpha: {left_only:?}"
    );
    assert!(
        overlap[3].abs_diff(left_only[3]) <= 2,
        "overlap must match non-overlapping alpha (no double-blend seam): left={left_only:?} overlap={overlap:?}"
    );
    assert!(
        right_only[3].abs_diff(left_only[3]) <= 2,
        "right-only must match left-only: left={left_only:?} right={right_only:?}"
    );
}

#[test]
fn headless_gpu_push_layer_backdrop_blur_smooths_high_contrast_stripes() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let mut scene = RenderScene::new();

    // High-contrast 4px black / 4px white vertical stripe backdrop across 120x80 viewport.
    for i in 0..30 {
        let color = if i % 2 == 0 {
            Color::black()
        } else {
            Color::white()
        };
        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new((i * 4) as f32, 0.0, 4.0, 80.0),
            color,
            corner_radius: 0.0,
            border: None,
        });
    }

    // Backdrop-blur glass panel covering center region (30..90, 20..60).
    scene.add_draw_call(DrawCall::PushLayer {
        rect: Rect::new(30.0, 20.0, 60.0, 40.0),
        opacity: 1.0,
        backdrop_blur: 10.0,
        corner_radius: 0.0,
    });
    scene.add_draw_call(DrawCall::PopLayer);

    let frame = renderer
        .render_to_rgba(&scene, Size::new(120.0, 80.0), 1.0)
        .expect("offscreen render");

    // Outside the blurred panel: stripes stay crisp pure black and pure white.
    assert_rgba_near(
        frame.pixel(1, 5),
        [0, 0, 0, 255],
        1,
        "unblurred black stripe",
    );
    assert_rgba_near(
        frame.pixel(5, 5),
        [255, 255, 255, 255],
        1,
        "unblurred white stripe",
    );

    // Inside the blurred panel: 50/50 black & white stripes average to 0.5 linear light,
    // which encodes in sRGB as linear_to_srgb(0.5) ≈ 188 (not nonlinear 128).
    let blurred_on_black = frame.pixel(57, 40);
    let blurred_on_white = frame.pixel(61, 40);
    assert!(
        (165..=210).contains(&blurred_on_black[0]),
        "blurred black stripe should converge to linear-light 50% gray (~188 sRGB): {blurred_on_black:?}"
    );
    assert!(
        (165..=210).contains(&blurred_on_white[0]),
        "blurred white stripe should converge to linear-light 50% gray (~188 sRGB): {blurred_on_white:?}"
    );
    assert!(
        blurred_on_black[0].abs_diff(blurred_on_white[0]) < 30,
        "blurred adjacent stripes should converge in luminance: black={blurred_on_black:?} white={blurred_on_white:?}"
    );
}

#[test]
fn headless_gpu_msaa_4x_renders_antialiased_rounded_box() {
    let mut renderer = GpuRenderer::new_headless_msaa(4).expect("headless 4x MSAA GPU");
    assert_eq!(renderer.sample_count(), 4);

    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(10.0, 10.0, 80.0, 60.0),
        color: Color::rgb(40, 160, 240),
        corner_radius: 16.0,
        border: None,
    });

    let frame = renderer
        .render_to_rgba(&scene, Size::new(100.0, 80.0), 1.0)
        .expect("MSAA offscreen render");

    assert_rgba_near(frame.pixel(50, 40), [40, 160, 240, 255], 2, "MSAA center");
    assert_rgba_near(
        frame.pixel(10, 10),
        [0, 0, 0, 0],
        0,
        "MSAA rounded corner cut",
    );
    // Rounded arc edge has smooth intermediate anti-aliased alpha pixels.
    let mut has_aa_pixel = false;
    for y in 10..26 {
        for x in 10..26 {
            let a = frame.pixel(x, y)[3];
            if a > 10 && a < 245 {
                has_aa_pixel = true;
            }
        }
    }
    assert!(
        has_aa_pixel,
        "expected anti-aliased rounded corner edge under 4x MSAA"
    );
}

#[test]
fn headless_gpu_uses_srgb_target_and_blends_in_linear_light() {
    use ironside_core::style::LinearGradient;

    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    assert!(
        renderer.texture_format().is_srgb(),
        "headless renderer must use an sRGB render target, got {:?}",
        renderer.texture_format()
    );

    // Upload an opaque mid-tone image and a 50%-alpha white image to verify zero double-gamma.
    let opaque_mid: Vec<u8> = [128u8, 64, 192, 255].repeat(16);
    renderer
        .upload_rgba_texture(ImageId::new(501), 4, 4, &opaque_mid)
        .expect("upload opaque mid");
    let half_white: Vec<u8> = [255u8, 255, 255, 128].repeat(16);
    renderer
        .upload_rgba_texture(ImageId::new(502), 4, 4, &half_white)
        .expect("upload half white");

    let mut scene = RenderScene::new();
    // 1. Black backdrop + 50% white rect -> linear 0.5 -> sRGB ~188 (nonlinear would wrongly give ~128).
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 120.0, 40.0),
        color: Color::black(),
        corner_radius: 0.0,
        border: None,
    });
    let half_rect = scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(5.0, 5.0, 30.0, 30.0),
        color: Color::white(),
        corner_radius: 0.0,
        border: None,
    });
    scene.set_opacity(half_rect, 0.5);

    // 2. Half-white image over black backdrop -> also linear 0.5 -> sRGB ~188.
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(45.0, 5.0, 30.0, 30.0),
        image_id: ImageId::new(502),
        alt_text: None,
    });

    // 3. Opaque mid-tone image -> exact sRGB roundtrip [128, 64, 192, 255] with no gamma washout.
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(85.0, 5.0, 30.0, 30.0),
        image_id: ImageId::new(501),
        alt_text: None,
    });

    // 4. Red -> Green horizontal linear gradient: midpoint (0.5, 0.5, 0.0) in linear light -> (~188, ~188, 0).
    scene.add_draw_call(DrawCall::GradientRect {
        rect: Rect::new(0.0, 50.0, 120.0, 30.0),
        gradient: LinearGradient {
            angle_deg: 90.0,
            start: Color::rgb(255, 0, 0),
            end: Color::rgb(0, 255, 0),
        },
        corner_radius: 0.0,
    });

    let frame = renderer
        .render_to_rgba(&scene, Size::new(120.0, 90.0), 1.0)
        .expect("render sRGB linear-light scene");

    assert_rgba_near(
        frame.pixel(20, 20),
        [188, 188, 188, 255],
        3,
        "50% white rect over black in linear sRGB",
    );
    assert_rgba_near(
        frame.pixel(60, 20),
        [188, 188, 188, 255],
        3,
        "50% white image over black in linear sRGB",
    );
    assert_rgba_near(
        frame.pixel(100, 20),
        [128, 64, 192, 255],
        2,
        "opaque sRGB image roundtrip without double-gamma",
    );
    assert_rgba_near(
        frame.pixel(60, 65),
        [188, 188, 0, 255],
        5,
        "red-to-green gradient midpoint in linear light",
    );
}
