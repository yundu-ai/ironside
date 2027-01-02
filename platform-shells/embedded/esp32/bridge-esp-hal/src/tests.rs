extern crate std;
use std::vec;
use std::vec::Vec;

use ironside_render_embedded::cobs::CobsFrameAccumulator;
use ironside_render_embedded::pixel::{DisplaySpec, EmbeddedPixelFormat, TileRect};
use ironside_render_embedded::rle::{TileCompression, encode_rle};
use ironside_render_embedded::sink::{BridgeStateMachine, DisplaySinkError, EmbeddedDisplaySink};
use ironside_render_embedded::wire::{
    WireInput, WireMessage, decode_cobs_packet, encode_cobs_packet,
};

use super::*;

#[derive(Debug, Clone, PartialEq, Eq)]
enum SpiOp {
    Cmd(u8),
    Data(Vec<u8>),
}

struct MockSpi {
    dc_is_data: bool,
    ops: Vec<SpiOp>,
}

impl MockSpi {
    fn new() -> Self {
        Self {
            dc_is_data: false,
            ops: Vec::new(),
        }
    }
}

struct SharedMockBus<'a>(&'a mut MockSpi);

impl MipiDbiBus for MockSpi {
    fn write_command(&mut self, cmd: u8, params: &[u8]) -> Result<(), DisplaySinkError> {
        self.dc_is_data = false;
        self.ops.push(SpiOp::Cmd(cmd));
        if !params.is_empty() {
            self.dc_is_data = true;
            self.ops.push(SpiOp::Data(params.to_vec()));
        }
        Ok(())
    }

    fn write_data(&mut self, data: &[u8]) -> Result<(), DisplaySinkError> {
        self.dc_is_data = true;
        self.ops.push(SpiOp::Data(data.to_vec()));
        Ok(())
    }
}

impl SpiWriteBus for SharedMockBus<'_> {
    fn write_bytes(&mut self, bytes: &[u8]) -> Result<(), DisplaySinkError> {
        if self.0.dc_is_data {
            self.0.ops.push(SpiOp::Data(bytes.to_vec()));
        } else {
            for &b in bytes {
                self.0.ops.push(SpiOp::Cmd(b));
            }
        }
        Ok(())
    }
}

struct MockDc<'a>(&'a mut bool);
impl DcPin for MockDc<'_> {
    fn set_command_mode(&mut self) -> Result<(), DisplaySinkError> {
        *self.0 = false;
        Ok(())
    }
    fn set_data_mode(&mut self) -> Result<(), DisplaySinkError> {
        *self.0 = true;
        Ok(())
    }
}

struct MockI2c {
    writes: Vec<(u8, Vec<u8>)>,
}

impl I2cDisplayBus for MockI2c {
    fn write_i2c(&mut self, address: u8, bytes: &[u8]) -> Result<(), DisplaySinkError> {
        self.writes.push((address, bytes.to_vec()));
        Ok(())
    }
}

#[test]
fn mipi_dbi_sink_emits_exact_init_and_caset_raset_ramwr_sequences() {
    let spec = DisplaySpec::st7789_240x320();
    let mut sink = MipiDbiDisplaySink::new(MockSpi::new(), spec)
        .with_offsets(0, 20)
        .with_max_chunk_bytes(4);
    sink.init_panel().expect("init panel");
    assert_eq!(
        sink.bus().ops,
        vec![
            SpiOp::Cmd(MIPI_DCS_SWRESET),
            SpiOp::Cmd(MIPI_DCS_SLPOUT),
            SpiOp::Cmd(MIPI_DCS_COLMOD),
            SpiOp::Data(vec![0x55]),
            SpiOp::Cmd(MIPI_DCS_MADCTL),
            SpiOp::Data(vec![0x00]),
            SpiOp::Cmd(MIPI_DCS_INVON),
            SpiOp::Cmd(MIPI_DCS_DISPON),
        ]
    );
    sink.bus_mut().ops.clear();

    // 2x2 RGB565Be tile at (10, 12) with y_offset=20 -> x=[10..=11], y=[32..=33]
    let pixels = [0xF8, 0x00, 0x07, 0xE0, 0x00, 0x1F, 0xFF, 0xFF];
    sink.flush_tile(
        TileRect::new(10, 12, 2, 2),
        EmbeddedPixelFormat::Rgb565Be,
        &pixels,
    )
    .expect("flush tile");

    assert_eq!(
        sink.bus().ops,
        vec![
            SpiOp::Cmd(MIPI_DCS_CASET),
            SpiOp::Data(vec![0x00, 10, 0x00, 11]),
            SpiOp::Cmd(MIPI_DCS_RASET),
            SpiOp::Data(vec![0x00, 32, 0x00, 33]),
            SpiOp::Cmd(MIPI_DCS_RAMWR),
            SpiOp::Data(vec![0xF8, 0x00, 0x07, 0xE0]),
            SpiOp::Data(vec![0x00, 0x1F, 0xFF, 0xFF]),
        ]
    );

    // Verify SpiDcMipiBus DC pin toggling directly.
    let mut dc_state = true;
    let mut rec = MockSpi::new();
    {
        let mut dc = MockDc(&mut dc_state);
        dc.set_command_mode().unwrap();
        assert!(!*dc.0);
        dc.set_data_mode().unwrap();
        assert!(*dc.0);
    }
    rec.dc_is_data = false;
    let mut shared = SharedMockBus(&mut rec);
    shared.write_bytes(&[MIPI_DCS_CASET]).unwrap();
    assert_eq!(rec.ops, vec![SpiOp::Cmd(MIPI_DCS_CASET)]);
}

