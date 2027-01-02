use ironside_core::geometry::{Point, Rect, Size};
use ironside_core::scene::{DrawCall, RenderScene, SceneTextStyle};
use ironside_core::style::{Color, TextModifiers};
use ironside_render_gpu::{GpuRenderer, HeadlessFrame, quantize_horizontal_subpixel_quarter};

const TEST_COLR_FAMILY: &str = "IronsideGpuTestColr";

/// Builds a minimal valid OpenType TTF with:
/// - `'A'` (glyph 1): monochrome solid rectangle `[80..720] x [0..700]` on baseline `y = 0`
/// - `'\u{E001}'` (glyph 2): COLR v0 + CPAL v0 two-layer color glyph on baseline `y = 0`
///   with sky-blue `(0, 180, 255)` outer rect and vivid-green `(40, 240, 60)` inner rect.
fn build_minimal_colr_cpal_font() -> Vec<u8> {
    fn put_u16(b: &mut Vec<u8>, v: u16) {
        b.extend_from_slice(&v.to_be_bytes());
    }
    fn put_i16(b: &mut Vec<u8>, v: i16) {
        b.extend_from_slice(&v.to_be_bytes());
    }
    fn put_u32(b: &mut Vec<u8>, v: u32) {
        b.extend_from_slice(&v.to_be_bytes());
    }
    fn rect_glyph(x0: i16, y0: i16, x1: i16, y1: i16) -> Vec<u8> {
        let mut g = Vec::new();
        put_i16(&mut g, 1);
        put_i16(&mut g, x0);
        put_i16(&mut g, y0);
        put_i16(&mut g, x1);
        put_i16(&mut g, y1);
        put_u16(&mut g, 3);
        put_u16(&mut g, 0);
        g.extend_from_slice(&[0x01, 0x01, 0x01, 0x01]);
        for dx in [x0, 0, x1 - x0, 0] {
            put_i16(&mut g, dx);
        }
        for dy in [y0, y1 - y0, 0, -(y1 - y0)] {
            put_i16(&mut g, dy);
        }
        while g.len() % 4 != 0 {
            g.push(0);
        }
        g
    }

    let glyphs = [
        rect_glyph(100, 0, 500, 600),
        rect_glyph(80, 0, 720, 700),
        rect_glyph(80, 0, 880, 700),
        rect_glyph(80, 0, 880, 700),
        rect_glyph(260, 160, 700, 540),
    ];
    let mut glyf = Vec::new();
    let mut loca = Vec::new();
    for g in &glyphs {
        put_u32(&mut loca, glyf.len() as u32);
        glyf.extend_from_slice(g);
    }
    put_u32(&mut loca, glyf.len() as u32);

    let mut head = vec![0u8; 54];
    head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
    head[16..18].copy_from_slice(&0x000Bu16.to_be_bytes());
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());
    head[38..40].copy_from_slice(&(-200i16).to_be_bytes());
    head[40..42].copy_from_slice(&1000i16.to_be_bytes());
    head[42..44].copy_from_slice(&800i16.to_be_bytes());
    head[50..52].copy_from_slice(&1i16.to_be_bytes());

    let mut hhea = Vec::new();
    put_u32(&mut hhea, 0x0001_0000);
    put_i16(&mut hhea, 800);
    put_i16(&mut hhea, -200);
    put_i16(&mut hhea, 0);
    put_u16(&mut hhea, 960);
    hhea.extend_from_slice(&[0u8; 22]);
    put_u16(&mut hhea, 5);

    let mut maxp = Vec::new();
    put_u32(&mut maxp, 0x0001_0000);
    put_u16(&mut maxp, 5);
    put_u16(&mut maxp, 4);
    put_u16(&mut maxp, 1);
    maxp.resize(32, 0);

    let mut hmtx = Vec::new();
    for _ in 0..5 {
        put_u16(&mut hmtx, 960);
        put_i16(&mut hmtx, 80);
    }

    let mut os2 = vec![0u8; 96];
    os2[0..2].copy_from_slice(&4u16.to_be_bytes());
    os2[4..6].copy_from_slice(&400u16.to_be_bytes());
    os2[6..8].copy_from_slice(&5u16.to_be_bytes());
    os2[62..64].copy_from_slice(&0x0040u16.to_be_bytes());
    os2[64..66].copy_from_slice(&0x0041u16.to_be_bytes());
    os2[66..68].copy_from_slice(&0xE001u16.to_be_bytes());
    os2[68..70].copy_from_slice(&800i16.to_be_bytes());
    os2[70..72].copy_from_slice(&(-200i16).to_be_bytes());
    os2[74..76].copy_from_slice(&800u16.to_be_bytes());
    os2[76..78].copy_from_slice(&200u16.to_be_bytes());

    let mut post = vec![0u8; 32];
    post[0..4].copy_from_slice(&0x0003_0000u32.to_be_bytes());

    let mut cmap = Vec::new();
    put_u16(&mut cmap, 0);
    put_u16(&mut cmap, 1);
    put_u16(&mut cmap, 3);
    put_u16(&mut cmap, 1);
    put_u32(&mut cmap, 12);
    let mut sub = Vec::new();
    put_u16(&mut sub, 4);
    put_u16(&mut sub, 38);
    put_u16(&mut sub, 0);
    put_u16(&mut sub, 6);
    put_u16(&mut sub, 4);
    put_u16(&mut sub, 1);
    put_u16(&mut sub, 2);
    for v in [0x0041u16, 0xE001, 0xFFFF] {
        put_u16(&mut sub, v);
    }
    put_u16(&mut sub, 0);
    for v in [0x0041u16, 0xE001, 0xFFFF] {
        put_u16(&mut sub, v);
    }
    for d in [
        1i16.wrapping_sub(0x0041),
        2i16.wrapping_sub(0xE001u16 as i16),
        1i16,
    ] {
        put_i16(&mut sub, d);
    }
    for _ in 0..3 {
        put_u16(&mut sub, 0);
    }
    cmap.extend_from_slice(&sub);

    let utf16 = |s: &str| -> Vec<u8> { s.encode_utf16().flat_map(u16::to_be_bytes).collect() };
    let name_recs = [
        (1u16, utf16(TEST_COLR_FAMILY)),
        (2u16, utf16("Regular")),
        (4u16, utf16(TEST_COLR_FAMILY)),
        (6u16, utf16(TEST_COLR_FAMILY)),
    ];
    let mut name = Vec::new();
    let storage_off = (6 + name_recs.len() * 12) as u16;
    put_u16(&mut name, 0);
    put_u16(&mut name, name_recs.len() as u16);
    put_u16(&mut name, storage_off);
    let mut str_blob = Vec::new();
    for (id, bytes) in &name_recs {
        put_u16(&mut name, 3);
        put_u16(&mut name, 1);
        put_u16(&mut name, 0x0409);
        put_u16(&mut name, *id);
        put_u16(&mut name, bytes.len() as u16);
        put_u16(&mut name, str_blob.len() as u16);
        str_blob.extend_from_slice(bytes);
    }
    name.extend_from_slice(&str_blob);

    let mut colr = Vec::new();
    put_u16(&mut colr, 0);
    put_u16(&mut colr, 1);
    put_u32(&mut colr, 14);
    put_u32(&mut colr, 20);
    put_u16(&mut colr, 2);
    put_u16(&mut colr, 2);
    put_u16(&mut colr, 0);
    put_u16(&mut colr, 2);
    put_u16(&mut colr, 3);
    put_u16(&mut colr, 0);
    put_u16(&mut colr, 4);
    put_u16(&mut colr, 1);

    let mut cpal = Vec::new();
    put_u16(&mut cpal, 0);
    put_u16(&mut cpal, 2);
    put_u16(&mut cpal, 1);
    put_u16(&mut cpal, 2);
    put_u32(&mut cpal, 14);
    put_u16(&mut cpal, 0);
    cpal.extend_from_slice(&[255, 180, 0, 255]); // BGRA -> RGB(0, 180, 255)
    cpal.extend_from_slice(&[60, 240, 40, 255]); // BGRA -> RGB(40, 240, 60)

    let mut tables: Vec<([u8; 4], Vec<u8>)> = vec![
        (*b"COLR", colr),
        (*b"CPAL", cpal),
        (*b"OS/2", os2),
        (*b"cmap", cmap),
        (*b"glyf", glyf),
        (*b"head", head),
        (*b"hhea", hhea),
        (*b"hmtx", hmtx),
        (*b"loca", loca),
        (*b"maxp", maxp),
        (*b"name", name),
        (*b"post", post),
    ];
    tables.sort_by_key(|(tag, _)| *tag);

    let n = tables.len() as u16;
    let entry_selector = (n as f32).log2().floor() as u16;
    let search_range = (1u16 << entry_selector) * 16;
    let range_shift = n * 16 - search_range;

    let mut out = Vec::new();
    put_u32(&mut out, 0x0001_0000);
    put_u16(&mut out, n);
    put_u16(&mut out, search_range);
    put_u16(&mut out, entry_selector);
    put_u16(&mut out, range_shift);

    let mut offset = 12 + tables.len() * 16;
    for (tag, data) in &tables {
        out.extend_from_slice(tag);
        let csum = data.chunks(4).fold(0u32, |acc, c| {
            let mut w = [0u8; 4];
            w[..c.len()].copy_from_slice(c);
            acc.wrapping_add(u32::from_be_bytes(w))
        });
        put_u32(&mut out, csum);
        put_u32(&mut out, offset as u32);
        put_u32(&mut out, data.len() as u32);
        offset += (data.len() + 3) & !3;
    }
    for (_, data) in tables {
        out.extend_from_slice(&data);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }
    out
}

