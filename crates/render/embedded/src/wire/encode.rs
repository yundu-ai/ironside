//! Zero-allocation encoder for `BinaryV1` hardware preview packets.

use crate::cobs::{self, FRAME_DELIMITER};
use crate::crc32::crc32_ieee;

use super::{
    HARDWARE_FRAME_MAGIC, HARDWARE_PROTOCOL_VERSION, WIRE_ENVELOPE_OVERHEAD, WireError, WireInput,
    WireMessage,
};

fn opcode_of(msg: &WireMessage<'_>) -> u8 {
    match msg {
        WireMessage::Hello { .. } => 0x01,
        WireMessage::HelloAck { .. } => 0x02,
        WireMessage::DirtyTile { .. } => 0x03,
        WireMessage::FrameCommit { .. } => 0x04,
        WireMessage::FrameAck { .. } => 0x05,
        WireMessage::Rebuilding { .. } => 0x06,
        WireMessage::Input(_) => 0x07,
        WireMessage::Ping { .. } => 0x08,
        WireMessage::Pong { .. } => 0x09,
        WireMessage::Error { .. } => 0x0A,
    }
}

fn put(buf: &mut [u8], pos: &mut usize, bytes: &[u8]) -> Result<(), WireError> {
    if *pos + bytes.len() > buf.len() {
        return Err(WireError::BufferTooSmall);
    }
    buf[*pos..*pos + bytes.len()].copy_from_slice(bytes);
    *pos += bytes.len();
    Ok(())
}

fn encode_body(msg: &WireMessage<'_>, body: &mut [u8]) -> Result<usize, WireError> {
    let mut p = 0usize;
    match *msg {
        WireMessage::Hello {
            protocol_version,
            mode_flags,
            display,
            chip_tag,
        } => {
            let tag_len = chip_tag.len().min(16);
            let flags =
                u8::from(display.supports_partial_flush) | (u8::from(display.supports_rle) << 1);
            put(body, &mut p, &[protocol_version, mode_flags])?;
            put(body, &mut p, &display.width.to_be_bytes())?;
            put(body, &mut p, &display.height.to_be_bytes())?;
            put(
                body,
                &mut p,
                &[
                    display.pixel_format.to_wire_byte(),
                    display.rotation.to_wire_byte(),
                    flags,
                ],
            )?;
            put(body, &mut p, &display.max_tile_bytes.to_be_bytes())?;
            put(body, &mut p, &display.refresh_hz.to_be_bytes())?;
            put(body, &mut p, &[tag_len as u8])?;
            put(body, &mut p, &chip_tag[..tag_len])?;
        }
        WireMessage::HelloAck {
            protocol_version,
            active_mode,
            max_in_flight,
        } => {
            put(
                body,
                &mut p,
                &[protocol_version, active_mode, max_in_flight],
            )?;
        }
        WireMessage::DirtyTile {
            frame_seq,
            tile_index,
            tile_count,
            rect,
            pixel_format,
            compression,
            payload,
        } => {
            put(body, &mut p, &frame_seq.to_be_bytes())?;
            put(body, &mut p, &tile_index.to_be_bytes())?;
            put(body, &mut p, &tile_count.to_be_bytes())?;
            put(body, &mut p, &rect.x.to_be_bytes())?;
            put(body, &mut p, &rect.y.to_be_bytes())?;
            put(body, &mut p, &rect.width.to_be_bytes())?;
            put(body, &mut p, &rect.height.to_be_bytes())?;
            put(
                body,
                &mut p,
                &[pixel_format.to_wire_byte(), compression.to_wire_byte()],
            )?;
            put(body, &mut p, payload)?;
        }
        WireMessage::FrameCommit {
            frame_seq,
            kernel_revision,
            tile_count,
        } => {
            put(body, &mut p, &frame_seq.to_be_bytes())?;
            put(body, &mut p, &kernel_revision.to_be_bytes())?;
            put(body, &mut p, &tile_count.to_be_bytes())?;
        }
        WireMessage::FrameAck {
            frame_seq,
            flush_us,
            dropped_frames,
        } => {
            put(body, &mut p, &frame_seq.to_be_bytes())?;
            put(body, &mut p, &flush_us.to_be_bytes())?;
            put(body, &mut p, &dropped_frames.to_be_bytes())?;
        }
        WireMessage::Rebuilding { active } => {
            put(body, &mut p, &[u8::from(active)])?;
        }
        WireMessage::Input(input) => match input {
            WireInput::Button {
                code,
                state,
                timestamp_ms,
            } => {
                put(body, &mut p, &[0x01])?;
                put(body, &mut p, &code.to_be_bytes())?;
                put(body, &mut p, &[state])?;
                put(body, &mut p, &timestamp_ms.to_be_bytes())?;
            }
            WireInput::RotaryEncoder {
                id,
                delta,
                pressed,
                timestamp_ms,
            } => {
                put(body, &mut p, &[0x02, id])?;
                put(body, &mut p, &delta.to_be_bytes())?;
                put(body, &mut p, &[u8::from(pressed)])?;
                put(body, &mut p, &timestamp_ms.to_be_bytes())?;
            }
            WireInput::Touch {
                contact_id,
                x,
                y,
                phase,
                timestamp_ms,
            } => {
                put(body, &mut p, &[0x03, contact_id])?;
                put(body, &mut p, &x.to_be_bytes())?;
                put(body, &mut p, &y.to_be_bytes())?;
                put(body, &mut p, &[phase])?;
                put(body, &mut p, &timestamp_ms.to_be_bytes())?;
            }
            WireInput::Gpio {
                pin,
                high,
                timestamp_ms,
            } => {
                put(body, &mut p, &[0x04])?;
                put(body, &mut p, &pin.to_be_bytes())?;
                put(body, &mut p, &[u8::from(high)])?;
                put(body, &mut p, &timestamp_ms.to_be_bytes())?;
            }
            WireInput::SensorInt {
                channel_id,
                value,
                timestamp_ms,
            } => {
                put(body, &mut p, &[0x05])?;
                put(body, &mut p, &channel_id.to_be_bytes())?;
                put(body, &mut p, &value.to_be_bytes())?;
                put(body, &mut p, &timestamp_ms.to_be_bytes())?;
            }
        },
        WireMessage::Ping { nonce } | WireMessage::Pong { nonce } => {
            put(body, &mut p, &nonce.to_be_bytes())?;
        }
        WireMessage::Error { code } => {
            put(body, &mut p, &[code])?;
        }
    }
    Ok(p)
}