#[test]
fn ssd1306_page_sink_emits_exact_page_addresses_and_gddram_streams() {
    let spec = DisplaySpec::ssd1306_128x64();
    let mut sink = Ssd1306PageSink::new(MockI2c { writes: Vec::new() }, spec)
        .with_address(0x3D)
        .with_col_offset(2);
    sink.init_panel().expect("init ssd1306");
    assert_eq!(sink.bus().writes.len(), 1);
    assert_eq!(sink.bus().writes[0].0, 0x3D);
    assert_eq!(sink.bus().writes[0].1[0], SSD1306_CTRL_CMD);
    assert_eq!(*sink.bus().writes[0].1.last().unwrap(), 0xAF);
    sink.bus_mut().writes.clear();

    // 4x16 Mono1VerticalPage tile at (16, 8) -> pages 1 and 2, col = 18 (0x12)
    let tile = [0xAA, 0x55, 0xFF, 0x00, 0x0F, 0xF0, 0x33, 0xCC];
    sink.flush_tile(
        TileRect::new(16, 8, 4, 16),
        EmbeddedPixelFormat::Mono1VerticalPage,
        &tile,
    )
    .expect("flush ssd1306 tile");

    assert_eq!(
        sink.bus().writes,
        vec![
            (0x3D, vec![SSD1306_CTRL_CMD, 0xB1, 0x02, 0x11]),
            (0x3D, vec![SSD1306_CTRL_DATA, 0xAA, 0x55, 0xFF, 0x00]),
            (0x3D, vec![SSD1306_CTRL_CMD, 0xB2, 0x02, 0x11]),
            (0x3D, vec![SSD1306_CTRL_DATA, 0x0F, 0xF0, 0x33, 0xCC]),
        ]
    );

    // Misaligned Y must fail with OutOfBounds.
    assert_eq!(
        sink.flush_tile(
            TileRect::new(0, 3, 4, 8),
            EmbeddedPixelFormat::Mono1VerticalPage,
            &[0u8; 4],
        ),
        Err(DisplaySinkError::OutOfBounds)
    );
}

#[test]
fn cobs_crc32_bridge_loop_drives_mipi_sink_and_returns_frame_ack() {
    let spec = DisplaySpec::st7789_240x320();
    let mut sink = MipiDbiDisplaySink::new(MockSpi::new(), spec);
    let mut sm = BridgeStateMachine::new(spec);
    let mut acc = CobsFrameAccumulator::<10240>::new();
    let mut rx_raw = [0u8; 10240];
    let mut scratch = [0u8; 8192];
    let mut tx_raw = [0u8; 256];
    let mut tx_cobs = [0u8; 300];

    // 4x2 solid red tile compressed via O(1) RLE
    let raw_tile = [0xF8u8, 0x00].repeat(8);
    let mut rle_buf = [0u8; 64];
    let rle_len = encode_rle(&raw_tile, 2, &mut rle_buf).unwrap();

    let messages = [
        WireMessage::DirtyTile {
            frame_seq: 1,
            tile_index: 0,
            tile_count: 1,
            rect: TileRect::new(0, 0, 4, 2),
            pixel_format: EmbeddedPixelFormat::Rgb565Be,
            compression: TileCompression::Rle,
            payload: &rle_buf[..rle_len],
        },
        WireMessage::FrameCommit {
            frame_seq: 1,
            kernel_revision: 7,
            tile_count: 1,
        },
    ];

    let mut replies = Vec::new();
    let mut enc_raw = [0u8; 512];
    let mut enc_cobs = [0u8; 560];
    for msg in messages {
        let n = encode_cobs_packet(&msg, &mut enc_raw, &mut enc_cobs).unwrap();
        for &b in &enc_cobs[..n] {
            process_rx_byte(
                b,
                &mut acc,
                &mut rx_raw,
                &mut scratch,
                &mut tx_raw,
                &mut tx_cobs,
                &mut sm,
                &mut sink,
                |out| replies.push(out.to_vec()),
            );
        }
    }

    assert_eq!(replies.len(), 1);
    let mut dec_buf = [0u8; 256];
    let ack = decode_cobs_packet(&replies[0], &mut dec_buf).unwrap();
    assert_eq!(
        ack,
        WireMessage::FrameAck {
            frame_seq: 1,
            flush_us: 0,
            dropped_frames: 0,
        }
    );
    assert_eq!(
        sink.bus().ops,
        vec![
            SpiOp::Cmd(MIPI_DCS_CASET),
            SpiOp::Data(vec![0x00, 0x00, 0x00, 0x03]),
            SpiOp::Cmd(MIPI_DCS_RASET),
            SpiOp::Data(vec![0x00, 0x00, 0x00, 0x01]),
            SpiOp::Cmd(MIPI_DCS_RAMWR),
            SpiOp::Data(raw_tile),
        ]
    );
}

