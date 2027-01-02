//! Deterministic cross-driver pixel golden baseline suite for `ironside-render-gpu`.
//!
//! Validates macOS Metal, Windows DX12, and Linux Mesa lavapipe against analytical IEC 61966-2-1
//! linear-sRGB golden expectations with tight tolerances for minor driver rounding & AA deltas.

#[cfg(feature = "vector")]
use std::sync::Arc;

use ironside_core::geometry::{Point, Rect, Size};
#[cfg(feature = "vector")]
use ironside_core::scene::PathOp;
use ironside_core::scene::{Clip, Color, DrawCall, ImageId, RenderScene, SceneTextStyle};
#[cfg(feature = "vector")]
use ironside_core::semantic::{VectorColor, VectorGraphicData, VectorPrimitive};
use ironside_core::style::{
    CornerRadii, FontWeight, LinearGradient, RadialGradient, TextModifiers,
};
use ironside_core::text::TextAlign;
use ironside_render_gpu::{GpuRenderer, HeadlessFrame};

type Probe = (u32, u32, [u8; 4], u8, &'static str);

fn srgb_to_lin(v: u8) -> f32 {
    let c = f32::from(v) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn lin_to_srgb(lin: f32) -> u8 {
    let c = lin.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 {
        c * 12.92
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    };
    (s * 255.0).round().clamp(0.0, 255.0) as u8
}

/// Linear-light interpolation from `a` to `b` by `t` (also opaque Porter-Duff `b` over `a`).
fn lin_mix(a: [u8; 3], b: [u8; 3], t: f32) -> [u8; 4] {
    let ch = |i: usize| lin_to_srgb(srgb_to_lin(a[i]) * (1.0 - t) + srgb_to_lin(b[i]) * t);
    [ch(0), ch(1), ch(2), 255]
}

fn render(r: &mut GpuRenderer, s: &RenderScene, w: f32, h: f32, scale: f32) -> HeadlessFrame {
    r.render_to_rgba(s, Size::new(w, h), scale)
        .expect("offscreen GPU render")
}

fn assert_probes(frame: &HeadlessFrame, probes: &[Probe]) {
    for &(x, y, exp, tol, label) in probes {
        let got = frame.pixel(x, y);
        for i in 0..4 {
            assert!(
                got[i].abs_diff(exp[i]) <= tol,
                "golden '{label}' ({x},{y}) ch {i}: exp {exp:?}±{tol}, got {got:?}"
            );
        }
    }
}

fn count_px(f: &HeadlessFrame, b: [u32; 4], pred: impl Fn([u8; 4]) -> bool) -> usize {
    (b[1]..b[3].min(f.height))
        .flat_map(|y| (b[0]..b[2].min(f.width)).map(move |x| f.pixel(x, y)))
        .filter(|&px| pred(px))
        .count()
}

fn fill(s: &mut RenderScene, r: [f32; 4], c: [u8; 4]) -> usize {
    s.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(r[0], r[1], r[2], r[3]),
        color: Color::rgba(c[0], c[1], c[2], c[3]),
        corner_radius: 0.0,
        border: None,
    })
}

fn push_layer(s: &mut RenderScene, r: [f32; 4], opacity: f32, blur: f32, radius: f32) {
    s.add_draw_call(DrawCall::PushLayer {
        rect: Rect::new(r[0], r[1], r[2], r[3]),
        opacity,
        backdrop_blur: blur,
        corner_radius: radius,
    });
}

fn push_clip4(s: &mut RenderScene, rect: Rect<f32>, r: [f32; 4]) {
    let idx = s.add_draw_call(DrawCall::PushClip(Clip {
        rect,
        corner_radius: 0.0,
    }));
    s.set_corner_radii(
        idx,
        CornerRadii {
            top_left: r[0],
            top_right: r[1],
            bottom_right: r[2],
            bottom_left: r[3],
        },
    );
}

