use std::sync::Arc;

use ironside_core::geometry::{Rect, Size};
use ironside_core::scene::{Color, DrawCall, ImageId, RenderScene};
use ironside_core::semantic::{VectorGraphicData, VectorPrimitive};
use ironside_render_gpu::GpuRenderer;

fn assert_rgba_near(actual: [u8; 4], expected: [u8; 4], tol: u8, label: &str) {
    for i in 0..4 {
        assert!(
            actual[i].abs_diff(expected[i]) <= tol,
            "{label}: channel {i} expected {expected:?}, got {actual:?}"
        );
    }
}

fn solid_rgba(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
    let mut out = Vec::with_capacity((width * height * 4) as usize);
    for _ in 0..(width * height) {
        out.extend_from_slice(&color);
    }
    out
}

#[test]
fn headless_gpu_uploads_updates_and_evicts_rgba8_textures() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");

    assert!(
        renderer
            .upload_rgba_texture(ImageId::new(1), 4, 4, &[0u8; 12])
            .is_err()
    );
    assert!(
        renderer
            .upload_rgba_texture(ImageId::new(1u64 << 63), 1, 1, &[255, 0, 0, 255])
            .is_err()
    );

    let red_tex = solid_rgba(16, 16, [210, 35, 70, 255]);
    renderer
        .upload_rgba_texture(ImageId::new(10), 16, 16, &red_tex)
        .expect("upload red texture");

    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(10.0, 10.0, 40.0, 40.0),
        image_id: ImageId::new(10),
        alt_text: None,
    });
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(60.0, 10.0, 20.0, 20.0),
        image_id: ImageId::new(999),
        alt_text: None,
    });

    let frame1 = renderer
        .render_to_rgba(&scene, Size::new(100.0, 80.0), 1.0)
        .expect("render frame 1");
    assert_rgba_near(frame1.pixel(30, 30), [210, 35, 70, 255], 2, "red image");
    assert_rgba_near(frame1.pixel(70, 20), [0, 0, 0, 0], 0, "unregistered image");

    let green_tex = solid_rgba(16, 16, [25, 195, 90, 255]);
    renderer
        .upload_rgba_texture(ImageId::new(10), 16, 16, &green_tex)
        .expect("update texture");
    let frame2 = renderer
        .render_to_rgba(&scene, Size::new(100.0, 80.0), 1.0)
        .expect("render frame 2");
    assert_rgba_near(frame2.pixel(30, 30), [25, 195, 90, 255], 2, "updated image");

    renderer.set_texture_cache_limits(2, 64 * 1024);
    renderer
        .upload_rgba_texture(ImageId::new(11), 8, 8, &solid_rgba(8, 8, [0, 0, 255, 255]))
        .expect("upload 11");
    renderer
        .upload_rgba_texture(
            ImageId::new(12),
            8,
            8,
            &solid_rgba(8, 8, [255, 255, 0, 255]),
        )
        .expect("upload 12");
    let (count, _) = renderer.texture_cache_stats();
    assert_eq!(count, 2);

    let frame3 = renderer
        .render_to_rgba(&scene, Size::new(100.0, 80.0), 1.0)
        .expect("render after eviction");
    assert_rgba_near(frame3.pixel(30, 30), [0, 0, 0, 0], 0, "evicted image");
}

