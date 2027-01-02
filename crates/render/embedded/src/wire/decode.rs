//! Zero-allocation decoder and IEEE 802.3 CRC-32 verifier for `BinaryV1` hardware packets.

use crate::cobs::{self, FRAME_DELIMITER};
use crate::crc32::crc32_ieee;
use crate::pixel::{DisplaySpec, EmbeddedPixelFormat, EmbeddedRotation, TileRect};
use crate::rle::TileCompression;

use super::{
    HARDWARE_FRAME_MAGIC, HARDWARE_PROTOCOL_VERSION, WIRE_ENVELOPE_OVERHEAD, WireError, WireInput,
    WireMessage,
};

/// Decodes and CRC-32 verifies a raw binary packet without heap allocation.
pub fn decode_raw_packet(src: &[u8]) -> Result<WireMessage<'_>, WireError> {
    if src.len() < WIRE_ENVELOPE_OVERHEAD {
        return Err(WireError::MalformedBody);
    }
    if src[0..2] != HARDWARE_FRAME_MAGIC {
        return Err(WireError::InvalidMagic);
    }
    if src[2] != HARDWARE_PROTOCOL_VERSION {
        return Err(WireError::UnsupportedVersion(src[2]));
    }
    let opcode = src[3];
    let body_len = u16::from_be_bytes([src[4], src[5]]) as usize;
    if src.len() != 6 + body_len + 4 {
        return Err(WireError::MalformedBody);
    }
    let expected = u32::from_be_bytes([
        src[6 + body_len],
        src[7 + body_len],
        src[8 + body_len],
        src[9 + body_len],
    ]);
    let actual = crc32_ieee(&src[..6 + body_len]);
    if expected != actual {
        return Err(WireError::CrcMismatch { expected, actual });
    }
    decode_body(opcode, &src[6..6 + body_len])
}

/// Decodes a single COBS packet (with or without trailing `0x00`) into `raw_buf` and parses it.
pub fn decode_cobs_packet<'a>(
    cobs_bytes: &[u8],
    raw_buf: &'a mut [u8],
) -> Result<WireMessage<'a>, WireError> {
    let trimmed = cobs_bytes
        .strip_suffix(&[FRAME_DELIMITER])
        .unwrap_or(cobs_bytes);
    let raw_len = cobs::decode(trimmed, raw_buf).map_err(WireError::Cobs)?;
    decode_raw_packet(&raw_buf[..raw_len])
}