fn horizontal_luma_centroid(frame: &HeadlessFrame) -> f64 {
    let mut sum_w = 0.0_f64;
    let mut sum_x = 0.0_f64;
    for y in 0..frame.height {
        for x in 0..frame.width {
            let px = frame.pixel(x, y);
            let w = f64::from(px[0]) + f64::from(px[1]) + f64::from(px[2]);
            if w > 0.0 {
                sum_w += w;
                sum_x += w * f64::from(x);
            }
        }
    }
    assert!(sum_w > 0.0, "expected non-empty rendered glyph pixels");
    sum_x / sum_w
}

#[test]
fn subpixel_quarter_quantization_uses_four_bins_below_2x_and_whole_pixels_at_hidpi() {
    assert_eq!(quantize_horizontal_subpixel_quarter(10.00, 1.0), (10, 0));
    assert_eq!(quantize_horizontal_subpixel_quarter(10.25, 1.0), (10, 1));
    assert_eq!(quantize_horizontal_subpixel_quarter(10.50, 1.25), (10, 2));
    assert_eq!(quantize_horizontal_subpixel_quarter(10.75, 1.5), (10, 3));
    assert_eq!(quantize_horizontal_subpixel_quarter(10.95, 1.5), (11, 0));
    assert_eq!(quantize_horizontal_subpixel_quarter(-0.25, 1.0), (-1, 3));
    assert_eq!(quantize_horizontal_subpixel_quarter(f32::NAN, 1.0), (0, 0));

    assert_eq!(quantize_horizontal_subpixel_quarter(10.25, 2.0), (10, 0));
    assert_eq!(quantize_horizontal_subpixel_quarter(10.75, 2.0), (11, 0));
    assert_eq!(quantize_horizontal_subpixel_quarter(10.50, 3.0), (11, 0));
}

