//! Compact `#![no_std]` binary wire protocol (`BinaryV1`) for **Hardware Preview Bridge**
//! links over USB-CDC/UART (COBS + IEEE 802.3 CRC-32) and Wi-Fi TCP (ADR-0044).
//!
//! All multi-byte fields use IETF STD 5 / RFC 791 network byte order (Big-Endian):
//! `[magic: 2B = b"IH", version: 1B = 1, opcode: 1B, body_len: 2B u16 BE, body: body_len B, crc32: 4B u32 BE]`

mod decode;
mod encode;

use core::fmt;

use crate::cobs;
use crate::pixel::{DisplaySpec, EmbeddedPixelFormat, TileRect};
use crate::rle::TileCompression;

pub use decode::{decode_cobs_packet, decode_raw_packet};
pub use encode::{encode_cobs_packet, encode_raw_packet};

/// Two-byte magic prefix (`"IH"` for Ironside Hardware).
pub const HARDWARE_FRAME_MAGIC: [u8; 2] = *b"IH";

/// Hardware binary wire protocol version (`BinaryV1`).
pub const HARDWARE_PROTOCOL_VERSION: u8 = 1;

/// Capability flag bit 0: host-rendered dirty-tile pixel stream (`BinaryV1`).
pub const MODE_DIRTY_TILE_STREAM: u8 = 0x01;

/// Capability flag bit 1: reserved forward-compatible compact binary `RenderScene` command stream.
pub const MODE_SCENE_BINARY: u8 = 0x02;

/// Fixed envelope overhead: 6-byte header + 4-byte IEEE 802.3 CRC-32 trailer.
pub const WIRE_ENVELOPE_OVERHEAD: usize = 10;

/// Compact binary representation of a hardware panel/peripheral input event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireInput {
    Button {
        code: u16,
        /// `0` = Released, `1` = Pressed, `2` = Repeat, `3` = LongPress.
        state: u8,
        timestamp_ms: u32,
    },
    RotaryEncoder {
        id: u8,
        delta: i16,
        pressed: bool,
        timestamp_ms: u32,
    },
    Touch {
        contact_id: u8,
        x: u16,
        y: u16,
        /// `0` = Down, `1` = Move, `2` = Up, `3` = Cancel.
        phase: u8,
        timestamp_ms: u32,
    },
    Gpio {
        pin: u16,
        high: bool,
        timestamp_ms: u32,
    },
    SensorInt {
        channel_id: u16,
        value: i64,
        timestamp_ms: u32,
    },
}

/// Zero-allocation borrowed wire message exchanged between host **Preview Relay** and MCU
/// **Hardware Preview Bridge**.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireMessage<'a> {
    Hello {
        protocol_version: u8,
        mode_flags: u8,
        display: DisplaySpec,
        /// Short ASCII chip tag (up to 16 bytes, e.g. `b"esp32s3"`).
        chip_tag: &'a [u8],
    },
    HelloAck {
        protocol_version: u8,
        active_mode: u8,
        max_in_flight: u8,
    },
    DirtyTile {
        frame_seq: u32,
        tile_index: u16,
        tile_count: u16,
        rect: TileRect,
        pixel_format: EmbeddedPixelFormat,
        compression: TileCompression,
        payload: &'a [u8],
    },
    FrameCommit {
        frame_seq: u32,
        kernel_revision: u32,
        tile_count: u16,
    },
    FrameAck {
        frame_seq: u32,
        flush_us: u32,
        dropped_frames: u16,
    },
    Rebuilding {
        active: bool,
    },
    Input(WireInput),
    Ping {
        nonce: u32,
    },
    Pong {
        nonce: u32,
    },
    Error {
        code: u8,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WireError {
    BufferTooSmall,
    InvalidMagic,
    UnsupportedVersion(u8),
    InvalidOpcode(u8),
    CrcMismatch { expected: u32, actual: u32 },
    MalformedBody,
    Cobs(cobs::CobsError),
}

impl fmt::Display for WireError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BufferTooSmall => f.write_str("wire buffer too small"),
            Self::InvalidMagic => f.write_str("invalid hardware wire magic (expected `IH`)"),
            Self::UnsupportedVersion(v) => write!(f, "unsupported hardware wire version {v}"),
            Self::InvalidOpcode(op) => write!(f, "unknown hardware wire opcode 0x{op:02x}"),
            Self::CrcMismatch { expected, actual } => {
                write!(
                    f,
                    "CRC-32/ISO-HDLC mismatch (expected 0x{expected:08x}, got 0x{actual:08x})"
                )
            }
            Self::MalformedBody => f.write_str("malformed hardware wire message body"),
            Self::Cobs(err) => write!(f, "COBS framing error: {err}"),
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for WireError {}
