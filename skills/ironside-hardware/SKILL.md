---
name: ironside-hardware
description: Use whenever developing, live-previewing, hot-reloading, or shipping Ironside user interfaces on embedded MCU hardware such as ESP32-S3, ESP32-C3, SPI TFT (ST7789/ILI9341 RGB565), or I2C OLED (SSD1306 Mono1) displays without reflashing Flash on every code edit. Trigger for requests mentioning ESP32 UI, MCU hot reload, zero-reflash live hardware preview, Hardware Preview Bridge, DisplayTarget, HardwareInputEvent, rotary encoders or physical buttons, COBS+CRC-32 BinaryV1 streaming, `ironside-render-embedded` (`#![no_std]`), `is hardware`, `is dev --target esp32`, or standalone ESP-IDF / esp-hal production firmware.
license: Apache-2.0
compatibility: Requires `is` on PATH (`cargo install --path crates/cli --locked`) and Rust 1.85+ (Edition 2024). Offline `sim://` virtual displays require zero physical hardware; physical ESP32 flashing optionally uses `espflash 4.7+`.
metadata:
  author: yundu-ai
  version: "0.8.1"
  spec: "https://agentskills.io/specification"
  standards-baseline: "COBS (IEEE/ACM 1999); IEEE Std 802.3-2022 / ISO/IEC 13239 / ITU-T V.42 CRC-32; IETF STD 5 (RFC 791) BE; MIPI DBI-2 / DCS v2.1 (2024); SSD1306; ITU-R BT.709-6 / IEC 61966-2-1:1999/COR1:2014; embedded-hal 1.0.0; embedded-io 0.7.1; embedded-graphics-core 0.4.1; mipidsi 0.10.0; ssd1306 0.10.0; esp-hal 1.3.0; esp-idf-svc 0.54.2; espflash 4.7.0; IEEE Std 1003.1-2024 (POSIX.1-2024) termios + Darwin IOSSIOSPEED; Win32 COM; USB HID Usage Tables 1.7; RFC 6763 (updated by RFC 8553) DNS-SD; JSON Schema Draft 2020-12"
---

**English** | [简体中文](SKILL.zh-CN.md)

# Ironside Hardware Live Preview & Embedded MCU Guide

Ironside treats **Embedded MCU** (with ESP32-S3 / ESP32-C3 as first-class reference boards and MCU-agnostic protocols) as its seventh official native production target via the `#![no_std]` Layer-4 crate `ironside-render-embedded` (ADR-0044). During development, instead of waiting 15–60 seconds to recompile and erase/reflash MCU Flash on every UI edit, flash a tiny **Hardware Preview Bridge** once and stream host-rendered dirty pixel tiles (`BinaryV1` over COBS + IEEE 802.3 CRC-32 + O(1) RLE) with bidirectional physical input events (`HardwareInputEvent`).

Always pass `--json` when invoking `is` from an AI Agent so `stdout` carries a deterministic JSON Schema Draft 2020-12 envelope and diagnostics remain on `stderr`.

## 1. Verify `is` Installation First

```bash
command -v is
type -a is
```

If missing, install from the workspace root via `cargo install --path crates/cli --locked`.

## 2. Run Offline-Safe Embedded `doctor` First

Inspect Cargo, hardware config precedence (`CLI flag > IRONSIDE_HW_* env > ~/.ironside/hardware.toml`), optional `espflash`/`probe-rs`, and detected serial/simulated targets:

```bash
is --json doctor --target esp32
```

No auth or network is required for serial or simulated targets. Wi-Fi TCP sessions reuse 128-bit ephemeral tokens and never print raw secrets.

## 3. Discover and Resolve a Stable Hardware Device ID

List connected USB-CDC/UART boards (identified via Espressif `VID 0x303A`, Silicon Labs `0x10C4`, WCH `0x1A86`, FTDI `0x0403`), configured TCP endpoints, and built-in virtual displays (`sim-st7789`, `sim-ssd1306`), then resolve to a stable ID:

```bash
is --json hardware list
is --json hardware resolve <device-id-or-port>
```

## 4. Safe Read-Only Inspection & Schema Verification

Confirm `BinaryV1` handshake, negotiated `DisplayTarget` (resolution, pixel format, `max_tile_bytes`, RLE capability), and round-trip latency before pushing frames or writing Flash:

```bash
is --json hardware inspect <device-id>
is --json schema validate DisplayTarget <display.json>
is --json schema validate HardwareInputEvent <input.json>
```

## 5. Zero-Reflash Live Hardware Development Loop

For sub-second UI iteration on physical ESP32 hardware (or offline virtual hardware screens):

