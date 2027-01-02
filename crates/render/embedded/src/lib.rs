//! Pure-Rust `#![no_std]` **Embedded Renderer** and **Hardware Preview Bridge** protocol
//! for Ironside (ADR-0044).
//!
//! Compiles with `--no-default-features` (pure `core`, zero heap allocation, zero external
//! dependencies) so bare-metal `esp-hal` MCU firmware and host preview relays share a single
//! zero-drift implementation of COBS framing, IEEE Std 802.3-2022 / ISO/IEC 13239 CRC-32, MIPI DBI-2 / SSD1306 pixel
//! conversion, O(1)-memory RLE compression, and `BinaryV1` dirty-tile streaming.
//!
//! **Stability Tier:** Tier 2 (0.x convergence toward 1.0 freeze — see `docs/STABILITY.md`).

#![no_std]
#![forbid(unsafe_code)]

#[cfg(feature = "alloc")]
extern crate alloc;
#[cfg(feature = "std")]
extern crate std;

pub mod cobs;
pub mod crc32;
pub mod pixel;
pub mod raster;
pub mod rle;
pub mod sink;
pub mod touch;
pub mod wire;

#[cfg(test)]
mod tests;

pub use cobs::{CobsError, CobsFrameAccumulator, decode as cobs_decode, encode as cobs_encode};
pub use crc32::crc32_ieee;
pub use pixel::{DisplaySpec, EmbeddedPixelFormat, EmbeddedRotation, TileRect};
#[cfg(feature = "scene")]
pub use raster::EmbeddedSceneRasterizer;
pub use raster::compact_font::{
    BUILTIN_COMPACT_ATLAS, CompactFontAtlas, CompactGlyph, encode_rle_1bit,
};
pub use rle::{TileCompression, decode_rle, encode_rle};
pub use sink::{BridgeAction, BridgeStateMachine, DisplaySinkError, EmbeddedDisplaySink};
#[cfg(feature = "alloc")]
pub use sink::{MemoryDisplaySink, split_dirty_rect_to_tiles};
pub use touch::{
    Ft6336u, Gt911, TouchCalibration, TouchEvent, TouchInputMapper, TouchPhase, TouchPoint,
    Xpt2046, Xpt2046Sample,
};
pub use wire::{
    HARDWARE_FRAME_MAGIC, HARDWARE_PROTOCOL_VERSION, MODE_DIRTY_TILE_STREAM, MODE_SCENE_BINARY,
    WireError, WireInput, WireMessage, decode_cobs_packet, decode_raw_packet, encode_cobs_packet,
    encode_raw_packet,
};