/// Encodes `msg` into a raw binary packet with header + IEEE 802.3 CRC-32 trailer.
pub fn encode_raw_packet(msg: &WireMessage<'_>, dst: &mut [u8]) -> Result<usize, WireError> {
    if dst.len() < WIRE_ENVELOPE_OVERHEAD {
        return Err(WireError::BufferTooSmall);
    }
    let body_cap = dst.len() - WIRE_ENVELOPE_OVERHEAD;
    let body_len = encode_body(msg, &mut dst[6..6 + body_cap])?;
    if body_len > u16::MAX as usize {
        return Err(WireError::BufferTooSmall);
    }
    dst[0..2].copy_from_slice(&HARDWARE_FRAME_MAGIC);
    dst[2] = HARDWARE_PROTOCOL_VERSION;
    dst[3] = opcode_of(msg);
    dst[4..6].copy_from_slice(&(body_len as u16).to_be_bytes());
    let crc = crc32_ieee(&dst[..6 + body_len]);
    dst[6 + body_len..10 + body_len].copy_from_slice(&crc.to_be_bytes());
    Ok(10 + body_len)
}

/// Encodes `msg` into a COBS-framed byte packet ending with `0x00`, using `scratch` for the
/// intermediate raw packet.
pub fn encode_cobs_packet(
    msg: &WireMessage<'_>,
    scratch: &mut [u8],
    dst: &mut [u8],
) -> Result<usize, WireError> {
    let raw_len = encode_raw_packet(msg, scratch)?;
    let cobs_len = cobs::encode(&scratch[..raw_len], dst).map_err(WireError::Cobs)?;
    if cobs_len >= dst.len() {
        return Err(WireError::BufferTooSmall);
    }
    dst[cobs_len] = FRAME_DELIMITER;
    Ok(cobs_len + 1)
}