#[test]
fn golden_linear_srgb_blending_gradients_and_bucketed_opacity_layer() {
    let mut r = GpuRenderer::new_headless().expect("headless GPU");
    assert!(r.texture_format().is_srgb());
    let mid = [128u8, 64, 192, 255].repeat(16);
    r.upload_rgba_texture(ImageId::new(901), 4, 4, &mid)
        .expect("upload midtone");

    let mut s = RenderScene::new();
    // Section A: linear sRGB alpha compositing + opaque sRGB texture roundtrip.
    fill(&mut s, [0.0, 0.0, 90.0, 76.0], [0, 0, 0, 255]);
    let hw = fill(&mut s, [6.0, 6.0, 34.0, 30.0], [255, 255, 255, 255]);
    s.set_opacity(hw, 0.5);
    s.add_draw_call(DrawCall::Image {
        rect: Rect::new(48.0, 6.0, 34.0, 30.0),
        image_id: ImageId::new(901),
        alt_text: None,
    });
    fill(&mut s, [6.0, 42.0, 76.0, 28.0], [20, 40, 180, 255]);
    fill(&mut s, [6.0, 42.0, 76.0, 28.0], [240, 120, 20, 128]);

    // Section B: linear & radial gradients interpolated in linear light.
    s.add_draw_call(DrawCall::GradientRect {
        rect: Rect::new(100.0, 10.0, 80.0, 24.0),
        gradient: LinearGradient {
            angle_deg: 90.0,
            start: Color::rgb(255, 0, 0),
            end: Color::rgb(0, 255, 0),
        },
        corner_radius: 0.0,
    });
    s.add_draw_call(DrawCall::RadialGradientRect {
        rect: Rect::new(100.0, 42.0, 80.0, 32.0),
        gradient: RadialGradient {
            center: (0.5, 0.5),
            start: Color::rgb(255, 255, 255),
            end: Color::rgb(16, 48, 224),
        },
        corner_radius: 0.0,
    });

    // Section C: bucketed offscreen opacity layer in lower-right of non-64-aligned 200x140 viewport.
    let lr = [100.0, 82.0, 90.0, 48.0];
    fill(&mut s, lr, [0, 0, 0, 255]);
    push_layer(&mut s, lr, 0.5, 0.0, 14.0);
    s.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(lr[0], lr[1], lr[2], lr[3]),
        corner_radius: 14.0,
    }));
    fill(&mut s, [100.0, 82.0, 60.0, 48.0], [0, 220, 255, 255]);
    fill(&mut s, [130.0, 82.0, 60.0, 48.0], [0, 220, 255, 255]);
    s.add_draw_call(DrawCall::PopClip);
    s.add_draw_call(DrawCall::PopLayer);

    let f = render(&mut r, &s, 200.0, 140.0, 1.0);
    let rm = (40.0_f32).hypot(16.0);
    let (w, b, rd, gn, bl) = ([255; 3], [0; 3], [255, 0, 0], [0, 255, 0], [16, 48, 224]);
    let w50 = lin_mix(b, w, 0.5);
    let on = lin_mix([20, 40, 180], [240, 120, 20], 128.0 / 255.0);
    let c50 = lin_mix(b, [0, 220, 255], 0.5);
    let (g25, g50, g75) = (
        lin_mix(rd, gn, 20.5 / 80.0),
        lin_mix(rd, gn, 40.5 / 80.0),
        lin_mix(rd, gn, 60.5 / 80.0),
    );
    let rc = lin_mix(w, bl, (0.5_f32).hypot(0.5) / rm);
    let ro = lin_mix(w, bl, (35.5_f32).hypot(13.5) / rm);
    assert_probes(
        &f,
        &[
            (22, 20, w50, 4, "50% white over black"),
            (64, 20, [128, 64, 192, 255], 2, "sRGB image roundtrip"),
            (40, 56, on, 4, "50% orange over navy"),
            (120, 22, g25, 5, "linear gradient 25%"),
            (140, 22, g50, 5, "linear gradient 50%"),
            (160, 22, g75, 5, "linear gradient 75%"),
            (140, 58, rc, 5, "radial center"),
            (104, 44, ro, 6, "radial outer"),
            (115, 105, c50, 4, "bucketed layer left"),
            (145, 105, c50, 4, "bucketed layer seam-free"),
            (178, 120, c50, 4, "bucketed layer lower-right"),
            (101, 83, [0, 0, 0, 255], 1, "bucketed layer corner"),
        ],
    );

    // Shrunk viewport reuses the 256x192 pooled layer slot; lower-right must stay 1:1 aligned.
    let mut shrunk = RenderScene::new();
    fill(&mut shrunk, [0.0, 0.0, 120.0, 90.0], [0, 0, 0, 255]);
    push_layer(&mut shrunk, [50.0, 45.0, 62.0, 38.0], 0.5, 0.0, 8.0);
    fill(&mut shrunk, [50.0, 45.0, 62.0, 38.0], [0, 220, 255, 255]);
    shrunk.add_draw_call(DrawCall::PopLayer);
    let sf = render(&mut r, &shrunk, 120.0, 90.0, 1.0);
    assert_probes(&sf, &[(100, 74, c50, 4, "shrunk reused layer slot")]);
}