#[test]
fn button_debouncer_and_rotary_encoder_decode_hardware_inputs() {
    let mut btn = ButtonDebouncer::new(13, true, 20)
        .with_long_press_ms(500)
        .with_repeat_ms(100);
    // Short glitch (< 20 ms) is ignored.
    assert_eq!(btn.poll(false, 10), None);
    assert_eq!(btn.poll(true, 20), None);
    // Stable press after 20 ms.
    assert_eq!(btn.poll(false, 100), None);
    assert_eq!(
        btn.poll(false, 120),
        Some(WireInput::Button {
            code: 13,
            state: BUTTON_PRESSED,
            timestamp_ms: 120,
        })
    );
    // Long press at +500 ms and repeat at +600 ms.
    assert_eq!(
        btn.poll(false, 620),
        Some(WireInput::Button {
            code: 13,
            state: BUTTON_LONG_PRESS,
            timestamp_ms: 620,
        })
    );
    assert_eq!(
        btn.poll(false, 720),
        Some(WireInput::Button {
            code: 13,
            state: BUTTON_REPEAT,
            timestamp_ms: 720,
        })
    );
    // Release after 20 ms debounce.
    assert_eq!(btn.poll(true, 800), None);
    assert_eq!(
        btn.poll(true, 825),
        Some(WireInput::Button {
            code: 13,
            state: BUTTON_RELEASED,
            timestamp_ms: 825,
        })
    );

    // Quadrature rotary encoder: full 4-step CW detent (00 -> 10 -> 11 -> 01 -> 00) -> delta = +1
    let mut enc = RotaryEncoderDecoder::new(1, false, false, 4, true, 15);
    assert_eq!(enc.poll(true, false, true, 1), None);
    assert_eq!(enc.poll(true, true, true, 2), None);
    assert_eq!(enc.poll(false, true, true, 3), None);
    assert_eq!(
        enc.poll(false, false, true, 4),
        Some(WireInput::RotaryEncoder {
            id: 1,
            delta: 1,
            pressed: false,
            timestamp_ms: 4,
        })
    );
    // Reverse 4-step CCW detent (00 -> 01 -> 11 -> 10 -> 00) -> delta = -1
    assert_eq!(enc.poll(false, true, true, 5), None);
    assert_eq!(enc.poll(true, true, true, 6), None);
    assert_eq!(enc.poll(true, false, true, 7), None);
    assert_eq!(
        enc.poll(false, false, true, 8),
        Some(WireInput::RotaryEncoder {
            id: 1,
            delta: -1,
            pressed: false,
            timestamp_ms: 8,
        })
    );
}

#[test]
fn touch_panel_bridge_decodes_ft6336u_and_encodes_cobs_wire_input() {
    use ironside_render_embedded::pixel::EmbeddedRotation;
    use ironside_render_embedded::touch::{TouchCalibration, TouchPhase};

    let spec = DisplaySpec::st7789_240x320();
    let mut bridge = TouchPanelBridge::new(
        spec,
        TouchCalibration::identity(EmbeddedRotation::Deg0),
        2,
        0,
    );

    let mut regs = [0u8; 13];
    regs[0] = 0x01; // 1 active contact
    regs[1] = 0x00; // flag=0 (Press Down), x_hi=0
    regs[2] = 88;
    regs[3] = 0x00; // id=0, y_hi=0
    regs[4] = 144;
    regs[5] = 25;

    let mut inputs = [WireInput::Touch {
        contact_id: 0,
        x: 0,
        y: 0,
        phase: 0,
        timestamp_ms: 0,
    }; 2];
    let count = bridge.poll_ft6336u(&regs, 500, &mut inputs);
    assert_eq!(count, 1);
    assert_eq!(
        inputs[0],
        WireInput::Touch {
            contact_id: 0,
            x: 88,
            y: 144,
            phase: TouchPhase::Down.to_wire_byte(),
            timestamp_ms: 500,
        }
    );

    let mut tx_raw = [0u8; 128];
    let mut tx_cobs = [0u8; 160];
    let mut frames = Vec::new();
    send_hardware_input(inputs[0], &mut tx_raw, &mut tx_cobs, |b| {
        frames.push(b.to_vec())
    });
    assert_eq!(frames.len(), 1);
    let mut dec = [0u8; 128];
    assert_eq!(
        decode_cobs_packet(&frames[0], &mut dec).unwrap(),
        WireMessage::Input(inputs[0])
    );
}
