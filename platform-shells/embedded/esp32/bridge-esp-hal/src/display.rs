//! `#![no_std]` MIPI DBI-2 (ST7789 / ILI9341 RGB565Be) and SSD1306 (I2C Mono1VerticalPage)
//! hardware display adapters implementing [`EmbeddedDisplaySink`].

use ironside_render_embedded::pixel::{
    DisplaySpec, EmbeddedPixelFormat, EmbeddedRotation, TileRect,
};
use ironside_render_embedded::sink::{DisplaySinkError, EmbeddedDisplaySink};

// MIPI DCS v2.1 command opcodes.
pub const MIPI_DCS_SWRESET: u8 = 0x01;
pub const MIPI_DCS_SLPOUT: u8 = 0x11;
pub const MIPI_DCS_INVOFF: u8 = 0x20;
pub const MIPI_DCS_INVON: u8 = 0x21;
pub const MIPI_DCS_DISPON: u8 = 0x29;
pub const MIPI_DCS_CASET: u8 = 0x2A;
pub const MIPI_DCS_RASET: u8 = 0x2B;
pub const MIPI_DCS_RAMWR: u8 = 0x2C;
pub const MIPI_DCS_MADCTL: u8 = 0x36;
pub const MIPI_DCS_COLMOD: u8 = 0x3A;

// SSD1306 I2C control bytes (Co=0).
pub const SSD1306_CTRL_CMD: u8 = 0x00;
pub const SSD1306_CTRL_DATA: u8 = 0x40;
pub const SSD1306_DEFAULT_ADDR: u8 = 0x3C;

/// Minimal `#![no_std]` SPI write bus seam mapping 1:1 onto `embedded_hal::spi::SpiDevice`.
pub trait SpiWriteBus {
    fn write_bytes(&mut self, bytes: &[u8]) -> Result<(), DisplaySinkError>;
}

/// Minimal `#![no_std]` GPIO Data/Command (D/C) pin seam mapping 1:1 onto `embedded_hal::digital::OutputPin`.
pub trait DcPin {
    fn set_command_mode(&mut self) -> Result<(), DisplaySinkError>;
    fn set_data_mode(&mut self) -> Result<(), DisplaySinkError>;
}

/// MIPI DBI-2 command/data transport interface (implemented by [`SpiDcMipiBus`] or `mipidsi`).
pub trait MipiDbiBus {
    fn write_command(&mut self, cmd: u8, params: &[u8]) -> Result<(), DisplaySinkError>;
    fn write_data(&mut self, data: &[u8]) -> Result<(), DisplaySinkError>;
}

/// Combines any SPI bus and D/C GPIO output pin into a real MIPI DBI-2 4-wire SPI transport.
pub struct SpiDcMipiBus<SPI, DC> {
    pub spi: SPI,
    pub dc: DC,
}

impl<SPI, DC> SpiDcMipiBus<SPI, DC> {
    pub const fn new(spi: SPI, dc: DC) -> Self {
        Self { spi, dc }
    }
}

impl<SPI: SpiWriteBus, DC: DcPin> MipiDbiBus for SpiDcMipiBus<SPI, DC> {
    fn write_command(&mut self, cmd: u8, params: &[u8]) -> Result<(), DisplaySinkError> {
        self.dc.set_command_mode()?;
        self.spi.write_bytes(&[cmd])?;
        if !params.is_empty() {
            self.dc.set_data_mode()?;
            self.spi.write_bytes(params)?;
        }
        Ok(())
    }

    fn write_data(&mut self, data: &[u8]) -> Result<(), DisplaySinkError> {
        if data.is_empty() {
            return Ok(());
        }
        self.dc.set_data_mode()?;
        self.spi.write_bytes(data)
    }
}

/// Real `#![no_std]` MIPI DBI-2 display sink for ST7789 / ILI9341 RGB565 panels.
///
/// Issues exact MIPI DCS `CASET (0x2A)`, `RASET (0x2B)`, and `RAMWR (0x2C)` rectangular window
/// updates and streams pixel bytes in bounded DMA-friendly SPI chunks.
pub struct MipiDbiDisplaySink<B> {
    bus: B,
    spec: DisplaySpec,
    x_offset: u16,
    y_offset: u16,
    invert_colors: bool,
    max_chunk_bytes: usize,
    rebuilding: bool,
}

