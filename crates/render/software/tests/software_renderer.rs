//! Integration tests for pure-Rust CPU `SoftwareRenderer` (ADR-0029 §3–4):
//! - Full primitive rendering (solid/rounded rect, borders, gradients, shadows, clips, opacity layers,
//!   images, vector paths/graphics, text, HiDPI).
//! - Incremental dirty-region partial redraws matching full redraws byte-for-byte.

use std::sync::Arc;

use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::render::Renderer;
use ironside_core::scene::{Clip, DrawCall, ImageId, PathOp, RenderScene, SceneTextStyle};
use ironside_core::semantic::{VectorColor, VectorGraphicData, VectorPrimitive};
use ironside_core::style::{
    Border, BorderStyle, BoxShadow, Color, CornerRadii, LinearGradient, TextModifiers,
};
use ironside_engine::dirty_diff::DirtyRegions;
use ironside_render_software::SoftwareRenderer;

fn build_rich_scene(caret_visible: bool, status_text: &str) -> RenderScene {
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 240.0, 180.0),
        color: Color::rgb(20, 26, 36),
        corner_radius: 0.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::BoxShadow {
        rect: Rect::new(16.0, 16.0, 208.0, 60.0),
        corner_radius: 10.0,
        shadow: BoxShadow {
            offset_x: 0.0,
            offset_y: 4.0,
            blur_radius: 8.0,
            spread_radius: 0.0,
            color: Color::rgba(0, 0, 0, 120),
        },
    });
    let card_idx = scene.draw_calls.len();
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(16.0, 16.0, 208.0, 60.0),
        color: Color::rgb(36, 48, 68),
        corner_radius: 10.0,
        border: Some(Border {
            width: 2.0,
            color: Color::rgb(96, 180, 255),
            style: BorderStyle::Solid,
        }),
    });
    scene.set_corner_radii(
        card_idx,
        CornerRadii {
            top_left: 14.0,
            top_right: 6.0,
            bottom_right: 14.0,
            bottom_left: 6.0,
        },
    );

    scene.add_draw_call(DrawCall::GradientRect {
        rect: Rect::new(16.0, 96.0, 100.0, 32.0),
        gradient: LinearGradient {
            angle_deg: 90.0,
            start: Color::rgb(220, 60, 60),
            end: Color::rgb(60, 80, 230),
        },
        corner_radius: 6.0,
    });

    scene.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(128.0, 96.0, 40.0, 32.0),
        corner_radius: 8.0,
    }));
    scene.add_draw_call(DrawCall::Image {
        image_id: ImageId(7),
        rect: Rect::new(128.0, 96.0, 40.0, 32.0),
        alt_text: None,
    });
    scene.add_draw_call(DrawCall::PopClip);

    scene.add_draw_call(DrawCall::PushLayer {
        rect: Rect::new(176.0, 96.0, 48.0, 32.0),
        opacity: 0.5,
        backdrop_blur: 0.0,
        corner_radius: 0.0,
    });
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(176.0, 96.0, 30.0, 32.0),
        color: Color::rgb(60, 220, 110),
        corner_radius: 4.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(192.0, 96.0, 32.0, 32.0),
        color: Color::rgb(60, 220, 110),
        corner_radius: 4.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::PopLayer);

    let path_idx = scene.draw_calls.len();
    scene.add_draw_call(DrawCall::Path {
        path: vec![
            PathOp::MoveTo(Point::new(20.0, 130.0)),
            PathOp::LineTo(Point::new(50.0, 130.0)),
            PathOp::LineTo(Point::new(35.0, 160.0)),
            PathOp::ClosePath,
        ],
        color: Color::white(),
        stroke_width: 2.0,
    });
    scene.set_path_fill(path_idx, Color::rgb(250, 200, 40));

    let vg = Arc::new(VectorGraphicData {
        title: "Badge".into(),
        description: None,
        view_box: [0.0, 0.0, 40.0, 40.0],
        primitives: vec![VectorPrimitive::Circle {
            cx: 20.0,
            cy: 20.0,
            r: 14.0,
            fill: Some(VectorColor::fixed(Color::rgb(255, 68, 170))),
            stroke: None,
            stroke_width: None,
            stroke_linecap: None,
            stroke_linejoin: None,
            label: None,
        }],
    });
    scene.add_draw_call(DrawCall::VectorGraphic {
        data: vg,
        rect: Rect::new(64.0, 128.0, 36.0, 36.0),
        current_color: Color::white(),
    });

    scene.add_draw_call(DrawCall::Text {
        text: status_text.into(),
        position: Point::new(28.0, 30.0),
        color: Color::rgb(240, 244, 250),
        font_size: 16.0,
    });
    if caret_visible {
        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(196.0, 30.0, 2.0, 18.0),
            color: Color::rgb(80, 220, 255),
            corner_radius: 0.0,
            border: None,
        });
    }
    scene
}