#[test]
fn golden_nested_rounded_clip_contains_rect_image_and_text() {
    let mut r = GpuRenderer::new_headless().expect("headless GPU");
    let mag = [235u8, 45, 195, 255].repeat(256);
    r.upload_rgba_texture(ImageId::new(902), 16, 16, &mag)
        .expect("upload magenta");

    let b = Rect::new(10.0, 10.0, 180.0, 120.0);
    let mut s = RenderScene::new();
    // Outer (TL=34, BL=24) -> intermediate rectangular clip -> inner (TR=34, BR=34).
    push_clip4(&mut s, b, [34.0, 0.0, 0.0, 24.0]);
    s.add_draw_call(DrawCall::PushClip(Clip {
        rect: b,
        corner_radius: 0.0,
    }));
    push_clip4(&mut s, b, [0.0, 34.0, 34.0, 0.0]);

    fill(&mut s, [10.0, 10.0, 95.0, 120.0], [30, 190, 220, 255]);
    s.add_draw_call(DrawCall::Image {
        rect: Rect::new(105.0, 10.0, 85.0, 120.0),
        image_id: ImageId::new(902),
        alt_text: None,
    });
    for row in 0..7 {
        s.add_draw_call(DrawCall::Text {
            position: Point::new(8.0, 8.0 + row as f32 * 18.0),
            text: "██████████████████".into(),
            color: Color::rgb(255, 224, 40),
            font_size: 20.0,
        });
    }
    s.add_draw_call(DrawCall::PopClip);
    s.add_draw_call(DrawCall::PopClip);
    fill(&mut s, [185.0, 125.0, 5.0, 5.0], [230, 40, 40, 255]);
    s.add_draw_call(DrawCall::PopClip);

    let corners = [
        ("TL", [10u32, 10, 19, 19]),
        ("TR", [181, 10, 190, 19]),
        ("BL", [10, 124, 16, 130]),
        ("BR", [181, 122, 184, 130]),
    ];
    for scale in [1.0_f32, 2.0_f32] {
        let f = render(&mut r, &s, 200.0, 140.0, scale);
        let k = scale as u32;
        let yellow = |p: [u8; 4]| p[0] > 180 && p[1] > 160 && p[2] < 100 && p[3] > 200;
        let min_hits = 25 * (k * k) as usize;
        assert!(count_px(&f, [45 * k, 40 * k, 95 * k, 100 * k], yellow) > min_hits);
        assert!(count_px(&f, [110 * k, 40 * k, 155 * k, 100 * k], yellow) > min_hits);
        for (tag, c) in corners {
            let leaks = count_px(&f, [c[0] * k, c[1] * k, c[2] * k, c[3] * k], |p| p[3] > 0);
            assert_eq!(leaks, 0, "{tag} rounded corner bleed at {scale}x");
        }
        assert_probes(&f, &[(187 * k, 127 * k, [230, 40, 40, 255], 3, "BR")]);
    }
}