#[cfg(feature = "vector")]
#[test]
fn headless_gpu_rasterizes_all_five_vector_primitives_clips_view_box_and_scales_hidpi() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");

    let graphic = Arc::new(VectorGraphicData {
        title: "Five Primitives".into(),
        description: Some("All vector shapes + clip".into()),
        view_box: [0.0, 0.0, 120.0, 100.0],
        primitives: vec![
            VectorPrimitive::Rect {
                x: -30.0,
                y: 10.0,
                width: 60.0,
                height: 30.0,
                rx: None,
                ry: None,
                fill: Some(Color::rgb(220, 40, 40).into()),
                stroke: None,
                stroke_width: None,
                stroke_linecap: None,
                stroke_linejoin: None,
                label: Some("clipped_rect".into()),
            },
            VectorPrimitive::Circle {
                cx: 85.0,
                cy: 25.0,
                r: 15.0,
                fill: Some(Color::rgb(40, 190, 70).into()),
                stroke: None,
                stroke_width: None,
                stroke_linecap: None,
                stroke_linejoin: None,
                label: Some("dot".into()),
            },
            VectorPrimitive::Line {
                x1: 10.0,
                y1: 55.0,
                x2: 110.0,
                y2: 55.0,
                stroke: Some(Color::rgb(250, 210, 30).into()),
                stroke_width: Some(6.0),
                stroke_linecap: None,
                stroke_linejoin: None,
                label: Some("divider".into()),
            },
            VectorPrimitive::Path {
                d: "M 10 90 A 20 20 0 0 1 50 90 Z".into(),
                fill: Some(Color::rgb(45, 110, 235).into()),
                stroke: None,
                stroke_width: None,
                stroke_linecap: None,
                stroke_linejoin: None,
                label: Some("arc_dome".into()),
            },
            VectorPrimitive::Text {
                x: 62.0,
                y: 70.0,
                content: "GPU".into(),
                fill: Some(Color::rgb(245, 245, 245).into()),
                font_size: Some(18.0),
            },
        ],
    });

    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(20.0, 20.0, 120.0, 100.0),
        data: Arc::clone(&graphic),
        current_color: Color::black(),
    });

    let frame = renderer
        .render_to_rgba(&scene, Size::new(160.0, 140.0), 1.0)
        .expect("render vector 1x");

    assert_rgba_near(frame.pixel(35, 45), [220, 40, 40, 255], 3, "rect fill");
    assert_rgba_near(
        frame.pixel(10, 45),
        [0, 0, 0, 0],
        0,
        "clipped left overflow",
    );
    assert_rgba_near(frame.pixel(105, 45), [40, 190, 70, 255], 3, "circle fill");
    assert_rgba_near(frame.pixel(80, 75), [250, 210, 30, 255], 3, "line stroke");
    assert_rgba_near(
        frame.pixel(50, 102),
        [45, 110, 235, 255],
        3,
        "arc path fill",
    );
    let mut text_lit_pixels = 0usize;
    for py in 85..118 {
        for px in 82..135 {
            let p = frame.pixel(px, py);
            if p[0] > 180 && p[1] > 180 && p[2] > 180 && p[3] > 120 {
                text_lit_pixels += 1;
            }
        }
    }
    assert!(
        text_lit_pixels > 0,
        "expected VectorPrimitive::Text to emit visible white pixels"
    );

    let frame_2x = renderer
        .render_to_rgba(&scene, Size::new(160.0, 140.0), 2.0)
        .expect("render vector 2x");
    assert_eq!(frame_2x.width, 320);
    assert_eq!(frame_2x.height, 280);
    assert_rgba_near(
        frame_2x.pixel(70, 90),
        [220, 40, 40, 255],
        3,
        "2x rect fill",
    );
    assert_rgba_near(
        frame_2x.pixel(210, 90),
        [40, 190, 70, 255],
        3,
        "2x circle fill",
    );
    assert_rgba_near(
        frame_2x.pixel(160, 150),
        [250, 210, 30, 255],
        3,
        "2x line stroke",
    );
    assert_rgba_near(
        frame_2x.pixel(100, 204),
        [45, 110, 235, 255],
        3,
        "2x arc path fill",
    );
    assert_rgba_near(
        frame_2x.pixel(20, 90),
        [0, 0, 0, 0],
        0,
        "2x clipped overflow",
    );
}

#[cfg(not(feature = "vector"))]
#[test]
fn headless_gpu_without_vector_feature_safely_skips_vector_graphic() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let graphic = Arc::new(VectorGraphicData {
        title: "Skipped".into(),
        description: None,
        view_box: [0.0, 0.0, 50.0, 50.0],
        primitives: vec![VectorPrimitive::Rect {
            x: 0.0,
            y: 0.0,
            width: 50.0,
            height: 50.0,
            rx: None,
            ry: None,
            fill: Some(Color::rgb(255, 0, 0).into()),
            stroke: None,
            stroke_width: None,
            stroke_linecap: None,
            stroke_linejoin: None,
            label: None,
        }],
    });
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(0.0, 0.0, 50.0, 50.0),
        data: graphic,
        current_color: Color::black(),
    });
    let frame = renderer
        .render_to_rgba(&scene, Size::new(50.0, 50.0), 1.0)
        .expect("offscreen render");
    assert_rgba_near(frame.pixel(25, 25), [0, 0, 0, 0], 0, "vector skipped");
}

