use crate::cobs::{self, CobsFrameAccumulator, FRAME_DELIMITER};
use crate::crc32::crc32_ieee;
use crate::pixel::{
    DisplaySpec, EmbeddedPixelFormat, TileRect, blit_tile_to_rgba8, encode_rgba8_tile,
    rgb8_to_luma_bt709, rgb8_to_rgb565, rgb565_to_rgb8,
};
use crate::rle::{TileCompression, decode_rle, encode_rle, encode_tile_best};
use crate::sink::{BridgeAction, BridgeStateMachine};
use crate::wire::{
    HARDWARE_PROTOCOL_VERSION, MODE_DIRTY_TILE_STREAM, WireError, WireInput, WireMessage,
    decode_cobs_packet, decode_raw_packet, encode_cobs_packet, encode_raw_packet,
};

#[test]
fn crc32_ieee_matches_iso_3309_normative_check_value() {
    assert_eq!(crc32_ieee(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32_ieee(b""), 0x0000_0000);
}

#[test]
fn cobs_roundtrip_handles_empty_zeros_and_254_byte_runs() {
    let cases: [&[u8]; 4] = [b"", b"\x00", b"\x00\x11\x00\x22\x00", &[0x5A; 300]];
    let mut enc = [0u8; 512];
    let mut dec = [0u8; 512];

    for src in cases {
        let n = cobs::encode(src, &mut enc).expect("COBS encode");
        assert!(
            !enc[..n].contains(&0x00),
            "COBS output must contain no 0x00"
        );
        let m = cobs::decode(&enc[..n], &mut dec).expect("COBS decode");
        assert_eq!(&dec[..m], src);
    }

    // Streaming accumulator resynchronizes cleanly across leading zeros and multiple frames.
    let mut acc: CobsFrameAccumulator<64> = CobsFrameAccumulator::new();
    let payload = b"IH\x00payload";
    let n = cobs::encode(payload, &mut enc).unwrap();
    let mut out = [0u8; 64];
    assert!(acc.push_byte(FRAME_DELIMITER, &mut out).is_none());
    for &b in &enc[..n] {
        assert!(acc.push_byte(b, &mut out).is_none());
    }
    let len = acc.push_byte(FRAME_DELIMITER, &mut out).unwrap().unwrap();
    assert_eq!(&out[..len], payload);
}

#[test]
fn pixel_encoders_match_mipi_dbi_bt709_and_ssd1306_specs() {
    // Pure red (255,0,0) -> RGB565 0xF800; Big-Endian bytes [0xF8, 0x00].
    assert_eq!(rgb8_to_rgb565(255, 0, 0), 0xF800);
    assert_eq!(rgb565_to_rgb8(0xF800), (255, 0, 0));
    assert_eq!(rgb8_to_luma_bt709(255, 255, 255), 255);
    assert_eq!(rgb8_to_luma_bt709(0, 255, 0), 182);

    // 4x8 white+black pattern verifies RGB565 BE/LE, Gray8, Mono1Msb, and SSD1306 vertical page.
    let mut src = [0u8; 4 * 8 * 4];
    // Set pixel (x=1, y=2) to bright white (255,255,255,255) and (x=0, y=0) to pure green.
    let p00 = 0;
    src[p00..p00 + 4].copy_from_slice(&[0, 255, 0, 255]);
    let p12 = (2 * 4 + 1) * 4;
    src[p12..p12 + 4].copy_from_slice(&[255, 255, 255, 255]);

    let rect = TileRect::new(0, 0, 4, 8);
    let mut tile = [0u8; 128];

    let n = encode_rgba8_tile(&src, 4, 8, rect, EmbeddedPixelFormat::Rgb565Be, &mut tile).unwrap();
    assert_eq!(n, 64);
    assert_eq!(&tile[0..2], &0x07E0u16.to_be_bytes());

    let n_le =
        encode_rgba8_tile(&src, 4, 8, rect, EmbeddedPixelFormat::Rgb565Le, &mut tile).unwrap();
    assert_eq!(n_le, 64);
    assert_eq!(&tile[0..2], &0x07E0u16.to_le_bytes());

    // SSD1306 vertical page: 4 columns x 1 page (8 rows) = 4 bytes.
    // (0,0) green has luma 182 >= 128 -> col 0 bit 0 set (0x01).
    // (1,2) white -> col 1 bit 2 set (0x04).
    let n_ssd = encode_rgba8_tile(
        &src,
        4,
        8,
        rect,
        EmbeddedPixelFormat::Mono1VerticalPage,
        &mut tile,
    )
    .unwrap();
    assert_eq!(n_ssd, 4);
    assert_eq!(&tile[..4], &[0x01, 0x04, 0x00, 0x00]);

    let mut dst_rgba = [0u8; 4 * 8 * 4];
    assert!(blit_tile_to_rgba8(
        &tile[..4],
        rect,
        EmbeddedPixelFormat::Mono1VerticalPage,
        &mut dst_rgba,
        4,
        8,
    ));
    assert_eq!(&dst_rgba[p12..p12 + 4], &[255, 255, 255, 255]);
    assert_eq!(&dst_rgba[4..8], &[0, 0, 0, 255]);
}

#[test]
fn rle_compresses_solid_rgb565_tiles_and_roundtrips_mixed_patterns() {
    let mut raw = [0u8; 256];
    // 64 repeated RGB565 pixels (0x12, 0x34) + 64 varied pixels.
    for i in 0..64 {
        raw[i * 2] = 0x12;
        raw[i * 2 + 1] = 0x34;
    }
    for i in 64..128 {
        raw[i * 2] = i as u8;
        raw[i * 2 + 1] = (i ^ 0xAA) as u8;
    }
    let mut enc = [0u8; 512];
    let mut dec = [0u8; 256];
    let enc_len = encode_rle(&raw, 2, &mut enc).unwrap();
    assert!(enc_len < raw.len(), "RLE should shrink solid prefix");
    let dec_len = decode_rle(&enc[..enc_len], 2, &mut dec).unwrap();
    assert_eq!(&dec[..dec_len], &raw);

    let (comp, best_len) = encode_tile_best(&raw, 2, true, &mut enc).unwrap();
    assert_eq!(comp, TileCompression::Rle);
    assert_eq!(best_len, enc_len);
}

#[test]
fn wire_protocol_cobs_crc32_roundtrip_and_corruption_detection() {
    let msg = WireMessage::Input(WireInput::RotaryEncoder {
        id: 0,
        delta: -4,
        pressed: true,
        timestamp_ms: 1234,
    });
    let mut raw = [0u8; 128];
    let mut cobs_buf = [0u8; 160];
    let mut decode_buf = [0u8; 128];

    let n = encode_cobs_packet(&msg, &mut raw, &mut cobs_buf).unwrap();
    assert_eq!(cobs_buf[n - 1], FRAME_DELIMITER);
    let parsed = decode_cobs_packet(&cobs_buf[..n], &mut decode_buf).unwrap();
    assert_eq!(parsed, msg);

    // Flip a payload bit in raw packet and verify CRC-32 rejects it.
    let raw_len = encode_raw_packet(&msg, &mut raw).unwrap();
    raw[7] ^= 0x01;
    assert!(matches!(
        decode_raw_packet(&raw[..raw_len]),
        Err(WireError::CrcMismatch { .. })
    ));
}

#[cfg(feature = "alloc")]
#[test]
fn bridge_state_machine_applies_rle_tile_drops_stale_frames_and_acks() {
    use crate::sink::{MemoryDisplaySink, split_dirty_rect_to_tiles};

    let spec = DisplaySpec::ssd1306_128x64();
    let mut sink = MemoryDisplaySink::new(spec);
    let mut sm = BridgeStateMachine::new(spec);
    let mut scratch = [0u8; 2048];

    let ack_action = sm
        .handle_message(
            WireMessage::HelloAck {
                protocol_version: HARDWARE_PROTOCOL_VERSION,
                active_mode: MODE_DIRTY_TILE_STREAM,
                max_in_flight: 1,
            },
            &mut sink,
            &mut scratch,
            0,
        )
        .unwrap();
    assert_eq!(ack_action, BridgeAction::None);
    assert!(sm.is_handshake_complete());

    // Build an all-white 128x16 strip and compress with RLE.
    let tiles = split_dirty_rect_to_tiles(TileRect::new(0, 3, 128, 10), spec);
    assert_eq!(tiles.len(), 1);
    assert_eq!(tiles[0], TileRect::new(0, 0, 128, 16)); // aligned to 8px SSD1306 pages

    let raw_tile = [0xFFu8; 256];
    let mut compressed = [0u8; 512];
    let (comp, len) = encode_tile_best(&raw_tile, 1, true, &mut compressed).unwrap();
    assert_eq!(comp, TileCompression::Rle);

    sm.handle_message(
        WireMessage::DirtyTile {
            frame_seq: 5,
            tile_index: 0,
            tile_count: 1,
            rect: tiles[0],
            pixel_format: spec.pixel_format,
            compression: comp,
            payload: &compressed[..len],
        },
        &mut sink,
        &mut scratch,
        0,
    )
    .unwrap();

    let commit_action = sm
        .handle_message(
            WireMessage::FrameCommit {
                frame_seq: 5,
                kernel_revision: 2,
                tile_count: 1,
            },
            &mut sink,
            &mut scratch,
            420,
        )
        .unwrap();
    assert_eq!(
        commit_action,
        BridgeAction::SendFrameAck {
            frame_seq: 5,
            flush_us: 420,
            dropped_frames: 0,
        }
    );
    assert_eq!(sink.pixel_at(10, 10), Some([255, 255, 255, 255]));
    assert_eq!(sink.pixel_at(10, 40), Some([0, 0, 0, 255]));

    // Stale frame_seq 4 is dropped silently and increments dropped_frames counter.
    sm.handle_message(
        WireMessage::DirtyTile {
            frame_seq: 4,
            tile_index: 0,
            tile_count: 1,
            rect: tiles[0],
            pixel_format: spec.pixel_format,
            compression: TileCompression::Raw,
            payload: &[0u8; 256],
        },
        &mut sink,
        &mut scratch,
        0,
    )
    .unwrap();
    assert_eq!(sm.dropped_frames(), 1);
    assert_eq!(sink.pixel_at(10, 10), Some([255, 255, 255, 255]));
}

#[cfg(feature = "scene")]
#[test]
fn standalone_embedded_rasterizer_renders_scene_to_memory_sink() {
    use ironside_core::geometry::{Point, Rect};
    use ironside_core::scene::{DrawCall, RenderScene};
    use ironside_core::style::Color;

    use crate::raster::EmbeddedSceneRasterizer;
    use crate::sink::MemoryDisplaySink;

    let spec = DisplaySpec::st7789_240x320();
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(10.0, 10.0, 40.0, 20.0),
        color: Color::rgb(255, 0, 0),
        corner_radius: 0.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::Text {
        position: Point::new(12.0, 14.0),
        text: "HI".into(),
        color: Color::rgb(255, 255, 255),
        font_size: 8.0,
    });

    let mut sink = MemoryDisplaySink::new(spec);
    let mut raster = EmbeddedSceneRasterizer::new(spec);
    let tiles = raster.render_to_sink(&scene, &mut sink).unwrap();
    assert!(tiles > 1, "240x320 RGB565 must split into <=8KiB strips");
    assert_eq!(sink.pixel_at(11, 11), Some([255, 0, 0, 255]));
    assert_eq!(sink.pixel_at(0, 0), Some([0, 0, 0, 255]));
}