#[test]
fn golden_roi_downsampled_backdrop_blur_convergence_1x_and_msaa4x() {
    let mut s = RenderScene::new();
    let palette = [[0, 0, 0, 255], [255, 255, 255, 255]];
    for i in 0..55 {
        fill(&mut s, [i as f32 * 4.0, 0.0, 4.0, 120.0], palette[i % 2]);
    }
    // Left panel triggers 4x ROI downsample (blur <= 16); right triggers 8x (blur > 16).
    for (x, blur) in [(20.0_f32, 10.0_f32), (120.0_f32, 20.0_f32)] {
        push_layer(&mut s, [x, 20.0, 80.0, 80.0], 1.0, blur, 18.0);
        s.add_draw_call(DrawCall::PopLayer);
    }

    let target = lin_to_srgb(0.5);
    for msaa in [1u32, 4u32] {
        let mut r = GpuRenderer::new_headless_msaa(msaa).expect("headless GPU");
        assert!(matches!(r.sample_count(), 1 | 4));
        let f1 = render(&mut r, &s, 220.0, 120.0, 1.0);
        let f2 = render(&mut r, &s, 220.0, 120.0, 1.0);
        assert_eq!(f1.pixels, f2.pixels, "ROI blur deterministic (msaa={msaa})");

        assert_probes(
            &f1,
            &[
                (2, 10, [0, 0, 0, 255], 1, "outer black stripe"),
                (6, 10, [255, 255, 255, 255], 1, "outer white stripe"),
                (109, 60, [255, 255, 255, 255], 1, "center gap white stripe"),
                (21, 21, [255, 255, 255, 255], 2, "left rounded exterior cut"),
                (121, 21, [0, 0, 0, 255], 2, "right rounded exterior cut"),
            ],
        );

        for (name, x0, x1) in [("4x-ROI", 44u32, 76u32), ("8x-ROI", 144u32, 176u32)] {
            let (mut sum, mut n, mut lo, mut hi) = (0u64, 0u64, 255u8, 0u8);
            for y in 44..76 {
                for x in x0..x1 {
                    let px = f1.pixel(x, y);
                    assert_eq!(px[3], 255, "{name} msaa={msaa} alpha drift");
                    assert!(px[0].max(px[1]).max(px[2]) - px[0].min(px[1]).min(px[2]) <= 3);
                    sum += u64::from(px[0]);
                    n += 1;
                    lo = lo.min(px[0]);
                    hi = hi.max(px[0]);
                }
            }
            let mean = (sum / n) as u8;
            assert!(mean.abs_diff(target) <= 18, "{name}: {mean} vs {target}");
            assert!(hi - lo <= 32, "{name}: spread {lo}..={hi}");
        }
    }
}

