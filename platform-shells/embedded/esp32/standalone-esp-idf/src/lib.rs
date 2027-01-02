//! Standalone ESP32 production UI entrypoint (ADR-0044).
//!
//! Renders an Ironside [`RenderScene`] locally on-chip via [`StreamingTileRenderer`] using only a
//! single bounded tile buffer (`32x32` RGB565 = `2 KB` SRAM, zero full-screen RGBA8 framebuffer!)
//! directly onto any MIPI DBI-2 (`RGB565Be`) or SSD1306 (`Mono1VerticalPage`) display driver.

mod font;
pub mod streaming;

use ironside_core::geometry::{Point, Rect};
use ironside_core::scene::{DrawCall, RenderScene};
use ironside_core::style::{Border, BorderStyle, Color};
use ironside_render_embedded::pixel::DisplaySpec;
use ironside_render_embedded::sink::{DisplaySinkError, EmbeddedDisplaySink};

pub use streaming::StreamingTileRenderer;

/// Builds a deterministic standalone dashboard scene for a 240x320 ST7789 panel.
pub fn build_standalone_scene(temperature_c: i32, active: bool) -> RenderScene {
    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(0.0, 0.0, 240.0, 320.0),
        color: Color::rgb(12, 16, 28),
        corner_radius: 0.0,
        border: None,
    });
    scene.add_draw_call(DrawCall::Rectangle {
        rect: Rect::new(16.0, 24.0, 208.0, 96.0),
        color: if active {
            Color::rgb(26, 95, 180)
        } else {
            Color::rgb(42, 48, 64)
        },
        corner_radius: 0.0,
        border: Some(Border {
            width: 2.0,
            color: Color::rgb(255, 255, 255),
            style: BorderStyle::Solid,
        }),
    });
    scene.add_draw_call(DrawCall::Text {
        position: Point::new(28.0, 44.0),
        text: format!("TEMP: {temperature_c}C"),
        color: Color::rgb(255, 255, 255),
        font_size: 16.0,
    });
    scene.add_draw_call(DrawCall::Text {
        position: Point::new(28.0, 84.0),
        text: if active {
            "MODE: ACTIVE".into()
        } else {
            "MODE: IDLE".into()
        },
        color: Color::rgb(180, 230, 255),
        font_size: 16.0,
    });
    scene
}

/// Renders one standalone frame directly onto `sink` using a bounded `32x32` streaming tile buffer
/// (`2 KB` SRAM for RGB565Be; zero full-screen RGBA8 allocation).
pub fn render_standalone_frame<S: EmbeddedDisplaySink>(
    spec: DisplaySpec,
    temperature_c: i32,
    active: bool,
    sink: &mut S,
) -> Result<usize, DisplaySinkError> {
    let mut renderer = StreamingTileRenderer::new(spec, 32, 32);
    let scene = build_standalone_scene(temperature_c, active);
    renderer.render_to_sink(&scene, sink)
}

#[cfg(test)]
mod tests {
    use ironside_core::geometry::{Point, Rect};
    use ironside_core::scene::{Clip, DrawCall, RenderScene};
    use ironside_core::style::Color;
    use ironside_render_embedded::pixel::DisplaySpec;
    use ironside_render_embedded::raster::EmbeddedSceneRasterizer;
    use ironside_render_embedded::sink::MemoryDisplaySink;

    use super::*;