#[test]
fn software_renderer_renders_all_primitives_and_reports_capabilities() {
    let mut renderer = SoftwareRenderer::new();
    assert_eq!(renderer.name(), "SoftwareRenderer");
    assert!(renderer.supports("rectangle"));
    assert!(renderer.supports("dirty_rects"));
    assert!(renderer.supports("software_fallback"));

    let green_4x4 = [40u8, 220, 90, 255].repeat(16);
    renderer
        .upload_rgba_texture(ImageId(7), 4, 4, &green_4x4)
        .expect("upload image");

    let scene = build_rich_scene(true, "Ironside CPU");
    let frame = renderer
        .render_to_rgba(&scene, Size::new(240.0, 180.0), 1.0)
        .expect("software render");
    assert_eq!((frame.width, frame.height), (240, 180));

    assert_eq!(frame.pixel(2, 2), Some([20, 26, 36, 255]));
    let g_left = frame.pixel(22, 112).unwrap();
    let g_right = frame.pixel(110, 112).unwrap();
    assert!(g_left[0] > g_left[2], "left gradient red: {g_left:?}");
    assert!(g_right[2] > g_right[0], "right gradient blue: {g_right:?}");
    let img_px = frame.pixel(148, 112).unwrap();
    assert!(img_px[1] > 180 && img_px[0] < 80, "green image: {img_px:?}");
    assert_eq!(frame.pixel(128, 96), Some([20, 26, 36, 255]));
    let layer_left = frame.pixel(182, 112).unwrap();
    let layer_overlap = frame.pixel(198, 112).unwrap();
    assert_eq!(layer_left, layer_overlap, "opacity group must have no seam");
    let tri_px = frame.pixel(35, 140).unwrap();
    assert!(
        tri_px[0] > 200 && tri_px[1] > 160 && tri_px[2] < 80,
        "tri_px={tri_px:?}"
    );
    let vg_px = frame.pixel(82, 146).unwrap();
    assert!(vg_px[0] > 200 && vg_px[2] > 130, "vg_px={vg_px:?}");
    assert_eq!(frame.pixel(196, 36), Some([80, 220, 255, 255]));
}

#[test]
fn software_incremental_dirty_rect_redraw_matches_full_redraw_byte_for_byte() {
    let mut renderer = SoftwareRenderer::new();
    let green_4x4 = [40u8, 220, 90, 255].repeat(16);
    renderer
        .upload_rgba_texture(ImageId(7), 4, 4, &green_4x4)
        .expect("upload image");

    let viewport = Size::new(240.0, 180.0);
    let scene_a = build_rich_scene(true, "Line 1");
    let (frame_a, dirty_a) = renderer
        .render_to_rgba_incremental(&scene_a, viewport, 1.0)
        .expect("initial full frame");
    assert_eq!(dirty_a, DirtyRegions::FullFrame);
    assert_eq!(renderer.full_redraw_count(), 1);
    assert_eq!(renderer.incremental_redraw_count(), 0);

    let (frame_same, dirty_same) = renderer
        .render_to_rgba_incremental(&scene_a, viewport, 1.0)
        .expect("clean frame");
    assert_eq!(dirty_same, DirtyRegions::Clean);
    assert_eq!(frame_same, frame_a);
    assert_eq!(renderer.full_redraw_count(), 1);
    assert_eq!(renderer.incremental_redraw_count(), 0);

    let scene_b = build_rich_scene(false, "Line 1");
    let (inc_b, dirty_b) = renderer
        .render_to_rgba_incremental(&scene_b, viewport, 1.0)
        .expect("incremental blink off");
    assert!(matches!(dirty_b, DirtyRegions::Regions(ref r) if !r.is_empty()));
    assert_eq!(renderer.incremental_redraw_count(), 1);

    let full_b = renderer
        .render_to_rgba(&scene_b, viewport, 1.0)
        .expect("reference full redraw B");
    assert_eq!(
        inc_b.pixels, full_b.pixels,
        "partial dirty-rect redraw must match full redraw byte-for-byte"
    );

    let scene_c = build_rich_scene(true, "Line 2 updated");
    let (inc_c, dirty_c) = renderer
        .render_to_rgba_incremental(&scene_c, viewport, 1.0)
        .expect("incremental text update");
    assert!(matches!(dirty_c, DirtyRegions::Regions(ref r) if !r.is_empty()));
    assert_eq!(renderer.incremental_redraw_count(), 2);

    let full_c = renderer
        .render_to_rgba(&scene_c, viewport, 1.0)
        .expect("reference full redraw C");
    if inc_c.pixels != full_c.pixels {
        let first = inc_c
            .pixels
            .chunks_exact(4)
            .zip(full_c.pixels.chunks_exact(4))
            .enumerate()
            .find(|(_, (a, b))| a != b)
            .unwrap();
        let px = first.0 as u32 % full_c.width;
        let py = first.0 as u32 / full_c.width;
        panic!(
            "dirty={dirty_c:?} mismatch at ({px},{py}): inc={:?} full={:?}",
            first.1.0, first.1.1
        );
    }
}