#[cfg(feature = "vector")]
#[test]
fn golden_vector_path_fill_stroke_and_vector_graphic_primitives() {
    let mut r = GpuRenderer::new_headless().expect("headless GPU");
    let mut s = RenderScene::new();
    let bg = [24u8, 28, 36, 255];
    fill(&mut s, [0.0, 0.0, 220.0, 140.0], bg);

    // 1. Fill-only closed Bezier loop (Quadratic + Cubic).
    s.push_filled_path(
        vec![
            PathOp::MoveTo(Point::new(12.0, 52.0)),
            PathOp::QuadraticCurveTo {
                control: Point::new(37.0, 6.0),
                end: Point::new(62.0, 52.0),
            },
            PathOp::CubicCurveTo {
                control1: Point::new(62.0, 88.0),
                control2: Point::new(12.0, 88.0),
                end: Point::new(12.0, 52.0),
            },
            PathOp::ClosePath,
        ],
        Some(Color::rgb(36, 204, 112)),
        Color::transparent(),
        0.0,
    );

    // 2. Filled + stroked closed path inside a rounded PushClip.
    s.add_draw_call(DrawCall::PushClip(Clip {
        rect: Rect::new(76.0, 16.0, 56.0, 56.0),
        corner_radius: 18.0,
    }));
    let sq = vec![
        PathOp::MoveTo(Point::new(76.0, 16.0)),
        PathOp::LineTo(Point::new(132.0, 16.0)),
        PathOp::LineTo(Point::new(132.0, 72.0)),
        PathOp::LineTo(Point::new(76.0, 72.0)),
        PathOp::ClosePath,
    ];
    let (pf, ps) = (Some(Color::rgb(34, 102, 232)), Color::rgb(248, 198, 28));
    s.push_filled_path(sq, pf, ps, 6.0);
    s.add_draw_call(DrawCall::PopClip);

    // 3. VectorGraphic combining currentColor, viewBox hard clip, circle, and SVG arc path fill.
    let graphic = Arc::new(VectorGraphicData {
        title: "Cross-driver vector golden".into(),
        description: None,
        view_box: [0.0, 0.0, 64.0, 108.0],
        primitives: vec![
            VectorPrimitive::Rect {
                x: -20.0,
                y: 6.0,
                width: 44.0,
                height: 24.0,
                rx: None,
                ry: None,
                fill: Some(VectorColor::current_color()),
                stroke: None,
                stroke_width: None,
                stroke_linecap: None,
                stroke_linejoin: None,
                label: None,
            },
            VectorPrimitive::Circle {
                cx: 44.0,
                cy: 52.0,
                r: 14.0,
                fill: Some(Color::rgb(42, 196, 86).into()),
                stroke: None,
                stroke_width: None,
                stroke_linecap: None,
                stroke_linejoin: None,
                label: None,
            },
            VectorPrimitive::Path {
                d: "M 8 98 A 22 22 0 0 1 52 98 Z".into(),
                fill: Some(Color::rgb(52, 132, 240).into()),
                stroke: None,
                stroke_width: None,
                stroke_linecap: None,
                stroke_linejoin: None,
                label: None,
            },
        ],
    });
    s.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(144.0, 16.0, 64.0, 108.0),
        data: graphic,
        current_color: Color::rgb(228, 68, 92),
    });

    for scale in [1.0_f32, 2.0_f32] {
        let f = render(&mut r, &s, 220.0, 140.0, scale);
        let k = scale as u32;
        assert_probes(
            &f,
            &[
                (37 * k, 52 * k, [36, 204, 112, 255], 4, "bezier path fill"),
                (10 * k, 12 * k, bg, 2, "outside bezier path"),
                (104 * k, 44 * k, [34, 102, 232, 255], 4, "clipped path fill"),
                (104 * k, 17 * k, [248, 198, 28, 255], 5, "path stroke"),
                (78 * k, 18 * k, bg, 2, "rounded clip cuts path"),
                (154 * k, 34 * k, [228, 68, 92, 255], 4, "currentColor rect"),
                (138 * k, 34 * k, bg, 2, "viewBox hard clip"),
                (188 * k, 68 * k, [42, 196, 86, 255], 4, "vector circle"),
                (174 * k, 106 * k, [52, 132, 240, 255], 4, "vector arc path"),
            ],
        );
    }
}