#[cfg(all(feature = "vector", feature = "svg"))]
#[test]
fn headless_gpu_resolves_current_color_and_rasterizes_extended_svg_shapes() {
    let svg = r##"
    <svg viewBox="0 0 40 40" fill="none" stroke="currentColor" stroke-width="3"
         stroke-linecap="round" stroke-linejoin="round">
      <rect x="2" y="2" width="36" height="36" rx="6" ry="6" fill="currentColor" stroke="none"/>
      <ellipse cx="20" cy="20" rx="8" ry="5" fill="#ffffff" stroke="none"/>
      <polyline points="6 34 20 26 34 34"/>
      <polygon points="20,4 24,10 16,10" fill="#ffffff" stroke="none"/>
    </svg>
    "##;
    let parsed = ironside_render_gpu::svg::svg_to_vector_graphic(svg).expect("strict svg import");
    let graphic = Arc::new(parsed.graphic);

    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");

    // Render with red current_color
    let mut red_scene = RenderScene::new();
    red_scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(0.0, 0.0, 40.0, 40.0),
        data: Arc::clone(&graphic),
        current_color: Color::rgb(220, 30, 30),
    });
    let red_frame = renderer
        .render_to_rgba(&red_scene, Size::new(40.0, 40.0), 1.0)
        .expect("render red");
    assert_rgba_near(
        red_frame.pixel(6, 20),
        [220, 30, 30, 255],
        5,
        "red currentColor fill",
    );
    assert_rgba_near(
        red_frame.pixel(20, 20),
        [255, 255, 255, 255],
        5,
        "white ellipse center",
    );

    // Render same graphic with blue current_color (must re-rasterize, not serve stale red cache!)
    let mut blue_scene = RenderScene::new();
    blue_scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(0.0, 0.0, 40.0, 40.0),
        data: graphic,
        current_color: Color::rgb(30, 80, 230),
    });
    let blue_frame = renderer
        .render_to_rgba(&blue_scene, Size::new(40.0, 40.0), 1.0)
        .expect("render blue");
    assert_rgba_near(
        blue_frame.pixel(6, 20),
        [30, 80, 230, 255],
        5,
        "blue currentColor fill",
    );
}

#[test]
fn headless_gpu_clips_images_to_independent_four_corner_rounded_clip() {
    use ironside_core::scene::Clip;
    use ironside_core::style::CornerRadii;

    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let magenta = solid_rgba(16, 16, [240, 40, 200, 255]);
    renderer
        .upload_rgba_texture(ImageId::new(77), 16, 16, &magenta)
        .expect("upload magenta");

    let mut scene = RenderScene::new();
    let clip_idx = scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(10.0, 10.0, 80.0, 80.0),
        corner_radius: 0.0,
    }));
    scene.set_corner_radii(
        clip_idx,
        CornerRadii {
            top_left: 28.0,
            top_right: 0.0,
            bottom_right: 28.0,
            bottom_left: 0.0,
        },
    );
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(10.0, 10.0, 80.0, 80.0),
        image_id: ImageId::new(77),
        alt_text: None,
    });
    scene.add_draw_call(DrawCall::PopClip);

    let frame = renderer
        .render_to_rgba(&scene, Size::new(100.0, 100.0), 1.0)
        .expect("render rounded clipped image");

    assert_rgba_near(frame.pixel(50, 50), [240, 40, 200, 255], 2, "image center");
    assert_eq!(
        frame.pixel(12, 12)[3],
        0,
        "image must not bleed outside rounded top-left clip corner"
    );
    assert_eq!(
        frame.pixel(87, 87)[3],
        0,
        "image must not bleed outside rounded bottom-right clip corner"
    );
    assert_rgba_near(
        frame.pixel(87, 12),
        [240, 40, 200, 255],
        2,
        "sharp top-right corner preserved",
    );
    assert_rgba_near(
        frame.pixel(12, 87),
        [240, 40, 200, 255],
        2,
        "sharp bottom-left corner preserved",
    );
}

