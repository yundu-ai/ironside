//! Pixel-level tests for native `DrawCall::RichText` multi-style rendering, cross-span wrapping,
//! incremental dirty-rect parity, and arbitrary 2D affine transforms in `SoftwareRenderer`.

use ironside_core::geometry::{Point, Rect, Size, Transform};
use ironside_core::rich_text::TextSpan;
use ironside_core::scene::{DrawCall, RenderScene, SceneTextStyle};
use ironside_core::style::{Color, TextModifiers};
use ironside_render_software::{SoftwareFrame, SoftwareRenderer};

fn count_pixels(
    frame: &SoftwareFrame,
    x0: u32,
    y0: u32,
    x1: u32,
    y1: u32,
    pred: impl Fn([u8; 4]) -> bool,
) -> usize {
    let mut n = 0;
    for y in y0..y1.min(frame.height) {
        for x in x0..x1.min(frame.width) {
            if let Some(px) = frame.pixel(x, y)
                && pred(px)
            {
                n += 1;
            }
        }
    }
    n
}

fn ink_bbox(frame: &SoftwareFrame, pred: impl Fn([u8; 4]) -> bool) -> Option<(u32, u32, u32, u32)> {
    let (mut min_x, mut min_y, mut max_x, mut max_y) = (u32::MAX, u32::MAX, 0u32, 0u32);
    for y in 0..frame.height {
        for x in 0..frame.width {
            if let Some(px) = frame.pixel(x, y)
                && pred(px)
            {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
    }
    (min_x <= max_x && min_y <= max_y).then_some((min_x, min_y, max_x, max_y))
}

#[test]
fn software_renders_rich_text_multicolor_bg_decorations_wrap_and_dirty_diff_parity() {
    let build = |second_color: Color| {
        let mut scene = RenderScene::new();
        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(0.0, 0.0, 220.0, 140.0),
            color: Color::rgb(10, 12, 16),
            corner_radius: 0.0,
            border: None,
        });
        scene.add_styled_rich_text(
            Point::new(12.0, 12.0),
            vec![
                TextSpan::plain("HIGH ")
                    .bold()
                    .color(Color::rgb(255, 60, 60))
                    .background(Color::rgb(20, 50, 220)),
                TextSpan::plain("ITAL ")
                    .italic()
                    .underline()
                    .color(second_color),
                TextSpan::plain("WRAPPED_SPAN_NEXT_LINE")
                    .monospace()
                    .strikethrough()
                    .color(Color::rgb(250, 220, 30)),
            ],
            Color::white(),
            18.0,
            TextModifiers::NONE,
            SceneTextStyle {
                box_width: Some(120.0),
                ..Default::default()
            },
        );
        scene
    };

    let mut renderer = SoftwareRenderer::new();
    let vp = Size::new(220.0, 140.0);
    let scene_a = build(Color::rgb(40, 240, 90));
    let (frame_a, _) = renderer
        .render_to_rgba_incremental(&scene_a, vp, 1.0)
        .expect("initial rich text render");

    let red_px = count_pixels(&frame_a, 0, 0, 220, 55, |p| {
        p[0] > 160 && p[1] < 110 && p[2] < 120
    });
    let blue_bg_px = count_pixels(&frame_a, 0, 0, 220, 55, |p| {
        p[2] > 150 && p[0] < 90 && p[1] < 110
    });
    let green_px = count_pixels(&frame_a, 0, 0, 220, 75, |p| {
        p[1] > 150 && p[0] < 100 && p[2] < 120
    });
    let yellow_lower = count_pixels(&frame_a, 0, 32, 220, 140, |p| {
        p[0] > 160 && p[1] > 140 && p[2] < 90
    });

    assert!(red_px > 20, "expected red first-span pixels, got {red_px}");
    assert!(
        blue_bg_px > 40,
        "expected blue first-span background pixels, got {blue_bg_px}"
    );
    assert!(
        green_px > 25,
        "expected green italic+underline span pixels, got {green_px}"
    );
    assert!(
        yellow_lower > 30,
        "expected wrapped yellow span on lower line, got {yellow_lower}"
    );

    // Incremental update changing second span color matches full redraw byte-for-byte.
    let scene_b = build(Color::rgb(240, 60, 220));
    let (inc_b, _) = renderer
        .render_to_rgba_incremental(&scene_b, vp, 1.0)
        .expect("incremental rich text redraw");
    let full_b = renderer
        .render_to_rgba(&scene_b, vp, 1.0)
        .expect("full rich text redraw");
    assert_eq!(
        inc_b.pixels, full_b.pixels,
        "incremental rich text redraw must match full redraw byte-for-byte"
    );
}