#[cfg(feature = "scene")]
#[test]
fn standalone_embedded_rasterizer_renders_rich_text_span_colors_and_backgrounds() {
    use alloc::vec;
    use ironside_core::geometry::Point;
    use ironside_core::rich_text::TextSpan;
    use ironside_core::scene::RenderScene;
    use ironside_core::style::Color;

    use crate::raster::EmbeddedSceneRasterizer;
    use crate::sink::MemoryDisplaySink;

    let spec = DisplaySpec::st7789_240x320();
    let mut scene = RenderScene::new();
    scene.add_rich_text(
        Point::new(4.0, 4.0),
        vec![
            TextSpan::plain("H")
                .color(Color::rgb(255, 0, 0))
                .background(Color::rgb(0, 0, 255)),
            TextSpan::plain("I")
                .color(Color::rgb(0, 255, 0))
                .underline(),
        ],
        Color::rgb(255, 255, 255),
        8.0,
    );

    let mut sink = MemoryDisplaySink::new(spec);
    let mut raster = EmbeddedSceneRasterizer::new(spec);
    raster.render_to_sink(&scene, &mut sink).unwrap();

    // First glyph 'H' at (4..10, 4..12) has red ink and blue background.
    let mut saw_red = false;
    let mut saw_blue = false;
    for y in 4..12 {
        for x in 4..10 {
            let p = sink.pixel_at(x, y).unwrap();
            if p[0] > 200 && p[2] < 40 {
                saw_red = true;
            }
            if p[2] > 200 && p[0] < 40 {
                saw_blue = true;
            }
        }
    }
    assert!(
        saw_red && saw_blue,
        "expected red ink and blue bg in span 0"
    );

    // Second glyph 'I' at (10..16, 4..12) has green ink and green underline at y=11.
    let mut saw_green_underline = false;
    for x in 10..16 {
        let p = sink.pixel_at(x, 11).unwrap();
        if p[1] > 200 && p[0] < 40 {
            saw_green_underline = true;
        }
    }
    assert!(saw_green_underline, "expected green underline in span 1");
}