#[cfg(feature = "vector")]
#[test]
fn headless_gpu_renders_filled_and_stroked_paths_and_reuses_cache_across_resizes() {
    use ironside_core::geometry::Point;
    use ironside_core::scene::{Clip, PathOp};

    let mut renderer = GpuRenderer::new_headless().expect("headless GPU");
    let mut scene = RenderScene::new();

    // 1. Fill-only closed square at (10..50, 10..50), no stroke.
    let fill_only_ops = vec![
        PathOp::MoveTo(Point::new(10.0, 10.0)),
        PathOp::LineTo(Point::new(50.0, 10.0)),
        PathOp::LineTo(Point::new(50.0, 50.0)),
        PathOp::LineTo(Point::new(10.0, 50.0)),
        PathOp::ClosePath,
    ];
    scene.push_filled_path(
        fill_only_ops,
        Some(Color::rgb(35, 200, 95)),
        Color::transparent(),
        0.0,
    );

    // 2. Filled + stroked square at (70..120, 10..60) inside a rounded PushClip.
    scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(70.0, 10.0, 50.0, 50.0),
        corner_radius: 18.0,
    }));
    let fill_and_stroke_ops = vec![
        PathOp::MoveTo(Point::new(70.0, 10.0)),
        PathOp::LineTo(Point::new(120.0, 10.0)),
        PathOp::LineTo(Point::new(120.0, 60.0)),
        PathOp::LineTo(Point::new(70.0, 60.0)),
        PathOp::ClosePath,
    ];
    scene.push_filled_path(
        fill_and_stroke_ops,
        Some(Color::rgb(30, 90, 230)),
        Color::rgb(250, 200, 20),
        6.0,
    );
    scene.add_draw_call(DrawCall::PopClip);

    let frame_small = renderer
        .render_to_rgba(&scene, Size::new(160.0, 100.0), 1.0)
        .expect("render small viewport");
    let stats_after_small = renderer.texture_cache_stats();
    let vec_stats_small = renderer.vector_render_stats();
    assert_eq!(
        stats_after_small.0, 0,
        "simple paths hit native GPU tessellation with zero CPU texture uploads"
    );
    assert_eq!(
        vec_stats_small.gpu_direct_hits, 2,
        "expected both simple paths to hit native GPU tessellation"
    );

    assert_rgba_near(
        frame_small.pixel(30, 30),
        [35, 200, 95, 255],
        3,
        "fill-only path interior",
    );
    assert_rgba_near(
        frame_small.pixel(5, 5),
        [0, 0, 0, 0],
        0,
        "outside fill-only path",
    );
    assert_rgba_near(
        frame_small.pixel(95, 35),
        [30, 90, 230, 255],
        3,
        "fill+stroke path interior",
    );
    assert_rgba_near(
        frame_small.pixel(95, 11),
        [250, 200, 20, 255],
        5,
        "fill+stroke path top stroke",
    );
    assert_eq!(
        frame_small.pixel(71, 11)[3],
        0,
        "filled path must respect rounded clip corner"
    );

    // Resize viewport: path cache key is decoupled from window size so cache stats stay identical!
    let frame_large = renderer
        .render_to_rgba(&scene, Size::new(360.0, 240.0), 1.0)
        .expect("render resized viewport");
    assert_eq!(
        renderer.texture_cache_stats(),
        stats_after_small,
        "resizing the render target must NOT invalidate DrawCall::Path caches"
    );
    assert_rgba_near(
        frame_large.pixel(30, 30),
        [35, 200, 95, 255],
        3,
        "fill-only path after resize",
    );
    assert_rgba_near(
        frame_large.pixel(95, 35),
        [30, 90, 230, 255],
        3,
        "fill+stroke path after resize",
    );
}