fn decode_body(opcode: u8, body: &[u8]) -> Result<WireMessage<'_>, WireError> {
    match opcode {
        0x01 => {
            if body.len() < 16 {
                return Err(WireError::MalformedBody);
            }
            let protocol_version = body[0];
            let mode_flags = body[1];
            let width = u16::from_be_bytes([body[2], body[3]]);
            let height = u16::from_be_bytes([body[4], body[5]]);
            let pixel_format =
                EmbeddedPixelFormat::from_wire_byte(body[6]).ok_or(WireError::MalformedBody)?;
            let rotation =
                EmbeddedRotation::from_wire_byte(body[7]).ok_or(WireError::MalformedBody)?;
            let flags = body[8];
            let max_tile_bytes = u32::from_be_bytes([body[9], body[10], body[11], body[12]]);
            let refresh_hz = u16::from_be_bytes([body[13], body[14]]);
            let tag_len = body[15] as usize;
            if body.len() != 16 + tag_len {
                return Err(WireError::MalformedBody);
            }
            Ok(WireMessage::Hello {
                protocol_version,
                mode_flags,
                display: DisplaySpec {
                    width,
                    height,
                    pixel_format,
                    rotation,
                    max_tile_bytes,
                    supports_partial_flush: (flags & 1) != 0,
                    supports_rle: (flags & 2) != 0,
                    refresh_hz,
                },
                chip_tag: &body[16..],
            })
        }
        0x02 if body.len() == 3 => Ok(WireMessage::HelloAck {
            protocol_version: body[0],
            active_mode: body[1],
            max_in_flight: body[2],
        }),
        0x03 if body.len() >= 18 => {
            let frame_seq = u32::from_be_bytes([body[0], body[1], body[2], body[3]]);
            let tile_index = u16::from_be_bytes([body[4], body[5]]);
            let tile_count = u16::from_be_bytes([body[6], body[7]]);
            let rect = TileRect::new(
                u16::from_be_bytes([body[8], body[9]]),
                u16::from_be_bytes([body[10], body[11]]),
                u16::from_be_bytes([body[12], body[13]]),
                u16::from_be_bytes([body[14], body[15]]),
            );
            let pixel_format =
                EmbeddedPixelFormat::from_wire_byte(body[16]).ok_or(WireError::MalformedBody)?;
            let compression =
                TileCompression::from_wire_byte(body[17]).ok_or(WireError::MalformedBody)?;
            Ok(WireMessage::DirtyTile {
                frame_seq,
                tile_index,
                tile_count,
                rect,
                pixel_format,
                compression,
                payload: &body[18..],
            })
        }
        0x04 if body.len() == 10 => Ok(WireMessage::FrameCommit {
            frame_seq: u32::from_be_bytes([body[0], body[1], body[2], body[3]]),
            kernel_revision: u32::from_be_bytes([body[4], body[5], body[6], body[7]]),
            tile_count: u16::from_be_bytes([body[8], body[9]]),
        }),
        0x05 if body.len() == 10 => Ok(WireMessage::FrameAck {
            frame_seq: u32::from_be_bytes([body[0], body[1], body[2], body[3]]),
            flush_us: u32::from_be_bytes([body[4], body[5], body[6], body[7]]),
            dropped_frames: u16::from_be_bytes([body[8], body[9]]),
        }),
        0x06 if body.len() == 1 => Ok(WireMessage::Rebuilding {
            active: body[0] != 0,
        }),
        0x07 => decode_input(body).map(WireMessage::Input),
        0x08 if body.len() == 4 => Ok(WireMessage::Ping {
            nonce: u32::from_be_bytes([body[0], body[1], body[2], body[3]]),
        }),
        0x09 if body.len() == 4 => Ok(WireMessage::Pong {
            nonce: u32::from_be_bytes([body[0], body[1], body[2], body[3]]),
        }),
        0x0A if body.len() == 1 => Ok(WireMessage::Error { code: body[0] }),
        0x02 | 0x03 | 0x04 | 0x05 | 0x06 | 0x08 | 0x09 | 0x0A => Err(WireError::MalformedBody),
        other => Err(WireError::InvalidOpcode(other)),
    }
}

fn decode_input(body: &[u8]) -> Result<WireInput, WireError> {
    if body.is_empty() {
        return Err(WireError::MalformedBody);
    }
    match body[0] {
        0x01 if body.len() == 8 => Ok(WireInput::Button {
            code: u16::from_be_bytes([body[1], body[2]]),
            state: body[3],
            timestamp_ms: u32::from_be_bytes([body[4], body[5], body[6], body[7]]),
        }),
        0x02 if body.len() == 9 => Ok(WireInput::RotaryEncoder {
            id: body[1],
            delta: i16::from_be_bytes([body[2], body[3]]),
            pressed: body[4] != 0,
            timestamp_ms: u32::from_be_bytes([body[5], body[6], body[7], body[8]]),
        }),
        0x03 if body.len() == 11 => Ok(WireInput::Touch {
            contact_id: body[1],
            x: u16::from_be_bytes([body[2], body[3]]),
            y: u16::from_be_bytes([body[4], body[5]]),
            phase: body[6],
            timestamp_ms: u32::from_be_bytes([body[7], body[8], body[9], body[10]]),
        }),
        0x04 if body.len() == 8 => Ok(WireInput::Gpio {
            pin: u16::from_be_bytes([body[1], body[2]]),
            high: body[3] != 0,
            timestamp_ms: u32::from_be_bytes([body[4], body[5], body[6], body[7]]),
        }),
        0x05 if body.len() == 15 => Ok(WireInput::SensorInt {
            channel_id: u16::from_be_bytes([body[1], body[2]]),
            value: i64::from_be_bytes([
                body[3], body[4], body[5], body[6], body[7], body[8], body[9], body[10],
            ]),
            timestamp_ms: u32::from_be_bytes([body[11], body[12], body[13], body[14]]),
        }),
        _ => Err(WireError::MalformedBody),
    }
}