    #[test]
    fn streaming_tile_renderer_matches_full_framebuffer_on_240x320_with_under_4kb_sram() {
        let spec = DisplaySpec::st7789_240x320();
        let mut scene = build_standalone_scene(24, true);
        // Add a clipped rectangle spanning tile boundary x=64, y=160 to verify clip propagation.
        scene.add_draw_call(DrawCall::PushClip(Clip {
            rect: Rect::new(48.0, 140.0, 40.0, 40.0),
            corner_radius: 0.0,
        }));
        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(40.0, 130.0, 80.0, 80.0),
            color: Color::rgb(220, 40, 60),
            corner_radius: 0.0,
            border: None,
        });
        scene.add_draw_call(DrawCall::PopClip);

        let mut streaming = StreamingTileRenderer::new(spec, 32, 32);
        assert_eq!(streaming.tile_buffer_bytes(), 2048);
        assert!(streaming.tile_buffer_bytes() <= 4096);

        let mut streamed_sink = MemoryDisplaySink::new(spec);
        let tile_count = streaming
            .render_to_sink(&scene, &mut streamed_sink)
            .expect("streaming render");
        // ceil(240 / 32) * ceil(320 / 32) = 8 * 10 = 80 tiles
        assert_eq!(tile_count, 80);

        let mut reference_raster = EmbeddedSceneRasterizer::new(spec);
        let mut reference_sink = MemoryDisplaySink::new(spec);
        reference_raster
            .render_to_sink(&scene, &mut reference_sink)
            .expect("reference render");

        // Every single pixel across the entire 240x320 screen must match 100%.
        assert_eq!(
            streamed_sink.rgba_pixels(),
            reference_sink.rgba_pixels(),
            "streaming tile output must be bit-identical to full-screen rasterizer"
        );
        // Verify clip boundary strictly respected across tile seam (x=64, y=160).
        assert_eq!(
            streamed_sink.pixel_at(64, 160),
            reference_sink.pixel_at(64, 160)
        );
        assert_ne!(
            streamed_sink.pixel_at(64, 160),
            streamed_sink.pixel_at(45, 160)
        );
    }

    #[test]
    fn streaming_tile_renderer_supports_128x64_ssd1306_mono1_vertical_page() {
        let spec = DisplaySpec::ssd1306_128x64();
        let mut scene = RenderScene::new();
        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(4.0, 4.0, 120.0, 56.0),
            color: Color::rgb(255, 255, 255),
            corner_radius: 0.0,
            border: None,
        });
        scene.add_draw_call(DrawCall::Text {
            position: Point::new(12.0, 20.0),
            text: "OK 24C".into(),
            color: Color::rgb(0, 0, 0),
            font_size: 8.0,
        });

        let mut streaming = StreamingTileRenderer::new(spec, 32, 16);
        assert_eq!(streaming.tile_buffer_bytes(), 64);
        assert!(streaming.tile_buffer_bytes() <= 256);

        let mut streamed_sink = MemoryDisplaySink::new(spec);
        let tiles = streaming
            .render_to_sink(&scene, &mut streamed_sink)
            .expect("ssd1306 streaming render");
        assert_eq!(tiles, 16); // (128/32) * (64/16)

        let mut ref_raster = EmbeddedSceneRasterizer::new(spec);
        let mut ref_sink = MemoryDisplaySink::new(spec);
        ref_raster.render_to_sink(&scene, &mut ref_sink).unwrap();
        assert_eq!(streamed_sink.rgba_pixels(), ref_sink.rgba_pixels());
    }

    #[test]
    fn streaming_tile_renderer_matches_compact_cjk_and_icon_glyphs_bit_identically() {
        use ironside_render_embedded::pixel::EmbeddedRotation;
        use ironside_render_embedded::touch::{
            Ft6336u, TouchCalibration, TouchInputMapper, TouchPhase, TouchPoint,
        };

        let spec = DisplaySpec::st7789_240x320();
        let mut scene = RenderScene::new();
        scene.add_draw_call(DrawCall::Rectangle {
            rect: Rect::new(0.0, 0.0, 240.0, 320.0),
            color: Color::rgb(12, 16, 28),
            corner_radius: 0.0,
            border: None,
        });
        scene.add_draw_call(DrawCall::Text {
            position: Point::new(16.0, 20.0),
            text: "温度:24°C ✓ 状态:开".into(),
            color: Color::rgb(255, 255, 255),
            font_size: 16.0,
        });

        let mut streaming = StreamingTileRenderer::new(spec, 32, 32);
        assert!(streaming.tile_buffer_bytes() <= 4096);
        let mut streamed_sink = MemoryDisplaySink::new(spec);
        streaming
            .render_to_sink(&scene, &mut streamed_sink)
            .expect("cjk streaming render");

        let mut ref_raster = EmbeddedSceneRasterizer::new(spec);
        let mut ref_sink = MemoryDisplaySink::new(spec);
        ref_raster.render_to_sink(&scene, &mut ref_sink).unwrap();
        assert_eq!(streamed_sink.rgba_pixels(), ref_sink.rgba_pixels());

        // Verify touch decode -> HardwareInputEvent conversion on standalone ESP-IDF target.
        let mut regs = [0u8; 13];
        regs[0] = 0x01;
        regs[1] = 0x00;
        regs[2] = 64;
        regs[3] = 0x00;
        regs[4] = 96;
        let mut pts = [TouchPoint::default(); 2];
        let n = Ft6336u::decode_registers(&regs, &mut pts).unwrap();
        let cal = TouchCalibration::identity(EmbeddedRotation::Deg0);
        pts[0] = cal.map_point(pts[0], spec.width, spec.height);
        let mut mapper = TouchInputMapper::<2>::new(2, 0);
        let mut evs = [ironside_render_embedded::touch::TouchEvent {
            contact_id: 0,
            x: 0,
            y: 0,
            phase: TouchPhase::Cancel,
            timestamp_ms: 0,
        }; 2];
        assert_eq!(mapper.process_frame(&pts[..n], 123, &mut evs), 1);
        assert_eq!(
            evs[0].to_hardware_input_event(),
            ironside_core::hardware::HardwareInputEvent::Touch {
                contact_id: 0,
                x: 64,
                y: 96,
                phase: ironside_core::hardware::HardwareTouchPhase::Down,
                timestamp_ms: 123,
            }
        );
    }
}