#[test]
fn gpu_color_emoji_renders_native_colors_without_red_foreground_tint() {
    let mut renderer = GpuRenderer::new_headless().expect("headless Metal/wgpu adapter available");
    let mut scene = RenderScene::new();
    scene.draw_calls.push(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 180.0, 64.0),
        color: Color::rgb(12, 16, 24),
        corner_radius: 0.0,
        border: None,
    });
    scene.draw_calls.push(DrawCall::Text {
        position: Point::new(8.0, 12.0),
        text: "😀 🌿 🌊 A".to_string(),
        color: Color::rgb(255, 0, 0),
        font_size: 28.0,
    });

    let frame = renderer
        .render_to_rgba(&scene, Size::new(180.0, 64.0), 1.0)
        .expect("headless GPU render succeeds");

    let mut has_red_glyph = false;
    let mut has_green_emoji_px = false;
    let mut has_blue_emoji_px = false;
    for px in frame.pixels.chunks_exact(4) {
        let (r, g, b) = (px[0], px[1], px[2]);
        if r > 180 && g < 40 && b < 40 {
            has_red_glyph = true;
        }
        if g > 100 && g > r.saturating_add(15) {
            has_green_emoji_px = true;
        }
        if b > 100 && b > r.saturating_add(15) {
            has_blue_emoji_px = true;
        }
    }
    assert!(
        has_red_glyph,
        "monochrome R8 glyph ('A') should be tinted by red foreground color"
    );
    assert!(
        has_green_emoji_px && has_blue_emoji_px,
        "color RGBA8 emoji glyphs (🌿/🌊) must preserve multi-channel native colors without red tinting"
    );
}

