use crate::raster::compact_font::{
    BUILTIN_COMPACT_ATLAS, CompactFontAtlas, CompactGlyph, encode_rle_1bit,
};

#[test]
fn builtin_compact_atlas_is_sorted_and_every_glyph_decodes_exact_pixel_count() {
    let glyphs = BUILTIN_COMPACT_ATLAS.glyphs;
    assert!(!glyphs.is_empty());

    // Strictly ascending Unicode codepoints for binary_search_by_key.
    for pair in glyphs.windows(2) {
        assert!(
            pair[0].codepoint < pair[1].codepoint,
            "atlas glyphs must be strictly sorted by codepoint"
        );
    }

    for glyph in glyphs {
        let stream = BUILTIN_COMPACT_ATLAS
            .glyph_rle(glyph)
            .expect("valid glyph slice");
        let total_decoded: usize = stream.iter().map(|&b| (b & 0x7F) as usize).sum();
        assert_eq!(
            total_decoded,
            (glyph.width as usize) * (glyph.height as usize),
            "decoded pixel count mismatch for U+{:04X}",
            glyph.codepoint
        );

        let mut lit_count = 0usize;
        assert!(
            BUILTIN_COMPACT_ATLAS.rasterize_glyph(glyph, 0, 0, 1, |x, y| {
                assert!(x >= 0 && x < glyph.width as i32);
                assert!(y >= 0 && y < glyph.height as i32);
                lit_count += 1;
            })
        );
        assert!(
            lit_count > 0,
            "glyph U+{:04X} should have lit pixels",
            glyph.codepoint
        );
    }
}

#[test]
fn rle_1bit_encoder_roundtrips_custom_glyph_into_compact_atlas() {
    // 8x4 checkerboard pattern in MSB-first rows
    let bitmap: [u8; 4] = [0b1010_1010, 0b0101_0101, 0b1111_0000, 0b0000_1111];
    let mut rle = [0u8; 64];
    let rle_len = encode_rle_1bit(&bitmap, 8, 4, &mut rle).expect("encode rle 1bit");
    let glyphs = [CompactGlyph {
        codepoint: '测' as u32,
        width: 8,
        height: 4,
        advance_x: 9,
        offset_y: 0,
        data_offset: 0,
        data_len: rle_len as u16,
    }];
    let atlas = CompactFontAtlas::new(&glyphs, &rle[..rle_len], 8);
    let mut reconstructed = [0u8; 4];
    let g = atlas.lookup('测').expect("lookup custom glyph");
    assert!(atlas.rasterize_glyph(g, 0, 0, 1, |x, y| {
        reconstructed[y as usize] |= 1 << (7 - (x as usize));
    }));
    assert_eq!(reconstructed, bitmap);
}

#[test]
fn compact_atlas_renders_mixed_cjk_icons_and_ascii_fallback() {
    let mut lit_pixels = 0usize;
    let end_x = BUILTIN_COMPACT_ATLAS.rasterize_text("温度:24°C ✓", 0, 0, 1, |_x, _y| {
        lit_pixels += 1;
    });
    assert!(lit_pixels > 80);
    // 2 CJK (13*2) + 5 ASCII (6*5) + 2 icons '°','✓' (9*2) = 74
    assert_eq!(end_x, 13 * 2 + 6 * 5 + 9 * 2);
}
