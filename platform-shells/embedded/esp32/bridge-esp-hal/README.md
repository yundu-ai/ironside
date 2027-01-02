# ESP32 Bare-Metal `#![no_std]` Hardware Preview Bridge (`esp-hal 1.3.0`)

Flash this lightweight bridge firmware **once** to your ESP32-S3 or ESP32-C3 board, then iterate Ironside UI code in sub-second cycles with `is dev --target esp32` without reflashing Flash.

## Included Hardware Modules (Zero Placeholders)

- `src/display.rs`:
  - `MipiDbiDisplaySink<B>` + `SpiDcMipiBus<SPI, DC>`: full MIPI DCS v2.1 initialization (`SWRESET` `0x01`, `SLPOUT` `0x11`, `COLMOD` `0x3A=0x55`, `MADCTL` `0x36`, `INVON` `0x21`, `DISPON` `0x29`) and bounded DMA-chunked `CASET (0x2A)` / `RASET (0x2B)` / `RAMWR (0x2C)` tile flushing for ST7789 / ILI9341 (`RGB565Be`).
  - `Ssd1306PageSink<B>`: full Solomon Systech SSD1306 I2C init and `0xB0..0xB7` page/column addressing + `0x40` GDDRAM streaming for 128×64 OLED panels (`Mono1VerticalPage`, zero heap allocation).
- `src/input.rs`:
  - `ButtonDebouncer`: active-low/high GPIO debouncer with press, release, long-press, and repeat `WireInput::Button` generation.
  - `RotaryEncoderDecoder`: 16-state Gray-code quadrature decoder (EC11 / KY-040) with glitch rejection and integrated push switch.
- `src/bin/esp32_bridge.rs`: host loopback runner (default) + bare-metal ESP32 firmware entrypoint (`--features esp32-firmware`).

## Reference Pinout

| Signal | ESP32-S3 + ST7789 (SPI2) | ESP32-C3 + SSD1306 (I2C0) |
| :--- | :--- | :--- |
| SCLK / SCL | GPIO12 | GPIO6 |
| MOSI / SDA | GPIO11 | GPIO5 |
| CS | GPIO10 | N/A (I2C `0x3C`) |
| D/C | GPIO9 | N/A |
| RST | GPIO8 | Optional |
| User Button (BOOT) | GPIO0 (active-low) | GPIO9 (active-low) |
| Rotary CLK / DT / SW | GPIO4 / GPIO5 / GPIO6 | GPIO2 / GPIO3 / GPIO4 |

## Host Verification & Hardware Flashing

```bash
# 1. Run full unit tests & MIPI DCS / SSD1306 protocol verification on host
cargo test --manifest-path platform-shells/embedded/esp32/bridge-esp-hal/Cargo.toml
cargo run --manifest-path platform-shells/embedded/esp32/bridge-esp-hal/Cargo.toml --bin esp32_bridge

# 2. Preview flash plan & start zero-reflash live hardware development loop
is --json doctor --target esp32
is --json hardware flash-bridge ./platform-shells/embedded/esp32/bridge-esp-hal --device <id> --dry-run
is dev --target esp32 --device <id> --transport serial --baud 921600
```
