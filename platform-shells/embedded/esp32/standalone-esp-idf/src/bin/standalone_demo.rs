//! Standalone ESP32 streaming tile demo & ESP-IDF production entrypoint (ADR-0044).
//!
//! Demonstrates offline `RenderScene` -> `StreamingTileRenderer` rendering on a 240x320 ST7789
//! panel using only `2 KB` of tile SRAM (instead of `307 KB` full-screen RGBA8) and on a 128x64
//! SSD1306 OLED using only `64 bytes` of tile SRAM.

use ironside_esp32_standalone::{StreamingTileRenderer, build_standalone_scene};
use ironside_render_embedded::pixel::DisplaySpec;
use ironside_render_embedded::sink::MemoryDisplaySink;

#[cfg(feature = "esp-idf-firmware")]
compile_error!(
    "To flash standalone ESP-IDF firmware, uncomment `esp-idf-svc` / `mipidsi` in Cargo.toml \
     and build with the Espressif ESP-IDF toolchain (`xtensa-esp32s3-espidf`)."
);

fn main() {
    let st7789 = DisplaySpec::st7789_240x320();
    let mut renderer = StreamingTileRenderer::new(st7789, 32, 32);
    let mut sink = MemoryDisplaySink::new(st7789);
    let scene = build_standalone_scene(26, true);
    let tiles = renderer
        .render_to_sink(&scene, &mut sink)
        .expect("render 240x320 standalone scene");

    println!(
        "ironside-esp32-standalone: 240x320 RGB565Be rendered {} tiles using {} B tile SRAM (bytes flushed: {})",
        tiles,
        renderer.tile_buffer_bytes(),
        sink.bytes_received()
    );
}
