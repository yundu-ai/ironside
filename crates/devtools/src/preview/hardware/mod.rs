//! Host-side **Live Preview** relay for embedded MCU **Hardware Preview Bridge** boards over
//! USB-CDC/UART serial, Wi-Fi TCP, and in-process simulation (ADR-0044).

mod convert;
pub mod serial;
pub mod sim;
#[cfg(test)]
mod tests;

use std::time::{Duration, Instant};

use ironside_core::hardware::{
    DisplayTarget, HardwareBridgeMode, HardwareBridgeStatus, HardwareInputEvent,
};
#[cfg(debug_assertions)]
use ironside_debug::{DebugEventKind, DebugLayer};
use ironside_debug::{debug_counter, debug_span};
use ironside_render_embedded::cobs::max_encoded_len;
use ironside_render_embedded::pixel::{DisplaySpec, TileRect, encode_rgba8_tile};
use ironside_render_embedded::rle::{TileCompression, encode_tile_best};
use ironside_render_embedded::sink::split_dirty_rect_to_tiles;
use ironside_render_embedded::wire::{
    HARDWARE_PROTOCOL_VERSION, MODE_DIRTY_TILE_STREAM, WIRE_ENVELOPE_OVERHEAD, WireMessage,
    decode_cobs_packet, encode_cobs_packet,
};

pub use convert::{core_input_to_wire, wire_input_to_core};
pub use serial::{
    DEFAULT_HARDWARE_BAUD, SerialPortInfo, SerialPortTransport, TcpHardwareTransport,
    discover_serial_ports, lookup_usb_vendor,
};
pub use sim::SimulatedHardwareBridge;

/// Bidirectional COBS-framed packet transport between host **Preview Relay** and an MCU bridge.
pub trait HardwarePreviewTransport {
    /// Writes one complete COBS-framed packet (ending in `0x00`) to the hardware link.
    fn send_cobs_packet(&mut self, packet: &[u8]) -> Result<(), String>;

    /// Reads the next complete COBS-framed packet (excluding trailing `0x00`) within `timeout`.
    /// Returns `Ok(None)` on timeout when no packet arrived.
    fn recv_cobs_packet(&mut self, timeout: Duration) -> Result<Option<Vec<u8>>, String>;
}

/// Host relay streaming dirty-rectangle tiles to a connected **Hardware Preview Bridge** with
/// 1-slot backpressure (`FrameAck`) and bidirectional **Hardware Input Event** collection.
pub struct HardwarePreviewRelay<T: HardwarePreviewTransport> {
    transport: T,
    device_id: String,
    display: DisplayTarget,
    active_mode: HardwareBridgeMode,
    next_frame_seq: u32,
    frames_sent: u64,
    frames_acked: u64,
    tiles_sent: u64,
    bytes_sent: u64,
    bytes_saved_rle: u64,
    last_rtt_us: u64,
    rebuilding: bool,
    connected: bool,
    inbound_inputs: Vec<HardwareInputEvent>,
}

impl<T: HardwarePreviewTransport> HardwarePreviewRelay<T> {
    pub fn new(transport: T, device_id: impl Into<String>, display: DisplayTarget) -> Self {
        Self {
            transport,
            device_id: device_id.into(),
            display,
            active_mode: HardwareBridgeMode::DirtyTileStream,
            next_frame_seq: 1,
            frames_sent: 0,
            frames_acked: 0,
            tiles_sent: 0,
            bytes_sent: 0,
            bytes_saved_rle: 0,
            last_rtt_us: 0,
            rebuilding: false,
            connected: false,
            inbound_inputs: Vec::new(),
        }
    }

    pub fn transport(&self) -> &T {
        &self.transport
    }

    pub fn transport_mut(&mut self) -> &mut T {
        &mut self.transport
    }

    pub fn display_target(&self) -> &DisplayTarget {
        &self.display
    }

    pub fn status(&self) -> HardwareBridgeStatus {
        HardwareBridgeStatus {
            connected: self.connected,
            device_id: self.device_id.clone(),
            display: self.display.clone(),
            active_mode: self.active_mode,
            frames_sent: self.frames_sent,
            frames_acked: self.frames_acked,
            tiles_sent: self.tiles_sent,
            bytes_sent: self.bytes_sent,
            bytes_saved_rle: self.bytes_saved_rle,
            last_rtt_us: self.last_rtt_us,
            rebuilding: self.rebuilding,
        }
    }

