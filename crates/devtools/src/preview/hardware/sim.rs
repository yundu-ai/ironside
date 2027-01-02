//! In-process virtual ESP32 **Hardware Preview Bridge** executing the real `#![no_std]`
//! [`BridgeStateMachine`] and [`MemoryDisplaySink`] over COBS + IEEE 802.3 CRC-32 frames.

use std::collections::VecDeque;
use std::time::Duration;

use ironside_core::hardware::{DisplayTarget, HardwareInputEvent};
use ironside_render_embedded::cobs::{FRAME_DELIMITER, max_encoded_len};
use ironside_render_embedded::pixel::DisplaySpec;
use ironside_render_embedded::sink::{BridgeAction, BridgeStateMachine, MemoryDisplaySink};
use ironside_render_embedded::wire::{
    WIRE_ENVELOPE_OVERHEAD, WireMessage, decode_cobs_packet, encode_cobs_packet,
};

use super::{HardwarePreviewTransport, core_input_to_wire};

/// Simulated hardware board wired directly to a [`HardwarePreviewRelay`] via COBS frames.
pub struct SimulatedHardwareBridge {
    chip_tag: String,
    state_machine: BridgeStateMachine,
    sink: MemoryDisplaySink,
    outbox: VecDeque<Vec<u8>>,
    decompress_scratch: Vec<u8>,
}

impl SimulatedHardwareBridge {
    pub fn new(chip_tag: impl Into<String>, display: &DisplayTarget) -> Self {
        let spec = DisplaySpec::from(display);
        let scratch_len = (spec.max_tile_bytes as usize).max(display.full_frame_bytes());
        Self {
            chip_tag: chip_tag.into(),
            state_machine: BridgeStateMachine::new(spec),
            sink: MemoryDisplaySink::new(spec),
            outbox: VecDeque::new(),
            decompress_scratch: vec![0u8; scratch_len.max(2048)],
        }
    }

    pub fn sink(&self) -> &MemoryDisplaySink {
        &self.sink
    }

    pub fn state_machine(&self) -> &BridgeStateMachine {
        &self.state_machine
    }

    /// Injects a physical hardware event into the bridge outbox as a COBS + CRC-32 `Input` frame.
    pub fn inject_input(&mut self, event: &HardwareInputEvent) -> Result<(), String> {
        let wire_input = core_input_to_wire(event)
            .ok_or_else(|| "unsupported sensor variant for BinaryV1 wire encoding".to_string())?;
        self.enqueue_message(&WireMessage::Input(wire_input))
    }

    fn enqueue_message(&mut self, msg: &WireMessage<'_>) -> Result<(), String> {
        let cap = 256 + WIRE_ENVELOPE_OVERHEAD;
        let mut raw = vec![0u8; cap];
        let mut cobs = vec![0u8; max_encoded_len(cap) + 1];
        let n = encode_cobs_packet(msg, &mut raw, &mut cobs)
            .map_err(|e| format!("simulated bridge encode failed: {e}"))?;
        let trimmed = cobs[..n]
            .strip_suffix(&[FRAME_DELIMITER])
            .unwrap_or(&cobs[..n])
            .to_vec();
        self.outbox.push_back(trimmed);
        Ok(())
    }
}

impl HardwarePreviewTransport for SimulatedHardwareBridge {
    fn send_cobs_packet(&mut self, packet: &[u8]) -> Result<(), String> {
        let mut raw_buf = vec![0u8; packet.len().max(256)];
        let msg = decode_cobs_packet(packet, &mut raw_buf)
            .map_err(|e| format!("simulated bridge failed to decode host packet: {e}"))?;
        let action = self
            .state_machine
            .handle_message(msg, &mut self.sink, &mut self.decompress_scratch, 380)
            .map_err(|e| format!("simulated bridge display error: {e}"))?;
        match action {
            BridgeAction::None => Ok(()),
            BridgeAction::SendHello => {
                let chip = self.chip_tag.clone();
                let hello = self.state_machine.hello_message(chip.as_bytes());
                self.enqueue_message(&hello)
            }
            BridgeAction::SendFrameAck {
                frame_seq,
                flush_us,
                dropped_frames,
            } => self.enqueue_message(&WireMessage::FrameAck {
                frame_seq,
                flush_us,
                dropped_frames,
            }),
            BridgeAction::SendPong { nonce } => self.enqueue_message(&WireMessage::Pong { nonce }),
            BridgeAction::SendError { code } => self.enqueue_message(&WireMessage::Error { code }),
        }
    }

    fn recv_cobs_packet(&mut self, _timeout: Duration) -> Result<Option<Vec<u8>>, String> {
        Ok(self.outbox.pop_front())
    }
}