```bash
# Dry-run / single verified roundtrip against built-in ST7789 simulator (no physical board needed)
is --json dev --target esp32 --device sim-st7789 --once

# Live USB-CDC / UART zero-reflash loop against a physical ESP32 board
is dev --target esp32 --device <device-id> --transport serial --baud 921600 --display st7789
```

Why this stays fast: Level 1 asset edits (`<= 50ms`) refresh pixels without recompiling; Rust UI edits recompile only the native host binary while **Preview Relay** holds the serial/TCP link open, toggles a lightweight `Rebuilding` banner, restores `DevReloadSnapshot` / `Action Log`, and flushes only changed dirty-rectangle strip tiles with `FrameAck` backpressure.

## 6. Controlled Write Paths (`--dry-run` First)

```bash
# 1) Generate a #![no_std] Hardware Preview Bridge firmware crate (preview first)
is --json hardware init-bridge ./my-esp32-bridge --board esp32s3 --display st7789-rgb565 --transport usb-cdc --dry-run
is --json hardware init-bridge ./my-esp32-bridge --board esp32s3 --display st7789-rgb565 --transport usb-cdc

# 2) Preview one-time Flash command plan (NEVER remove --dry-run without explicit user approval)
is --json hardware flash-bridge ./my-esp32-bridge --device <device-id> --dry-run

# 3) Validate & inject a physical HardwareInputEvent (button, encoder, touch, gpio, sensor)
is --json hardware send-input <device-id> --kind encoder --params '{"id":0,"delta":2,"pressed":false}' --dry-run
is --json hardware send-input <device-id> --kind encoder --params '{"id":0,"delta":2,"pressed":false}'
```

## 7. Standalone Production Firmware & Zero-Residue Audit

When shipping offline MCU firmware (no host PC attached), build from `platform-shells/embedded/esp32/standalone-esp-idf/` (ESP-IDF `std`) or `#![no_std]` `ironside-render-embedded` (`default-features = false`), and verify zero Debug/Preview/Web residue:

```bash
is --json package --target esp32 --dry-run
cargo check -p ironside-render-embedded --no-default-features --locked
cargo run -p ironside-xtask --locked -- audit
```

## 8. Raw Frame Escape Hatch

Send low-level `BinaryV1` diagnostic frames directly when higher-level commands are insufficient:

```bash
is --json hardware frame <device-id> --op ping --payload '{"nonce":42}'
is --json hardware frame <device-id> --op info
```

## 9. Safety Rules (Do Not Violate)

- **Never run `is hardware flash-bridge` without `--dry-run`**, or `is run --target esp32 --device ...` against a physical serial port, without explicit user confirmation — writing Flash erases existing device firmware.
- **Never skip `--dry-run`** on first-time `init-bridge`, `flash-bridge`, or `send-input` calls against real hardware.
- **Keep `ironside-render-embedded` `#![no_std]`-clean** and Layer-4-isolated (zero lateral dependencies on `render-software`, `render-gpu`, `platform`, or Layer 5 crates).
- **Never leak `ironside-devtools` or preview bridges into standalone MCU release manifests** (`xtask audit` enforces this automatically).

## 10. Copy-Pasteable Examples

```bash
# Example 1: Offline embedded doctor + discover simulated boards + inspect ST7789 RTT
is --json doctor --target esp32 && is --json hardware list --transport sim && is --json hardware inspect sim-st7789

# Example 2: Single-cycle zero-reflash live preview & rotary encoder input test (no hardware required)
is --json dev --target esp32 --device sim-st7789 --once
is --json hardware send-input sim-st7789 --kind encoder --params '{"id":0,"delta":-3,"pressed":true}'

# Example 3: Preview ESP32-C3 + SSD1306 bridge scaffold and espflash plan safely
is --json hardware init-bridge /tmp/esp32c3-oled-bridge --board esp32c3 --display ssd1306-mono1 --transport uart --dry-run
is --json hardware flash-bridge /tmp/esp32c3-oled-bridge --device sim-ssd1306 --dry-run
```

## Progressive Disclosure References

Load only what the current task requires:

- [Normative Hardware & Embedded Standards Baseline and BinaryV1 Wire Spec](references/standards-and-protocol.md): COBS, IEEE Std 802.3-2022 / ISO/IEC 13239 CRC-32, MIPI DBI-2 / DCS v2.1, SSD1306 vertical pages, ITU-R BT.709-6, POSIX.1-2024 / Darwin / Win32 serial contracts, USB HID 1.7, USB VID/PID registry, and `BinaryV1` packet layouts.
- [ESP32 Zero-Reflash Bridge & Standalone Production Workflows](references/esp32-workflows.md): `bridge-esp-hal` (`#![no_std]`), `standalone-esp-idf` (`std`), `EmbeddedDisplaySink` wiring for `mipidsi` / `ssd1306`, config file format, and serial troubleshooting.