#[test]
fn golden_multisize_multilingual_text_and_multipage_glyph_atlas() {
    let mut r = GpuRenderer::new_headless().expect("headless GPU");
    let mut s = RenderScene::new();
    fill(&mut s, [0.0, 0.0, 360.0, 200.0], [0, 0, 0, 255]);

    for (y, size, color) in [
        (8.0_f32, 12.0_f32, Color::rgb(96, 192, 255)),
        (32.0, 22.0, Color::rgb(255, 220, 40)),
        (68.0, 36.0, Color::rgb(56, 232, 124)),
    ] {
        s.add_draw_call(DrawCall::Text {
            position: Point::new(12.0, y),
            text: "Ironside 0123".into(),
            color,
            font_size: size,
        });
    }
    s.add_rich_styled_text(
        Point::new(12.0, 126.0),
        "Hello 中文 日本語 Café ΑΒΓ Привет\n居中第二行 Aligned",
        Color::white(),
        20.0,
        TextModifiers::BOLD.union(TextModifiers::UNDERLINE),
        SceneTextStyle {
            font_family: Some("NonExistentGoldenFont, sans-serif".into()),
            font_weight: Some(FontWeight::SemiBold),
            line_height: Some(1.35),
            letter_spacing: Some(1.0),
            text_align: Some(TextAlign::Center),
            box_width: Some(336.0),
            no_wrap: false,
        },
    );

    let f1 = render(&mut r, &s, 360.0, 200.0, 1.0);
    let (h1, m1) = r.text_shaping_cache_stats();
    let f2 = render(&mut r, &s, 360.0, 200.0, 1.0);
    let (h2, m2) = r.text_shaping_cache_stats();
    assert_eq!(f1.pixels, f2.pixels, "text rendering deterministic");
    assert_eq!(m1, m2, "steady frame must hit shaping LRU cache");
    assert!(h2 >= h1 + 4, "expected >=4 hits, got {h1} -> {h2}");

    let l12 = count_px(&f1, [0, 4, 360, 28], |p| p[2] > 100 && p[0] < 160);
    let l22 = count_px(&f1, [0, 28, 360, 64], |p| p[0] > 120 && p[2] < 80);
    let l36 = count_px(&f1, [0, 64, 360, 120], |p| p[1] > 120 && p[0] < 100);
    assert!(l12 > 20 && l22 > l12 && l36 > l22, "{l12}<{l22}<{l36}");

    let white = |p: [u8; 4]| p[0] > 120 && p[1] > 120 && p[2] > 120;
    assert!(count_px(&f1, [0, 122, 360, 158], white) > 40, "line 1");
    assert!(count_px(&f1, [0, 158, 360, 198], white) > 25, "line 2");

    // Multi-page glyph atlas spillover: 4 large HiDPI sizes x 93 ASCII chars (~372 CacheKeys at
    // 96..144px physical height) overflow one 1024x1024 atlas page across all OS font stacks.
    let mut atlas = RenderScene::new();
    fill(&mut atlas, [0.0, 0.0, 480.0, 260.0], [0, 0, 0, 255]);
    let ascii: String = (0x21u8..=0x7Eu8).map(char::from).collect();
    for (band, size) in [48.0_f32, 56.0, 64.0, 72.0].into_iter().enumerate() {
        for (row, chunk) in ascii.as_bytes().chunks(31).enumerate() {
            atlas.add_draw_call(DrawCall::Text {
                position: Point::new(4.0, 4.0 + band as f32 * 64.0 + row as f32 * 16.0),
                text: std::str::from_utf8(chunk).expect("ascii").to_string(),
                color: Color::white(),
                font_size: size,
            });
        }
    }
    let af1 = render(&mut r, &atlas, 480.0, 260.0, 2.0);
    let af2 = render(&mut r, &atlas, 480.0, 260.0, 2.0);
    assert_eq!(af1.pixels, af2.pixels, "multi-page atlas deterministic");
    assert!(count_px(&af1, [0, 0, af1.width, 140], |p| p[0] > 120) > 200);
    assert!(count_px(&af1, [0, 360, af1.width, af1.height], |p| p[0] > 120) > 200);
}
