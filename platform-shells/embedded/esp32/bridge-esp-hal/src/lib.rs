//! Reference `#![no_std]` ESP32 **Hardware Preview Bridge** firmware (ADR-0044).
//!
//! Flashed ONCE to an ESP32-S3 or ESP32-C3 board. Receives COBS + IEEE 802.3 CRC-32 `BinaryV1`
//! dirty-tile pixel streams from `is dev --target esp32`, decompresses O(1)-memory RLE tiles,
//! blits directly to physical SPI TFT ([`MipiDbiDisplaySink`] ST7789/ILI9341 RGB565Be) or I2C OLED
//! ([`Ssd1306PageSink`] Mono1VerticalPage), and sends `FrameAck` + debounced GPIO button and
//! quadrature rotary-encoder events back to the host.

#![no_std]

pub mod display;
pub mod input;

use ironside_render_embedded::cobs::CobsFrameAccumulator;
use ironside_render_embedded::pixel::DisplaySpec;
use ironside_render_embedded::sink::{BridgeAction, BridgeStateMachine, EmbeddedDisplaySink};
use ironside_render_embedded::wire::{
    WireInput, WireMessage, decode_raw_packet, encode_cobs_packet,
};

pub use display::{
    DcPin, I2cDisplayBus, MIPI_DCS_CASET, MIPI_DCS_COLMOD, MIPI_DCS_DISPON, MIPI_DCS_INVOFF,
    MIPI_DCS_INVON, MIPI_DCS_MADCTL, MIPI_DCS_RAMWR, MIPI_DCS_RASET, MIPI_DCS_SLPOUT,
    MIPI_DCS_SWRESET, MipiDbiBus, MipiDbiDisplaySink, SSD1306_CTRL_CMD, SSD1306_CTRL_DATA,
    SSD1306_DEFAULT_ADDR, SpiDcMipiBus, SpiWriteBus, Ssd1306PageSink,
};
pub use input::{
    BUTTON_LONG_PRESS, BUTTON_PRESSED, BUTTON_RELEASED, BUTTON_REPEAT, ButtonDebouncer,
    RotaryEncoderDecoder, TouchPanelBridge,
};

/// Selects the active physical panel specification at compile time.
pub const fn board_display_spec() -> DisplaySpec {
    #[cfg(feature = "ssd1306-mono1")]
    {
        DisplaySpec::ssd1306_128x64()
    }
    #[cfg(all(not(feature = "ssd1306-mono1"), feature = "ili9341-rgb565"))]
    {
        DisplaySpec {
            width: 320,
            height: 240,
            ..DisplaySpec::st7789_240x320()
        }
    }
    #[cfg(all(not(feature = "ssd1306-mono1"), not(feature = "ili9341-rgb565")))]
    {
        DisplaySpec::st7789_240x320()
    }
}

/// Board chip tag advertised in the `BinaryV1` `Hello` handshake.
pub const fn board_chip_tag() -> &'static [u8] {
    #[cfg(feature = "esp32c3")]
    {
        b"esp32c3"
    }
    #[cfg(not(feature = "esp32c3"))]
    {
        b"esp32s3"
    }
}

/// Zero-allocation main bridge loop step: feed incoming USB-CDC / UART / TCP bytes into
/// `CobsFrameAccumulator`, apply decoded frames via `BridgeStateMachine`, and emit COBS replies.
#[allow(clippy::too_many_arguments)]
pub fn process_rx_byte<S, F>(
    byte: u8,
    acc: &mut CobsFrameAccumulator<10240>,
    raw_buf: &mut [u8],
    decompress_scratch: &mut [u8],
    tx_raw: &mut [u8],
    tx_cobs: &mut [u8],
    sm: &mut BridgeStateMachine,
    sink: &mut S,
    mut write_tx: F,
) where
    S: EmbeddedDisplaySink,
    F: FnMut(&[u8]),
{
    if let Some(Ok(raw_len)) = acc.push_byte(byte, raw_buf)
        && let Ok(msg) = decode_raw_packet(&raw_buf[..raw_len])
        && let Ok(action) = sm.handle_message(msg, sink, decompress_scratch, 0)
    {
        let reply = match action {
            BridgeAction::None => None,
            BridgeAction::SendHello => Some(sm.hello_message(board_chip_tag())),
            BridgeAction::SendFrameAck {
                frame_seq,
                flush_us,
                dropped_frames,
            } => Some(WireMessage::FrameAck {
                frame_seq,
                flush_us,
                dropped_frames,
            }),
            BridgeAction::SendPong { nonce } => Some(WireMessage::Pong { nonce }),
            BridgeAction::SendError { code } => Some(WireMessage::Error { code }),
        };
        if let Some(reply_msg) = reply
            && let Ok(n) = encode_cobs_packet(&reply_msg, tx_raw, tx_cobs)
        {
            write_tx(&tx_cobs[..n]);
        }
    }
}

/// Helper to forward a physical button/rotary-encoder/touch GPIO event back to the host relay.
pub fn send_hardware_input<F>(
    input: WireInput,
    tx_raw: &mut [u8],
    tx_cobs: &mut [u8],
    mut write_tx: F,
) where
    F: FnMut(&[u8]),
{
    if let Ok(n) = encode_cobs_packet(&WireMessage::Input(input), tx_raw, tx_cobs) {
        write_tx(&tx_cobs[..n]);
    }
}

#[cfg(test)]
mod tests;