impl<B: MipiDbiBus> MipiDbiDisplaySink<B> {
    pub const fn new(bus: B, spec: DisplaySpec) -> Self {
        Self {
            bus,
            spec,
            x_offset: 0,
            y_offset: 0,
            invert_colors: true,
            max_chunk_bytes: 4096,
            rebuilding: false,
        }
    }

    pub const fn with_offsets(mut self, x_offset: u16, y_offset: u16) -> Self {
        self.x_offset = x_offset;
        self.y_offset = y_offset;
        self
    }

    pub const fn with_invert_colors(mut self, invert: bool) -> Self {
        self.invert_colors = invert;
        self
    }

    pub const fn with_max_chunk_bytes(mut self, bytes: usize) -> Self {
        self.max_chunk_bytes = if bytes < 2 { 2 } else { bytes };
        self
    }

    pub fn bus(&self) -> &B {
        &self.bus
    }

    pub fn bus_mut(&mut self) -> &mut B {
        &mut self.bus
    }

    pub const fn is_rebuilding(&self) -> bool {
        self.rebuilding
    }

    /// Initializes an ST7789 / ILI9341 panel into 16-bit RGB565 mode (`COLMOD = 0x55`) with the
    /// configured rotation (`MADCTL`) and display inversion state.
    pub fn init_panel(&mut self) -> Result<(), DisplaySinkError> {
        self.bus.write_command(MIPI_DCS_SWRESET, &[])?;
        self.bus.write_command(MIPI_DCS_SLPOUT, &[])?;
        self.bus.write_command(MIPI_DCS_COLMOD, &[0x55])?;
        let madctl = match self.spec.rotation {
            EmbeddedRotation::Deg0 => 0x00,
            EmbeddedRotation::Deg90 => 0x60,
            EmbeddedRotation::Deg180 => 0xC0,
            EmbeddedRotation::Deg270 => 0xA0,
        };
        self.bus.write_command(MIPI_DCS_MADCTL, &[madctl])?;
        self.bus.write_command(
            if self.invert_colors {
                MIPI_DCS_INVON
            } else {
                MIPI_DCS_INVOFF
            },
            &[],
        )?;
        self.bus.write_command(MIPI_DCS_DISPON, &[])?;
        Ok(())
    }
}

impl<B: MipiDbiBus> EmbeddedDisplaySink for MipiDbiDisplaySink<B> {
    fn display_spec(&self) -> DisplaySpec {
        self.spec
    }

    fn flush_tile(
        &mut self,
        rect: TileRect,
        pixel_format: EmbeddedPixelFormat,
        raw_pixels: &[u8],
    ) -> Result<(), DisplaySinkError> {
        if pixel_format != self.spec.pixel_format {
            return Err(DisplaySinkError::FormatMismatch);
        }
        if !rect.within(self.spec.width, self.spec.height) {
            return Err(DisplaySinkError::OutOfBounds);
        }
        let expected = pixel_format.tile_byte_len(rect.width, rect.height);
        if raw_pixels.len() != expected {
            return Err(DisplaySinkError::BufferLengthMismatch);
        }

        let x0 = rect.x.saturating_add(self.x_offset);
        let x1 = x0.saturating_add(rect.width.saturating_sub(1));
        let y0 = rect.y.saturating_add(self.y_offset);
        let y1 = y0.saturating_add(rect.height.saturating_sub(1));

        let caset = [
            (x0 >> 8) as u8,
            (x0 & 0xFF) as u8,
            (x1 >> 8) as u8,
            (x1 & 0xFF) as u8,
        ];
        let raset = [
            (y0 >> 8) as u8,
            (y0 & 0xFF) as u8,
            (y1 >> 8) as u8,
            (y1 & 0xFF) as u8,
        ];

        self.bus.write_command(MIPI_DCS_CASET, &caset)?;
        self.bus.write_command(MIPI_DCS_RASET, &raset)?;
        self.bus.write_command(MIPI_DCS_RAMWR, &[])?;

        let chunk_size = self.max_chunk_bytes.max(2);
        for chunk in raw_pixels.chunks(chunk_size) {
            self.bus.write_data(chunk)?;
        }
        Ok(())
    }

    fn set_rebuilding(&mut self, active: bool) {
        self.rebuilding = active;
    }
}

/// Minimal `#![no_std]` I2C write seam mapping 1:1 onto `embedded_hal::i2c::I2c`.
pub trait I2cDisplayBus {
    fn write_i2c(&mut self, address: u8, bytes: &[u8]) -> Result<(), DisplaySinkError>;
}