    /// Performs the `Hello` / `HelloAck` handshake, updating the negotiated [`DisplayTarget`].
    pub fn handshake(&mut self, timeout: Duration) -> Result<DisplayTarget, String> {
        let _span = debug_span!(
            DebugLayer::Platform,
            DebugEventKind::Span,
            "preview.hardware_handshake",
            "hardware bridge handshake"
        );
        let hello_probe = WireMessage::Hello {
            protocol_version: HARDWARE_PROTOCOL_VERSION,
            mode_flags: MODE_DIRTY_TILE_STREAM,
            display: DisplaySpec::from(&self.display),
            chip_tag: b"host",
        };
        self.send_wire(&hello_probe)?;

        let deadline = Instant::now() + timeout;
        let mut raw_buf = vec![0u8; 4096];
        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let Some(packet) = self.transport.recv_cobs_packet(remaining)? else {
                break;
            };
            let msg = decode_cobs_packet(&packet, &mut raw_buf)
                .map_err(|e| format!("invalid handshake packet: {e}"))?;
            if let WireMessage::Hello {
                protocol_version,
                display,
                ..
            } = msg
            {
                if protocol_version != HARDWARE_PROTOCOL_VERSION {
                    return Err(format!(
                        "unsupported bridge protocol version {protocol_version}"
                    ));
                }
                self.display = convert::display_target_from_spec(display);
                let ack = WireMessage::HelloAck {
                    protocol_version: HARDWARE_PROTOCOL_VERSION,
                    active_mode: MODE_DIRTY_TILE_STREAM,
                    max_in_flight: 1,
                };
                self.send_wire(&ack)?;
                self.connected = true;
                return Ok(self.display.clone());
            }
        }
        Err("timed out waiting for Hardware Preview Bridge `Hello` handshake".to_string())
    }

    /// Sends a `Ping` and waits for the matching `Pong`, returning round-trip microseconds.
    pub fn ping(&mut self, nonce: u32, timeout: Duration) -> Result<u64, String> {
        let started = Instant::now();
        self.send_wire(&WireMessage::Ping { nonce })?;
        let deadline = Instant::now() + timeout;
        let mut raw_buf = vec![0u8; 512];
        while Instant::now() < deadline {
            let rem = deadline.saturating_duration_since(Instant::now());
            let Some(pkt) = self.transport.recv_cobs_packet(rem)? else {
                break;
            };
            let msg = decode_cobs_packet(&pkt, &mut raw_buf)
                .map_err(|e| format!("invalid pong packet: {e}"))?;
            match msg {
                WireMessage::Pong { nonce: rx } if rx == nonce => {
                    let rtt = started.elapsed().as_micros() as u64;
                    self.last_rtt_us = rtt;
                    return Ok(rtt);
                }
                WireMessage::Input(input) => self.inbound_inputs.push(wire_input_to_core(input)),
                _ => {}
            }
        }
        Err("timed out waiting for hardware `Pong`".to_string())
    }

    /// Toggles the lightweight `Rebuilding` banner without disconnecting the hardware link.
    pub fn set_rebuilding(&mut self, active: bool) -> Result<(), String> {
        self.rebuilding = active;
        self.send_wire(&WireMessage::Rebuilding { active })
    }

    /// Encodes dirty rectangles from a straight RGBA8 host frame into target pixel tiles,
    /// streams them with RLE-or-Raw auto-selection, and awaits `FrameAck` backpressure.
    pub fn push_rgba8_frame(
        &mut self,
        rgba: &[u8],
        dirty_rects: &[TileRect],
        kernel_revision: u32,
        ack_timeout: Duration,
    ) -> Result<u32, String> {
        let _span = debug_span!(
            DebugLayer::Platform,
            DebugEventKind::Span,
            "preview.hardware_push_frame",
            "streaming dirty tiles to hardware display"
        );
        let spec = DisplaySpec::from(&self.display);
        let rects: Vec<TileRect> = if dirty_rects.is_empty() || !spec.supports_partial_flush {
            vec![spec.full_rect()]
        } else {
            dirty_rects.to_vec()
        };

        let mut tiles = Vec::new();
        for rect in rects {
            tiles.extend(split_dirty_rect_to_tiles(rect, spec));
        }
        if tiles.is_empty() {
            return Ok(self.next_frame_seq.saturating_sub(1));
        }

        let frame_seq = self.next_frame_seq;
        self.next_frame_seq = self.next_frame_seq.wrapping_add(1).max(1);
        let tile_count = tiles.len().min(u16::MAX as usize) as u16;
        let unit_bytes = spec.pixel_format.rle_unit_bytes();

        let started = Instant::now();
        let mut raw_tile = Vec::new();
        let mut comp_buf = Vec::new();

        for (idx, tile) in tiles.iter().take(tile_count as usize).enumerate() {
            let needed = spec.pixel_format.tile_byte_len(tile.width, tile.height);
            raw_tile.resize(needed, 0);
            encode_rgba8_tile(
                rgba,
                spec.width,
                spec.height,
                *tile,
                spec.pixel_format,
                &mut raw_tile,
            )
            .ok_or_else(|| "host RGBA8 buffer size does not match DisplayTarget".to_string())?;

            comp_buf.resize(needed + needed / 64 + 64, 0);
            let (compression, comp_len) =
                encode_tile_best(&raw_tile, unit_bytes, spec.supports_rle, &mut comp_buf)
                    .map_err(|e| format!("tile RLE encode error: {e}"))?;
            if compression == TileCompression::Rle && needed > comp_len {
                self.bytes_saved_rle += (needed - comp_len) as u64;
            }

            let msg = WireMessage::DirtyTile {
                frame_seq,
                tile_index: idx as u16,
                tile_count,
                rect: *tile,
                pixel_format: spec.pixel_format,
                compression,
                payload: &comp_buf[..comp_len],
            };
            self.send_wire(&msg)?;
            self.tiles_sent += 1;
        }

        self.send_wire(&WireMessage::FrameCommit {
            frame_seq,
            kernel_revision,
            tile_count,
        })?;
        self.frames_sent += 1;
        debug_counter!(DebugLayer::Platform, "preview.hardware_frames_sent", 1.0);

        let deadline = Instant::now() + ack_timeout;
        let mut raw_buf = vec![0u8; 512];
        while Instant::now() < deadline {
            let rem = deadline.saturating_duration_since(Instant::now());
            let Some(pkt) = self.transport.recv_cobs_packet(rem)? else {
                break;
            };
            let msg = decode_cobs_packet(&pkt, &mut raw_buf)
                .map_err(|e| format!("invalid bridge packet while awaiting FrameAck: {e}"))?;
            match msg {
                WireMessage::FrameAck {
                    frame_seq: ack_seq, ..
                } if ack_seq == frame_seq => {
                    self.frames_acked += 1;
                    self.last_rtt_us = started.elapsed().as_micros() as u64;
                    return Ok(frame_seq);
                }
                WireMessage::Input(input) => {
                    self.inbound_inputs.push(wire_input_to_core(input));
                }
                _ => {}
            }
        }
        Err(format!(
            "timed out waiting for `FrameAck` for frame_seq={frame_seq}"
        ))
    }

    /// Polls any pending inbound hardware input events from the bridge.
    pub fn poll_inputs(&mut self, timeout: Duration) -> Result<Vec<HardwareInputEvent>, String> {
        let mut raw_buf = vec![0u8; 512];
        while let Some(pkt) = self.transport.recv_cobs_packet(timeout)? {
            let msg = decode_cobs_packet(&pkt, &mut raw_buf)
                .map_err(|e| format!("invalid hardware input packet: {e}"))?;
            if let WireMessage::Input(input) = msg {
                self.inbound_inputs.push(wire_input_to_core(input));
            }
        }
        Ok(std::mem::take(&mut self.inbound_inputs))
    }

    fn send_wire(&mut self, msg: &WireMessage<'_>) -> Result<(), String> {
        let body_est = match msg {
            WireMessage::DirtyTile { payload, .. } => payload.len() + 32,
            _ => 128,
        };
        let raw_cap = body_est + WIRE_ENVELOPE_OVERHEAD;
        let mut raw = vec![0u8; raw_cap];
        let mut cobs = vec![0u8; max_encoded_len(raw_cap) + 1];
        let written = encode_cobs_packet(msg, &mut raw, &mut cobs)
            .map_err(|e| format!("failed to encode hardware wire message: {e}"))?;
        self.transport.send_cobs_packet(&cobs[..written])?;
        self.bytes_sent += written as u64;
        Ok(())
    }
}
