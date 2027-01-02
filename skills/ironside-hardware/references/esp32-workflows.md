# ESP32 Zero-Reflash Bridge & Standalone Production Workflows

## 1. Two-Track Embedded Architecture (ADR-0044)

Ironside supports two complementary ESP32 firmware tracks sharing the same `ironside-render-embedded` (`DisplaySpec`, `EmbeddedDisplaySink`, pixel formats):

1. **Development Track — `platform-shells/embedded/esp32/bridge-esp-hal/` (`#![no_std]`, `esp-hal 1.3.0`)**:
   - Flashed **once** to an ESP32-S3 or ESP32-C3 board.
   - Zero heap allocation (`default-features = false`): parses `BinaryV1` COBS+CRC-32 frames into a static buffer via `CobsFrameAccumulator` and `BridgeStateMachine`, decompresses O(1) RLE tiles, calls `EmbeddedDisplaySink::flush_tile`, and replies with `FrameAck` + physical `WireInput` events.
   - Eliminates 15–60s cross-compile & Flash erase cycles while developing UI code.
2. **Production Track — `platform-shells/embedded/esp32/standalone-esp-idf/` (`std`, `esp-idf-svc 0.54.2`)**:
   - Runs Ironside UI completely offline on ESP32-S3 / ESP32-P4 without a host PC.
   - Uses `ironside-render-embedded` (`features = ["scene"]`) + `EmbeddedSceneRasterizer` to flush `RenderScene` directly onto `EmbeddedDisplaySink` in bounded DMA strip tiles.
   - Audited by `cargo run -p ironside-xtask --locked -- audit` for zero Debug, Preview, WebView, and `winit` residue.

## 2. Configuration Precedence (`~/.ironside/hardware.toml`)

Settings resolve in order: **CLI flags > `IRONSIDE_HW_*` environment variables > `~/.ironside/hardware.toml` > built-in defaults**.

Supported environment variables: `IRONSIDE_HW_CONFIG`, `IRONSIDE_HW_DEVICE`, `IRONSIDE_HW_BAUD`, `IRONSIDE_HW_TCP`.

Example `~/.ironside/hardware.toml`:

```toml
default_device = "/dev/cu.usbmodem1101"
baud = 921600
display = "st7789"
# Optional Wi-Fi TCP bridge endpoint
# tcp_endpoint = "192.168.1.42:7789"
```

## 3. Wiring `EmbeddedDisplaySink` to Physical Drivers

- **MIPI DBI-2 SPI TFT (`mipidsi 0.10.0` — ST7789 / ILI9341)**:
  - Use `DisplaySpec::st7789_240x320()` (`EmbeddedPixelFormat::Rgb565Be`, `max_tile_bytes = 8192`).
  - Inside `flush_tile(rect, _, raw_pixels)`, set `CASET`/`RASET` window `(rect.x, rect.y) .. (rect.x + rect.width - 1, rect.y + rect.height - 1)` and stream `raw_pixels` directly over SPI DMA (`RAMWR`).
- **I2C/SPI Monochrome OLED (`ssd1306 0.10.0`)**:
  - Use `DisplaySpec::ssd1306_128x64()` (`EmbeddedPixelFormat::Mono1VerticalPage`, `max_tile_bytes = 1024`).
  - Dirty rects are automatically aligned to 8-pixel vertical pages (`y % 8 == 0`), matching SSD1306 page RAM directly.

## 4. Troubleshooting Checklist

- **Serial port not listed on Linux**: add user to `dialout` / `uucp` group and verify `/sys/class/tty/ttyACM*` or `ttyUSB*`.
- **High baud rate error on macOS**: `SerialPortTransport` automatically uses Darwin 64-bit `IOSSIOSPEED` (`0x80085402`); if a USB-UART chip caps lower than `921600`, pass `--baud 460800` or `--baud 115200`.
- **`FrameAck` timeout**: check `TX`/`RX` wiring, verify the bridge was flashed once with `bridge-esp-hal`, and run `is --json hardware frame <id> --op ping` to isolate link health.
- **No physical board available**: target `sim-st7789` or `sim-ssd1306` — both execute the real `#![no_std]` `BridgeStateMachine` and `MemoryDisplaySink` over COBS + CRC-32 frames offline.
