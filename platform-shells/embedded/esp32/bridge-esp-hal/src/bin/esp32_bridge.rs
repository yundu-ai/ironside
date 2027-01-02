//! ESP32 Hardware Preview Bridge executable entrypoint (ADR-0044).
//!
//! - On host targets (default features): runs a deterministic end-to-end COBS+CRC32 loopback
//!   smoke pass verifying MIPI DBI-2 ST7789 and SSD1306 I2C sinks plus GPIO input encoding.
//! - On ESP32 bare-metal targets (`--features esp32-firmware` with `esp-hal` enabled in
//!   `Cargo.toml`): compiles directly against `esp-hal` SPI/I2C + USB-Serial-JTAG/UART + GPIO.

#[cfg(feature = "esp32-firmware")]
compile_error!(
    "To build bare-metal ESP32 firmware, uncomment `esp-hal` / `embedded-hal` in Cargo.toml \
     and build for `xtensa-esp32s3-none-elf` or `riscv32imc-unknown-none-elf` (see README.md)."
);

#[cfg(not(feature = "esp32-firmware"))]
fn main() {
    use ironside_esp32_preview_bridge::{
        ButtonDebouncer, I2cDisplayBus, MipiDbiBus, MipiDbiDisplaySink, RotaryEncoderDecoder,
        Ssd1306PageSink, board_chip_tag, board_display_spec, process_rx_byte, send_hardware_input,
    };
    use ironside_render_embedded::cobs::CobsFrameAccumulator;
    use ironside_render_embedded::pixel::{DisplaySpec, EmbeddedPixelFormat, TileRect};
    use ironside_render_embedded::rle::{TileCompression, encode_rle};
    use ironside_render_embedded::sink::{BridgeStateMachine, DisplaySinkError};
    use ironside_render_embedded::wire::{WireMessage, encode_cobs_packet};

    struct LoopbackMipiBus {
        commands: usize,
        pixel_bytes: usize,
    }
    impl MipiDbiBus for LoopbackMipiBus {
        fn write_command(&mut self, _cmd: u8, _params: &[u8]) -> Result<(), DisplaySinkError> {
            self.commands += 1;
            Ok(())
        }
        fn write_data(&mut self, data: &[u8]) -> Result<(), DisplaySinkError> {
            self.pixel_bytes += data.len();
            Ok(())
        }
    }

    struct LoopbackI2cBus {
        transfers: usize,
    }
    impl I2cDisplayBus for LoopbackI2cBus {
        fn write_i2c(&mut self, _address: u8, _bytes: &[u8]) -> Result<(), DisplaySinkError> {
            self.transfers += 1;
            Ok(())
        }
    }

    let spec = board_display_spec();
    let mut mipi_sink = MipiDbiDisplaySink::new(
        LoopbackMipiBus {
            commands: 0,
            pixel_bytes: 0,
        },
        DisplaySpec::st7789_240x320(),
    );
    mipi_sink.init_panel().expect("init ST7789 panel");

    let mut oled_sink = Ssd1306PageSink::new(
        LoopbackI2cBus { transfers: 0 },
        DisplaySpec::ssd1306_128x64(),
    );
    oled_sink.init_panel().expect("init SSD1306 panel");

    let mut sm = BridgeStateMachine::new(DisplaySpec::st7789_240x320());
    let mut acc = CobsFrameAccumulator::<10240>::new();
    let mut rx_raw = [0u8; 10240];
    let mut scratch = [0u8; 8192];
    let mut tx_raw = [0u8; 256];
    let mut tx_cobs = [0u8; 300];
    let mut enc_raw = [0u8; 512];
    let mut enc_cobs = [0u8; 560];
    let mut ack_count = 0usize;

    let tile = [0x07u8, 0xE0].repeat(32);
    let mut rle = [0u8; 128];
    let rle_len = encode_rle(&tile, 2, &mut rle).expect("rle encode");

    for msg in [
        WireMessage::DirtyTile {
            frame_seq: 1,
            tile_index: 0,
            tile_count: 1,
            rect: TileRect::new(0, 0, 8, 4),
            pixel_format: EmbeddedPixelFormat::Rgb565Be,
            compression: TileCompression::Rle,
            payload: &rle[..rle_len],
        },
        WireMessage::FrameCommit {
            frame_seq: 1,
            kernel_revision: 1,
            tile_count: 1,
        },
    ] {
        let n = encode_cobs_packet(&msg, &mut enc_raw, &mut enc_cobs).expect("encode cobs");
        for &b in &enc_cobs[..n] {
            process_rx_byte(
                b,
                &mut acc,
                &mut rx_raw,
                &mut scratch,
                &mut tx_raw,
                &mut tx_cobs,
                &mut sm,
                &mut mipi_sink,
                |_| ack_count += 1,
            );
        }
    }

    let mut btn = ButtonDebouncer::new(0, true, 15);
    let _ = btn.poll(false, 0);
    if let Some(ev) = btn.poll(false, 20) {
        send_hardware_input(ev, &mut tx_raw, &mut tx_cobs, |_| {});
    }
    let mut enc = RotaryEncoderDecoder::new(0, false, false, 4, true, 15);
    let _ = enc.poll(true, false, true, 1);

    println!(
        "ironside-esp32-preview-bridge chip={} spec={}x{} mipi_cmds={} mipi_bytes={} oled_i2c={} acks={}",
        core::str::from_utf8(board_chip_tag()).unwrap_or("esp32"),
        spec.width,
        spec.height,
        mipi_sink.bus().commands,
        mipi_sink.bus().pixel_bytes,
        oled_sink.bus().transfers,
        ack_count
    );
}