#[test]
fn gpu_colr_cpal_color_glyph_preserves_multi_channel_rgb_and_baseline_alignment() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU adapter");
    renderer.register_font_bytes(build_minimal_colr_cpal_font());

    let mut scene = RenderScene::new();
    scene.draw_calls.push(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 128.0, 64.0),
        color: Color::rgb(10, 12, 16),
        corner_radius: 0.0,
        border: None,
    });
    scene.add_rich_styled_text(
        Point::new(8.0, 8.0),
        "A\u{E001}",
        Color::rgb(255, 0, 0),
        28.0,
        TextModifiers::NONE,
        SceneTextStyle {
            font_family: Some(TEST_COLR_FAMILY.into()),
            ..SceneTextStyle::default()
        },
    );

    let frame = renderer
        .render_to_rgba(&scene, Size::new(128.0, 64.0), 1.0)
        .expect("render COLR/CPAL + R8 scene");

    let mut red_max_y = 0u32;
    let mut color_max_y = 0u32;
    let mut blue_pixels = 0usize;
    let mut green_pixels = 0usize;
    for y in 0..frame.height {
        for x in 0..frame.width {
            let px = frame.pixel(x, y);
            let (r, g, b) = (px[0], px[1], px[2]);
            if r > 180 && g < 30 && b < 30 {
                red_max_y = red_max_y.max(y);
            }
            if b > 180 && g > 120 && r < 40 {
                blue_pixels += 1;
                color_max_y = color_max_y.max(y);
            }
            if g > 180 && r < 70 && b < 100 {
                green_pixels += 1;
                color_max_y = color_max_y.max(y);
            }
        }
    }
    assert!(red_max_y > 10, "expected red-tinted R8 glyph 'A'");
    assert!(
        blue_pixels > 40,
        "expected sky-blue COLR layer, got {blue_pixels}"
    );
    assert!(
        green_pixels > 20,
        "expected vivid-green COLR layer, got {green_pixels}"
    );
    assert!(
        red_max_y.abs_diff(color_max_y) <= 1,
        "COLR glyph baseline bottom ({color_max_y}) must align with R8 text bottom ({red_max_y})"
    );
}

#[test]
fn gpu_low_dpi_subpixel_positioning_shifts_centroid_while_hidpi_snaps_whole_pixels() {
    let mut renderer = GpuRenderer::new_headless().expect("headless GPU adapter");
    renderer.register_font_bytes(build_minimal_colr_cpal_font());

    let render_at = |renderer: &mut GpuRenderer, x: f32, scale: f32| -> HeadlessFrame {
        let mut scene = RenderScene::new();
        scene.add_rich_styled_text(
            Point::new(x, 8.0),
            "A",
            Color::white(),
            20.0,
            TextModifiers::NONE,
            SceneTextStyle {
                font_family: Some(TEST_COLR_FAMILY.into()),
                ..SceneTextStyle::default()
            },
        );
        renderer
            .render_to_rgba(&scene, Size::new(64.0, 48.0), scale)
            .expect("render subpixel test")
    };

    // Low DPI (1.0x): 1/4-px horizontal offsets must produce strictly increasing centroids.
    let c0 = horizontal_luma_centroid(&render_at(&mut renderer, 10.00, 1.0));
    let c1 = horizontal_luma_centroid(&render_at(&mut renderer, 10.25, 1.0));
    let c2 = horizontal_luma_centroid(&render_at(&mut renderer, 10.50, 1.0));
    let c3 = horizontal_luma_centroid(&render_at(&mut renderer, 10.75, 1.0));
    assert!(
        c0 < c1 && c1 < c2 && c2 < c3,
        "expected strictly monotonic 1/4-px subpixel centroids at 1.0x: {c0:.3}, {c1:.3}, {c2:.3}, {c3:.3}"
    );
    let span = c3 - c0;
    assert!(
        (span - 0.75).abs() < 0.15,
        "expected 3/4-px centroid shift across bins 0..=3, got {span:.3}"
    );

    // HiDPI (2.0x): physical positions 20.00 (x=10.00) and 20.20 (x=10.10) both snap to (20, bin 0)
    // and therefore produce bit-identical framebuffers without extra subpixel atlas pages.
    let hi_a = render_at(&mut renderer, 10.00, 2.0);
    let hi_b = render_at(&mut renderer, 10.10, 2.0);
    assert_eq!(
        hi_a.pixels, hi_b.pixels,
        "HiDPI >= 2.0x must collapse fractional offsets within the same whole pixel"
    );
}
