# `ironside-render-embedded`

Layer-4 pure-Rust `#![no_std]` embedded display output backend and **Hardware Preview Bridge** wire protocol for Ironside (ADR-0044).

## Standards Baseline

- **Framing**: COBS (Cheshire & Baker, *IEEE/ACM Trans. Networking*, 1999) with `0x00` packet delimiter.
- **Integrity**: CRC-32/ISO-HDLC (IEEE Std 802.3-2022 / ISO/IEC 13239 / ITU-T V.42, reflected poly `0xEDB88320`, check value `0xCBF43926`).
- **Byte Order**: IETF STD 5 / RFC 791 Big-Endian control fields; explicit `Rgb565Be` (MIPI DBI-2 SPI) vs `Rgb565Le` (DMA/memory).
- **Display Addressing & Color**: MIPI DCS v2.1 (July 2024) (`CASET`/`RASET`/`RAMWR`/`MADCTL`/`COLMOD`), Solomon Systech SSD1306 vertical 8-pixel page layout, IEC 61966-2-1:1999/COR1:2014 sRGB & ITU-R BT.709-6 luma.
- **Zero Lateral Dependencies**: Compiles with `--no-default-features` (`#![no_std]`, zero heap allocation, zero external crates). Enable `scene` for standalone `RenderScene` rasterization onto any `EmbeddedDisplaySink`.