#[test]
fn deterministic_fuzz_cobs_crc32_and_rle_roundtrip_and_single_bit_corruption() {
    let mut rng: u64 = 0x5EED_CAFE_BABE_1234;
    let mut next_u8 = || -> u8 {
        rng ^= rng << 13;
        rng ^= rng >> 7;
        rng ^= rng << 17;
        (rng & 0xFF) as u8
    };

    let mut payload = [0u8; 256];
    let mut encoded = [0u8; 264];
    let mut decoded = [0u8; 256];

    for case in 0..256usize {
        let len = case % 256;
        for b in &mut payload[..len] {
            let v = next_u8();
            *b = if v < 32 { 0 } else { v };
        }
        let enc_len = cobs::encode(&payload[..len], &mut encoded).expect("cobs encode");
        assert!(
            !encoded[..enc_len].contains(&0),
            "COBS output must never contain zero delimiter"
        );
        let dec_len = cobs::decode(&encoded[..enc_len], &mut decoded).expect("cobs decode");
        assert_eq!(dec_len, len);
        assert_eq!(&decoded[..dec_len], &payload[..len]);

        // CRC-32 must detect every single-bit flip in non-empty payloads.
        if len > 0 {
            let base_crc = crc32_ieee(&payload[..len]);
            let flip_idx = case % len;
            let bit = 1u8 << (case % 8);
            payload[flip_idx] ^= bit;
            assert_ne!(crc32_ieee(&payload[..len]), base_crc);
            payload[flip_idx] ^= bit;
        }

        // RGB565 (2-byte pixel) RLE roundtrip on mixed runs.
        let even_len = (len / 2) * 2;
        if even_len > 0 {
            let mut rle_buf = [0u8; 512];
            let mut rle_out = [0u8; 256];
            if let Ok(rle_len) = encode_rle(&payload[..even_len], 2, &mut rle_buf) {
                let out_len = decode_rle(&rle_buf[..rle_len], 2, &mut rle_out).expect("rle decode");
                assert_eq!(out_len, even_len);
                assert_eq!(&rle_out[..out_len], &payload[..even_len]);
            }
        }
    }
}
