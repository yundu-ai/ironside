# ESP32 Standalone Production Firmware (`esp-idf-svc 0.54.2`, Seventh Native Target)

Production firmware template for running Ironside UI **completely offline on ESP32-S3 / ESP32-P4** without a host PC.

## Bounded-SRAM Streaming Tile Rasterizer (`StreamingTileRenderer`)

Full-screen RGBA8 framebuffers exceed internal SRAM budgets on cost-sensitive MCUs. `StreamingTileRenderer` (`src/streaming.rs`) clips and rasterizes `RenderScene` directly into a single reusable native-format tile buffer and flushes each tile immediately to `EmbeddedDisplaySink`:

| Panel | Full-Screen RGBA8 | `StreamingTileRenderer` (`32×32`) | Savings |
| :--- | :--- | :--- | :--- |
| ST7789 240×320 (`RGB565Be`) | `307,200 B` (300 KB) | **`2,048 B` (2 KB)** | **150× less SRAM** |
| SSD1306 128×64 (`Mono1VerticalPage`, `32×16`) | `32,768 B` (32 KB) | **`64 B`** | **512× less SRAM** |

## Reference Hardware Wiring (ESP32-S3 + ST7789 SPI)

| ST7789 Pin | ESP32-S3 GPIO | Notes |
| :--- | :--- | :--- |
| VCC / GND | 3.3V / GND | 3.3V logic only |
| SCL (SCLK) | GPIO12 | SPI2 clock (up to 40–80 MHz) |
| SDA (MOSI) | GPIO11 | SPI2 data out |
| CS | GPIO10 | Active-low chip select |
| DC | GPIO9 | Data/Command select |
| RES (RST) | GPIO8 | Active-low hardware reset |
| BLK | GPIO7 | Backlight PWM / high |

## Host Verification & ESP-IDF Flashing

```bash
# 1. Verify bit-identical 240x320 & 128x64 streaming tile rendering in <= 2 KB SRAM on host
cargo test --manifest-path platform-shells/embedded/esp32/standalone-esp-idf/Cargo.toml
cargo run --manifest-path platform-shells/embedded/esp32/standalone-esp-idf/Cargo.toml --bin standalone_demo

# 2. Build & flash onto ESP32-S3 with ESP-IDF toolchain (after uncommenting esp-idf-svc/mipidsi)
cargo build --manifest-path platform-shells/embedded/esp32/standalone-esp-idf/Cargo.toml \
  --release --target xtensa-esp32s3-espidf --features esp-idf-firmware
espflash flash --release --monitor target/xtensa-esp32s3-espidf/release/standalone_demo
```