#[test]
fn software_applies_2d_affine_rotation_scale_and_mirror_to_text_and_rich_text() {
    let mut renderer = SoftwareRenderer::new();
    let vp = Size::new(200.0, 200.0);
    let is_bright = |p: [u8; 4]| p[0] > 120 && p[1] > 120 && p[2] > 120;

    // 1. Baseline horizontal text.
    let mut base_scene = RenderScene::new();
    base_scene.add_styled_text(
        Point::new(20.0, 20.0),
        "HHHHHH",
        Color::white(),
        18.0,
        TextModifiers::UNDERLINE,
    );
    let base_frame = renderer
        .render_to_rgba(&base_scene, vp, 1.0)
        .expect("baseline text");
    let (bx0, by0, bx1, by1) = ink_bbox(&base_frame, is_bright).expect("baseline ink");
    let (base_w, base_h) = (bx1 - bx0, by1 - by0);
    let base_lit = count_pixels(&base_frame, 0, 0, 200, 200, is_bright);
    assert!(
        base_w > base_h * 2,
        "baseline horizontal text must be wider than tall: w={base_w}, h={base_h}"
    );

    // 2. 90-degree clockwise rotation: (x, y) -> (140 - y, x).
    let mut rot_scene = RenderScene::new();
    let rot_idx = rot_scene.add_styled_text(
        Point::new(20.0, 20.0),
        "HHHHHH",
        Color::white(),
        18.0,
        TextModifiers::UNDERLINE,
    );
    rot_scene.set_draw_transform(
        rot_idx,
        Transform {
            a: 0.0,
            b: 1.0,
            c: -1.0,
            d: 0.0,
            e: 140.0,
            f: 0.0,
        },
    );
    let rot_frame = renderer
        .render_to_rgba(&rot_scene, vp, 1.0)
        .expect("rotated text");
    let (rx0, ry0, rx1, ry1) = ink_bbox(&rot_frame, is_bright).expect("rotated ink");
    let (rot_w, rot_h) = (rx1 - rx0, ry1 - ry0);
    assert!(
        rot_h > rot_w * 2,
        "90-deg rotated text must be taller than wide: w={rot_w}, h={rot_h}"
    );

    // 3. 2x scale.
    let mut scale_scene = RenderScene::new();
    let scale_idx = scale_scene.add_styled_text(
        Point::new(15.0, 15.0),
        "HHHHHH",
        Color::white(),
        18.0,
        TextModifiers::UNDERLINE,
    );
    scale_scene.set_draw_transform(scale_idx, Transform::scale(2.0, 2.0));
    let scale_frame = renderer
        .render_to_rgba(&scale_scene, vp, 1.0)
        .expect("scaled text");
    let (sx0, sy0, sx1, sy1) = ink_bbox(&scale_frame, is_bright).expect("scaled ink");
    let scale_lit = count_pixels(&scale_frame, 0, 0, 200, 200, is_bright);
    assert!(
        (sx1 - sx0) > (base_w * 3) / 2 && (sy1 - sy0) > (base_h * 3) / 2,
        "2x scaled bbox ({}x{}) should double baseline ({}x{})",
        sx1 - sx0,
        sy1 - sy0,
        base_w,
        base_h
    );
    assert!(
        scale_lit > base_lit * 2,
        "2x scaled ink pixels ({scale_lit}) should exceed 2x baseline ({base_lit})"
    );

    // 4. Horizontal mirror on two-color RichText swaps red and blue sides.
    let make_mirror_scene = |mirrored: bool| {
        let mut s = RenderScene::new();
        let idx = s.add_rich_text(
            Point::new(20.0, 40.0),
            vec![
                TextSpan::plain("MMMM")
                    .bold()
                    .color(Color::rgb(255, 40, 40))
                    .background(Color::rgb(200, 20, 20)),
                TextSpan::plain("MMMM")
                    .bold()
                    .color(Color::rgb(40, 90, 255))
                    .background(Color::rgb(20, 50, 220)),
            ],
            Color::white(),
            20.0,
        );
        if mirrored {
            s.set_draw_transform(
                idx,
                Transform::flip_horizontal_in_rect(Rect::new(20.0, 40.0, 140.0, 30.0)),
            );
        }
        s
    };
    let is_red = |p: [u8; 4]| p[0] > 150 && p[2] < 80;
    let is_blue = |p: [u8; 4]| p[2] > 150 && p[0] < 80;

    let normal = renderer
        .render_to_rgba(&make_mirror_scene(false), vp, 1.0)
        .expect("normal rich text");
    let flipped = renderer
        .render_to_rgba(&make_mirror_scene(true), vp, 1.0)
        .expect("mirrored rich text");

    let (nrx0, _, nrx1, _) = ink_bbox(&normal, is_red).expect("normal red");
    let (nbx0, _, nbx1, _) = ink_bbox(&normal, is_blue).expect("normal blue");
    assert!((nrx0 + nrx1) < (nbx0 + nbx1), "normal red is left of blue");

    let (frx0, _, frx1, _) = ink_bbox(&flipped, is_red).expect("flipped red");
    let (fbx0, _, fbx1, _) = ink_bbox(&flipped, is_blue).expect("flipped blue");
    assert!(
        (fbx0 + fbx1) < (frx0 + frx1),
        "mirrored blue must be left of red"
    );
}