/// Finds vertical contiguous ink bands `(start_y, end_y, centroid_y)` of bright text rows.
fn find_text_line_bands(frame: &ironside_render_software::SoftwareFrame) -> Vec<(u32, u32, f32)> {
    let mut bands = Vec::new();
    let mut in_band = false;
    let mut start_y = 0u32;
    let mut weight_sum = 0.0_f64;
    let mut y_weight_sum = 0.0_f64;

    for y in 0..frame.height {
        let mut row_ink = 0.0_f64;
        for x in 0..frame.width {
            let p = frame.pixel(x, y).unwrap();
            if p[0] > 40 && p[1] > 40 && p[2] > 40 {
                row_ink += f64::from(p[0]);
            }
        }
        if row_ink > 0.0 {
            if !in_band {
                in_band = true;
                start_y = y;
                weight_sum = 0.0;
                y_weight_sum = 0.0;
            }
            weight_sum += row_ink;
            y_weight_sum += row_ink * f64::from(y);
        } else if in_band {
            bands.push((start_y, y - 1, (y_weight_sum / weight_sum) as f32));
            in_band = false;
        }
    }
    if in_band {
        bands.push((
            start_y,
            frame.height - 1,
            (y_weight_sum / weight_sum) as f32,
        ));
    }
    bands
}

#[test]
fn software_renderer_respects_line_height_multiplier_for_multiline_text() {
    let mut renderer = SoftwareRenderer::new();
    let font_size = 20.0_f32;

    let render_multiline = |renderer: &mut SoftwareRenderer, lh: f32, scale: f32| {
        let mut scene = RenderScene::new();
        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(0.0, 0.0, 200.0, 140.0),
            color: Color::black(),
            corner_radius: 0.0,
            border: None,
        });
        scene.add_rich_styled_text(
            Point::new(12.0, 10.0),
            "LineA\nLineB",
            Color::white(),
            font_size,
            TextModifiers::NONE,
            SceneTextStyle {
                line_height: Some(lh),
                ..SceneTextStyle::default()
            },
        );
        renderer
            .render_to_rgba(&scene, Size::new(200.0, 140.0), scale)
            .expect("render multiline text")
    };

    for scale in [1.0_f32, 2.0_f32] {
        let frame_1x = render_multiline(&mut renderer, 1.0, scale);
        let frame_2x = render_multiline(&mut renderer, 2.0, scale);

        let bands_1x = find_text_line_bands(&frame_1x);
        let bands_2x = find_text_line_bands(&frame_2x);
        assert_eq!(
            bands_1x.len(),
            2,
            "scale={scale}: expected 2 ink bands for line_height=1.0, got {bands_1x:?}"
        );
        assert_eq!(
            bands_2x.len(),
            2,
            "scale={scale}: expected 2 ink bands for line_height=2.0, got {bands_2x:?}"
        );

        let spacing_1x = bands_1x[1].2 - bands_1x[0].2;
        let spacing_2x = bands_2x[1].2 - bands_2x[0].2;
        let expected_1x = font_size * 1.0 * scale;
        let expected_2x = font_size * 2.0 * scale;
        let expected_delta = expected_2x - expected_1x;

        assert!(
            (spacing_1x - expected_1x).abs() <= 2.5 * scale,
            "scale={scale}: line_height=1.0 spacing expected ~{expected_1x}, got {spacing_1x} (bands={bands_1x:?})"
        );
        assert!(
            (spacing_2x - expected_2x).abs() <= 2.5 * scale,
            "scale={scale}: line_height=2.0 spacing expected ~{expected_2x}, got {spacing_2x} (bands={bands_2x:?})"
        );
        assert!(
            spacing_2x - spacing_1x >= expected_delta - 3.0 * scale,
            "scale={scale}: expected line_height=2.0 spacing ({spacing_2x}) to exceed 1.0 ({spacing_1x}) by ~{expected_delta}px"
        );
    }
}
