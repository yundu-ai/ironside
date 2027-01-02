//! Unit tests for `SoftwareTextEngine` dual-channel (`R8` mask + `RGBA8` color) bounded LRU
//! caches, `< 2.0x` vs `>= 2.0x` subpixel bin caching, and cross-platform COLR/CPAL color glyph
//! fidelity + baseline alignment.

use ironside_core::geometry::Rect;
use ironside_core::scene::SceneTextStyle;
use ironside_core::style::{Color, TextModifiers};
use tiny_skia::{Pixmap, Transform as SkTransform};

use super::{SoftwareTextEngine, quantize_horizontal_subpixel_quarter};

const TEST_COLR_FAMILY: &str = "IronsideTestColr";

/// Builds a minimal valid OpenType TTF containing:
/// - glyph 1 (`'A'`): monochrome solid rectangle `[80..720] x [0..700]` sitting on baseline `y = 0`
/// - glyph 2 (`'\u{E001}'`): COLR v0 + CPAL v0 two-layer color glyph sitting on baseline `y = 0`
///   with sky-blue `(0, 180, 255)` outer rect and vivid-green `(40, 240, 60)` inner rect.
pub(crate) fn build_minimal_colr_cpal_font() -> Vec<u8> {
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
        put_i16(&mut g, 1); // numberOfContours
        put_i16(&mut g, x0);
        put_i16(&mut g, y0);
        put_i16(&mut g, x1);
        put_i16(&mut g, y1);
        put_u16(&mut g, 3); // endPtsOfContours[0]
        put_u16(&mut g, 0); // instructionLength
        g.extend_from_slice(&[0x01, 0x01, 0x01, 0x01]); // 4 on-curve 16-bit delta pts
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

    // 5 glyphs: .notdef, 'A', COLR base, COLR layer 0 (blue), COLR layer 1 (green)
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
    head[18..20].copy_from_slice(&1000u16.to_be_bytes()); // unitsPerEm
    head[36..38].copy_from_slice(&0i16.to_be_bytes());
    head[38..40].copy_from_slice(&(-200i16).to_be_bytes());
    head[40..42].copy_from_slice(&1000i16.to_be_bytes());
    head[42..44].copy_from_slice(&800i16.to_be_bytes());
    head[50..52].copy_from_slice(&1i16.to_be_bytes()); // indexToLocFormat = long

    let mut hhea = Vec::new();
    put_u32(&mut hhea, 0x0001_0000);
    put_i16(&mut hhea, 800); // ascent
    put_i16(&mut hhea, -200); // descent
    put_i16(&mut hhea, 0); // lineGap
    put_u16(&mut hhea, 960); // advanceWidthMax
    hhea.extend_from_slice(&[0u8; 22]);
    put_u16(&mut hhea, 5); // numberOfHMetrics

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
    os2[4..6].copy_from_slice(&400u16.to_be_bytes()); // usWeightClass
    os2[6..8].copy_from_slice(&5u16.to_be_bytes()); // usWidthClass
    os2[62..64].copy_from_slice(&0x0040u16.to_be_bytes()); // fsSelection = REGULAR
    os2[64..66].copy_from_slice(&0x0041u16.to_be_bytes());
    os2[66..68].copy_from_slice(&0xE001u16.to_be_bytes());
    os2[68..70].copy_from_slice(&800i16.to_be_bytes()); // sTypoAscender
    os2[70..72].copy_from_slice(&(-200i16).to_be_bytes()); // sTypoDescender
    os2[74..76].copy_from_slice(&800u16.to_be_bytes()); // usWinAscent
    os2[76..78].copy_from_slice(&200u16.to_be_bytes()); // usWinDescent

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
    put_u16(&mut sub, 38); // length
    put_u16(&mut sub, 0);
    put_u16(&mut sub, 6); // segCountX2 = 3 * 2
    put_u16(&mut sub, 4); // searchRange
    put_u16(&mut sub, 1); // entrySelector
    put_u16(&mut sub, 2); // rangeShift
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
    put_u16(&mut colr, 0); // version 0
    put_u16(&mut colr, 1); // numBaseGlyphRecords
    put_u32(&mut colr, 14); // baseGlyphRecordsOffset
    put_u32(&mut colr, 20); // layerRecordsOffset
    put_u16(&mut colr, 2); // numLayerRecords
    put_u16(&mut colr, 2); // base glyphID = 2 ('\u{E001}')
    put_u16(&mut colr, 0); // firstLayerIndex
    put_u16(&mut colr, 2); // numLayers
    put_u16(&mut colr, 3); // layer 0 glyphID (outer blue)
    put_u16(&mut colr, 0); // palette index 0
    put_u16(&mut colr, 4); // layer 1 glyphID (inner green)
    put_u16(&mut colr, 1); // palette index 1

    let mut cpal = Vec::new();
    put_u16(&mut cpal, 0); // version 0
    put_u16(&mut cpal, 2); // numPaletteEntries
    put_u16(&mut cpal, 1); // numPalettes
    put_u16(&mut cpal, 2); // numColorRecords
    put_u32(&mut cpal, 14); // colorRecordsArrayOffset
    put_u16(&mut cpal, 0); // palette[0] start index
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

#[test]
fn subpixel_quantization_policy_covers_negative_low_dpi_and_hidpi() {
    assert_eq!(quantize_horizontal_subpixel_quarter(10.00, 1.0), (10, 0));
    assert_eq!(quantize_horizontal_subpixel_quarter(10.25, 1.0), (10, 1));
    assert_eq!(quantize_horizontal_subpixel_quarter(10.50, 1.25), (10, 2));
    assert_eq!(quantize_horizontal_subpixel_quarter(10.75, 1.5), (10, 3));
    assert_eq!(quantize_horizontal_subpixel_quarter(-0.25, 1.0), (-1, 3));
    assert_eq!(quantize_horizontal_subpixel_quarter(10.25, 2.0), (10, 0));
    assert_eq!(quantize_horizontal_subpixel_quarter(10.75, 2.0), (11, 0));
    assert_eq!(quantize_horizontal_subpixel_quarter(10.50, 3.0), (11, 0));
}

#[test]
fn software_subpixel_cache_uses_four_bins_below_2x_and_one_bin_at_hidpi() {
    let colr_font = build_minimal_colr_cpal_font();
    let style = SceneTextStyle {
        font_family: Some(TEST_COLR_FAMILY.into()),
        ..SceneTextStyle::default()
    };

    for (scale, expected_masks) in [(1.0_f32, 4), (1.5_f32, 4), (2.0_f32, 1), (3.0_f32, 1)] {
        let mut engine = SoftwareTextEngine::new();
        engine.register_font_bytes(colr_font.clone());
        let mut pm = Pixmap::new(128, 64).unwrap();
        let xform = SkTransform::from_scale(scale, scale);

        for q in 0..4 {
            let x = 8.0 + (q as f32 * 0.25) / scale;
            engine.draw_text(
                &mut pm,
                "A",
                Rect::new(x, 8.0, 0.0, 40.0),
                Color::white(),
                20.0,
                Some(&style),
                TextModifiers::NONE,
                1.0,
                scale,
                xform,
                None,
            );
        }
        let (mask_count, color_count) = engine.cache_counts();
        assert_eq!(
            mask_count, expected_masks,
            "scale {scale}: expected {expected_masks} mask bins, got {mask_count}"
        );
        assert_eq!(color_count, 0);
    }
}

#[test]
fn software_colr_cpal_renders_native_multi_channel_colors_and_aligns_baseline_with_r8_text() {
    let mut engine = SoftwareTextEngine::new();
    engine.register_font_bytes(build_minimal_colr_cpal_font());

    let mut pm = Pixmap::new(128, 64).unwrap();
    pm.fill(tiny_skia::Color::from_rgba8(10, 12, 16, 255));
    let style = SceneTextStyle {
        font_family: Some(TEST_COLR_FAMILY.into()),
        ..SceneTextStyle::default()
    };

    // Render monochrome 'A' alongside COLR/CPAL '\u{E001}' under pure red foreground.
    engine.draw_text(
        &mut pm,
        "A\u{E001}",
        Rect::new(8.0, 8.0, 0.0, 48.0),
        Color::rgb(255, 0, 0),
        28.0,
        Some(&style),
        TextModifiers::NONE,
        1.0,
        1.0,
        SkTransform::identity(),
        None,
    );

    assert_eq!(engine.cache_counts(), (1, 1));

    let mut red_max_y = 0u32;
    let mut blue_pixels = 0usize;
    let mut green_pixels = 0usize;
    let mut color_max_y = 0u32;
    for y in 0..pm.height() {
        for x in 0..pm.width() {
            let off = ((y * pm.width() + x) as usize) * 4;
            let (r, g, b) = (pm.data()[off], pm.data()[off + 1], pm.data()[off + 2]);
            if r > 200 && g < 30 && b < 30 {
                red_max_y = red_max_y.max(y);
            }
            if b > 200 && g > 140 && r < 30 {
                blue_pixels += 1;
                color_max_y = color_max_y.max(y);
            }
            if g > 200 && b < 90 && r < 70 {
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
fn software_dual_channel_lru_evicts_mask_and_color_pools_independently() {
    let mut engine = SoftwareTextEngine::with_cache_limits(2, 2);
    engine.register_font_bytes(build_minimal_colr_cpal_font());
    let style = SceneTextStyle {
        font_family: Some(TEST_COLR_FAMILY.into()),
        ..SceneTextStyle::default()
    };
    let mut pm = Pixmap::new(128, 64).unwrap();

    // Populate 1 color glyph first.
    engine.draw_text(
        &mut pm,
        "\u{E001}",
        Rect::new(8.0, 8.0, 0.0, 40.0),
        Color::white(),
        24.0,
        Some(&style),
        TextModifiers::NONE,
        1.0,
        1.0,
        SkTransform::identity(),
        None,
    );
    assert_eq!(engine.cache_counts(), (0, 1));

    // Overflow the mask LRU pool across 4 font sizes; color cache must remain untouched.
    for size in [14.0_f32, 18.0, 22.0, 26.0] {
        engine.draw_text(
            &mut pm,
            "A",
            Rect::new(8.0, 8.0, 0.0, 40.0),
            Color::white(),
            size,
            Some(&style),
            TextModifiers::NONE,
            1.0,
            1.0,
            SkTransform::identity(),
            None,
        );
    }
    assert_eq!(engine.cache_counts(), (2, 1));
    assert_eq!(engine.eviction_counts(), (2, 0));

    // Overflow the color LRU pool independently; mask pool stays at capacity with 0 extra evictions.
    for size in [16.0_f32, 20.0, 28.0] {
        engine.draw_text(
            &mut pm,
            "\u{E001}",
            Rect::new(8.0, 8.0, 0.0, 40.0),
            Color::white(),
            size,
            Some(&style),
            TextModifiers::NONE,
            1.0,
            1.0,
            SkTransform::identity(),
            None,
        );
    }
    assert_eq!(engine.cache_counts(), (2, 2));
    assert_eq!(engine.eviction_counts(), (2, 2));
}
