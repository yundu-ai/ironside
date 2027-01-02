# Normative Hardware Standards Baseline & `BinaryV1` Wire Specification

Every layer of Ironside's embedded rendering and **Hardware Preview Bridge** stack follows published official standards or canonical Rust Embedded Working Group / Espressif specifications (ADR-0044).

## 1. Normative Standards Baseline

| Concern | Authoritative Standard / Spec | Pinned Details & Verification Vector |
| --- | --- | --- |
| **Serial Framing** | COBS (Cheshire & Baker, *IEEE/ACM Trans. Networking*, Vol. 7 No. 2, April 1999) | Max 254 non-zero byte runs, `0x00` packet delimiter, worst-case overhead `ceil(N / 254) + 1` bytes (`cobs 0.5.1` compatible) |
| **Integrity Checksum** | IEEE Std 802.3-2022 / ISO/IEC 13239 / ITU-T V.42 (03/2002) (`CRC-32/ISO-HDLC`) | Reflected poly `0xEDB88320`, init `0xFFFFFFFF`, final XOR `0xFFFFFFFF`; normative check value `CRC32("123456789") == 0xCBF43926` (matches ESP-IDF `esp_rom_crc32_le`) |
| **Control Byte Order** | IETF STD 5 / RFC 791 Network Byte Order (Big-Endian) | All wire headers, lengths, sequence numbers, coordinates, and CRC trailers are Big-Endian |
| **Display Bus & Addressing** | MIPI DBI-2 & MIPI DCS v2.1 (July 2024) (`mipidsi 0.10.0`) | Rectangular tile windows map 1:1 to `CASET` (`0x2A`), `RASET` (`0x2B`), `RAMWR` (`0x2C`), `COLMOD` (`0x3A`, 16bpp=`0b101`), `MADCTL` (`0x36` 0/90/180/270°) |
| **RGB565 Pixel Byte Order** | MIPI DBI-2 SPI Option 1/3 vs CPU/DMA Memory | Explicit `Rgb565Be` (MSB-first SPI wire order for ST7789/ILI9341) vs `Rgb565Le` (parallel RGB / CPU native DMA) |
| **OLED Monochrome Layout** | Solomon Systech SSD1306 Datasheet (`ssd1306 0.10.0`) | `Mono1VerticalPage` packs 8 vertical pixels per column byte (LSB = top row); dirty rects auto-align to 8px page boundaries |
| **Color & Luma Conversion** | IEC 61966-2-1:1999/COR1:2014 (sRGB) & ITU-R BT.709-6 | Integer fixed-point luma `Y = (13933*R + 46871*G + 4732*B + 32768) >> 16` (`0.2126 R + 0.7152 G + 0.0722 B`) |
| **Rust Embedded Traits** | Rust Embedded WG & `embedded-graphics` | `embedded-hal 1.0.0`, `embedded-io 0.7.1`, `embedded-graphics-core 0.4.1`, `mipidsi 0.10.0`, `ssd1306 0.10.0`, `postcard 1.2.0` |
| **Espressif Ecosystem** | `esp-rs` Official Crates & USB PID Registry | `esp-hal 1.3.0` (`#![no_std]`), `esp-idf-svc 0.54.2` (`std`), `espflash 4.7.0`; USB VIDs: `0x303A` Espressif (`0x1001` USB-JTAG), `0x10C4` Silicon Labs (`0xEA60`), `0x1A86` WCH (`0x7523`), `0x0403` FTDI |
| **Host OS Serial APIs** | IEEE Std 1003.1-2024 (POSIX.1-2024, Issue 8 `termios`), Darwin `<IOKit/serial/ioss.h>`, Win32 Communications API | POSIX raw 8N1 (`cfmakeraw`, no `IXON`/`IXOFF` so `0x11`/`0x13` are never stripped); 64-bit macOS `IOSSIOSPEED = _IOW('T', 2, speed_t) = 0x80085402` for 460800/921600/1500000 baud; Win32 `\\.\COM<N>` prefix + `DCB` (`fBinary=1`) + `COMMTIMEOUTS` |
| **Hardware Input Semantics** | USB HID Usage Tables 1.7 / Linux `input-event-codes.h` | Buttons (`Pressed`/`Released`/`Repeat`/`LongPress`), quadrature rotary encoders (`REL_DIAL` `delta: i16`), touch (`ABS_MT_POSITION_X/Y`), GPIO, structured sensors |
| **Discovery & Machine Contracts** | RFC 6763 (updated by RFC 8553) DNS-SD + JSON Schema Draft 2020-12 | LAN service type `_ironside-hw._tcp.local.`; core schemas `DisplayTarget`, `HardwareInputEvent`, `HardwareDeviceDescriptor`, `HardwareBridgeStatus` |

## 2. `BinaryV1` Packet Envelope (`ironside-render-embedded::wire`)

Raw packet before COBS framing (minimum 10 bytes):

```text
+--------+---------+--------+----------+----------------+---------+
| Magic  | Version | Opcode | Body Len | Body           | CRC-32  |
| 2B "IH"| 1B (1)  | 1B     | 2B u16BE | Body Len bytes | 4B u32BE|
+--------+---------+--------+----------+----------------+---------+
```

On USB-CDC / UART / TCP links, every raw packet is COBS-encoded and terminated with a single `0x00` delimiter byte so link noise or reconnects resynchronize within one packet boundary.

### Opcodes

| Opcode | Name | Direction | Summary |
| --- | --- | --- | --- |
| `0x01` | `Hello` | Bridge <-> Host | Protocol version, mode flags (`0x01` DirtyTileStream, `0x02` reserved SceneBinary), `DisplaySpec`, ASCII chip tag |
| `0x02` | `HelloAck` | Host -> Bridge | Negotiated version, active mode, `max_in_flight` (`1`) |
| `0x03` | `DirtyTile` | Host -> Bridge | `frame_seq`, `tile_index`, `tile_count`, `TileRect (x,y,w,h)`, `pixel_format`, `compression` (`0=Raw`, `1=Rle`), tile payload |
| `0x04` | `FrameCommit` | Host -> Bridge | `frame_seq`, `kernel_revision`, `tile_count` |
| `0x05` | `FrameAck` | Bridge -> Host | `frame_seq`, `flush_us`, `dropped_frames` (backpressure flow control) |
| `0x06` | `Rebuilding` | Host -> Bridge | `active: bool` (shows/clears lightweight rebuild banner while host recompiles) |
| `0x07` | `Input` | Bridge -> Host | Compact binary `Button`, `RotaryEncoder`, `Touch`, `Gpio`, or `SensorInt` event |
| `0x08` / `0x09` | `Ping` / `Pong` | Bidirectional | `nonce: u32` RTT probe |
| `0x0A` | `Error` | Bidirectional | Protocol error code byte |

## 3. O(1)-Memory Pixel-Unit RLE Compression

Operates on `unit_bytes` (`2` for RGB565, `1` for Gray8/Mono1):

- Control byte `ctrl >= 0x80`: repeat next unit `(ctrl & 0x7F) + 1` times (`1..=128`).
- Control byte `ctrl < 0x80`: copy next `ctrl + 1` literal units verbatim (`1..=128`).
- Host automatically selects `TileCompression::Raw` whenever RLE does not strictly shrink the tile.