/// Real `#![no_std]` Solomon Systech SSD1306 128x64 I2C vertical-page display sink.
///
/// Addresses each 8-pixel page via `0xB0 | page`, low column nibble `0x00 | (col & 0x0F)`,
/// high column nibble `0x10 | (col >> 4)` and streams GDDRAM payloads with control byte `0x40`
/// using a fixed stack buffer (zero heap allocation).
pub struct Ssd1306PageSink<B> {
    bus: B,
    spec: DisplaySpec,
    address: u8,
    col_offset: u8,
    rebuilding: bool,
}

impl<B: I2cDisplayBus> Ssd1306PageSink<B> {
    pub const fn new(bus: B, spec: DisplaySpec) -> Self {
        Self {
            bus,
            spec,
            address: SSD1306_DEFAULT_ADDR,
            col_offset: 0,
            rebuilding: false,
        }
    }

    pub const fn with_address(mut self, address: u8) -> Self {
        self.address = address;
        self
    }

    pub const fn with_col_offset(mut self, col_offset: u8) -> Self {
        self.col_offset = col_offset;
        self
    }

    pub fn bus(&self) -> &B {
        &self.bus
    }

    pub fn bus_mut(&mut self) -> &mut B {
        &mut self.bus
    }

    pub const fn is_rebuilding(&self) -> bool {
        self.rebuilding
    }

    /// Initializes a 128x64 SSD1306 OLED panel in Page Addressing Mode (`0x20, 0x02`).
    pub fn init_panel(&mut self) -> Result<(), DisplaySinkError> {
        const INIT_SEQ: [u8; 26] = [
            SSD1306_CTRL_CMD,
            0xAE, // Display OFF
            0xD5,
            0x80, // Clock divide ratio
            0xA8,
            0x3F, // Multiplex 1/64
            0xD3,
            0x00, // Display offset 0
            0x40, // Start line 0
            0x8D,
            0x14, // Enable charge pump
            0x20,
            0x02, // Page addressing mode
            0xA1, // Segment remap
            0xC8, // COM scan direction remapped
            0xDA,
            0x12, // COM pins hardware config
            0x81,
            0xCF, // Contrast
            0xD9,
            0xF1, // Pre-charge period
            0xDB,
            0x40, // VCOMH deselect
            0xA4, // Resume RAM display
            0xA6, // Normal (non-inverted) display
            0xAF, // Display ON
        ];
        self.bus.write_i2c(self.address, &INIT_SEQ)
    }
}

impl<B: I2cDisplayBus> EmbeddedDisplaySink for Ssd1306PageSink<B> {
    fn display_spec(&self) -> DisplaySpec {
        self.spec
    }

    fn flush_tile(
        &mut self,
        rect: TileRect,
        pixel_format: EmbeddedPixelFormat,
        raw_pixels: &[u8],
    ) -> Result<(), DisplaySinkError> {
        if pixel_format != EmbeddedPixelFormat::Mono1VerticalPage
            || pixel_format != self.spec.pixel_format
        {
            return Err(DisplaySinkError::FormatMismatch);
        }
        if !rect.within(self.spec.width, self.spec.height) || (rect.y & 7) != 0 {
            return Err(DisplaySinkError::OutOfBounds);
        }
        let expected = pixel_format.tile_byte_len(rect.width, rect.height);
        if raw_pixels.len() != expected {
            return Err(DisplaySinkError::BufferLengthMismatch);
        }

        let start_page = (rect.y / 8) as u8;
        let page_count = rect.height.div_ceil(8) as usize;
        let width = rect.width as usize;
        let col = (rect.x as u8).saturating_add(self.col_offset);

        let mut pkt = [0u8; 33];
        pkt[0] = SSD1306_CTRL_DATA;

        for p in 0..page_count {
            let page_id = start_page.saturating_add(p as u8);
            let addr_cmd = [
                SSD1306_CTRL_CMD,
                0xB0 | (page_id & 0x07),
                col & 0x0F,
                0x10 | ((col >> 4) & 0x0F),
            ];
            self.bus.write_i2c(self.address, &addr_cmd)?;

            let page_slice = &raw_pixels[p * width..(p + 1) * width];
            for chunk in page_slice.chunks(32) {
                pkt[1..1 + chunk.len()].copy_from_slice(chunk);
                self.bus.write_i2c(self.address, &pkt[..1 + chunk.len()])?;
            }
        }
        Ok(())
    }

    fn set_rebuilding(&mut self, active: bool) {
        self.rebuilding = active;
    }
}
