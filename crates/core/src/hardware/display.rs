//! Physical display target specifications aligned with MIPI DBI-2 / MIPI DCS v2.1 and
//! Solomon Systech SSD1306 addressing conventions (ADR-0044).

use serde::{Deserialize, Serialize};

/// Target pixel encoding format for embedded hardware displays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum PixelFormat {
    /// 16-bit RGB565 in Big-Endian wire order (MIPI DBI-2 SPI Option 1/3, e.g. ST7789 / ILI9341).
    #[default]
    Rgb565Be,
    /// 16-bit RGB565 in Little-Endian memory order (CPU/DMA parallel RGB framebuffers).
    Rgb565Le,
    /// 8-bit grayscale luminance (ITU-R BT.709-6 sRGB luma).
    Gray8,
    /// 1-bit monochrome packed horizontally, MSB first (leftmost pixel in bit 7).
    Mono1Msb,
    /// 1-bit monochrome packed in 8-pixel vertical pages (Solomon Systech SSD1306 OLED native layout).
    Mono1VerticalPage,
}

impl PixelFormat {
    /// Returns the wire format tag byte used by `PreviewEncoding::BinaryV1`.
    pub const fn to_wire_byte(self) -> u8 {
        match self {
            Self::Rgb565Be => 1,
            Self::Rgb565Le => 2,
            Self::Gray8 => 3,
            Self::Mono1Msb => 4,
            Self::Mono1VerticalPage => 5,
        }
    }

    /// Parses a wire format tag byte from `PreviewEncoding::BinaryV1`.
    pub const fn from_wire_byte(byte: u8) -> Option<Self> {
        match byte {
            1 => Some(Self::Rgb565Be),
            2 => Some(Self::Rgb565Le),
            3 => Some(Self::Gray8),
            4 => Some(Self::Mono1Msb),
            5 => Some(Self::Mono1VerticalPage),
            _ => None,
        }
    }

    /// Returns bits per pixel for this format.
    pub const fn bits_per_pixel(self) -> u8 {
        match self {
            Self::Rgb565Be | Self::Rgb565Le => 16,
            Self::Gray8 => 8,
            Self::Mono1Msb | Self::Mono1VerticalPage => 1,
        }
    }

    /// Computes the exact uncompressed byte size required to store a `width x height` tile.
    pub const fn tile_byte_len(self, width: u16, height: u16) -> usize {
        let w = width as usize;
        let h = height as usize;
        match self {
            Self::Rgb565Be | Self::Rgb565Le => w * h * 2,
            Self::Gray8 => w * h,
            Self::Mono1Msb => w.div_ceil(8) * h,
            Self::Mono1VerticalPage => w * h.div_ceil(8),
        }
    }

    /// Parses a short human/CLI format identifier (`rgb565`, `rgb565be`, `rgb565le`, `gray8`,
    /// `mono1`, `mono1-ssd1306`).
    pub fn parse_cli(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "rgb565" | "rgb565be" | "rgb565_be" => Some(Self::Rgb565Be),
            "rgb565le" | "rgb565_le" => Some(Self::Rgb565Le),
            "gray8" | "l8" => Some(Self::Gray8),
            "mono1" | "mono1_msb" | "mono1msb" => Some(Self::Mono1Msb),
            "mono1_vertical_page" | "mono1-ssd1306" | "ssd1306" => Some(Self::Mono1VerticalPage),
            _ => None,
        }
    }
}

/// Clockwise panel orientation aligned with MIPI DCS `MADCTL` (0x36) rotation modes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum DisplayRotation {
    #[default]
    Deg0,
    Deg90,
    Deg180,
    Deg270,
}

impl DisplayRotation {
    pub const fn to_wire_byte(self) -> u8 {
        match self {
            Self::Deg0 => 0,
            Self::Deg90 => 1,
            Self::Deg180 => 2,
            Self::Deg270 => 3,
        }
    }

    pub const fn from_wire_byte(byte: u8) -> Option<Self> {
        match byte {
            0 => Some(Self::Deg0),
            1 => Some(Self::Deg90),
            2 => Some(Self::Deg180),
            3 => Some(Self::Deg270),
            _ => None,
        }
    }
}

/// Physical display geometry, pixel format, and MCU buffer constraints negotiated during
/// **Live Preview** and standalone **Embedded Renderer** initialization (ADR-0044).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct DisplayTarget {
    /// Physical pixel width in logical upright orientation (1..=4096).
    pub width: u16,
    /// Physical pixel height in logical upright orientation (1..=4096).
    pub height: u16,
    /// Target wire/panel pixel format.
    pub pixel_format: PixelFormat,
    /// Panel rotation applied at scanout.
    #[serde(default)]
    pub rotation: DisplayRotation,
    /// Maximum payload size (bytes) accepted in a single dirty-tile transfer chunk.
    pub max_tile_bytes: u32,
    /// Whether the panel controller supports partial rectangular window updates (e.g. MIPI DCS CASET/RASET).
    #[serde(default = "default_true")]
    pub supports_partial_flush: bool,
    /// Whether the bridge firmware supports O(1)-memory pixel RLE decompression.
    #[serde(default = "default_true")]
    pub supports_rle: bool,
    /// Target refresh cadence in Hz (advisory pacing hint for the host relay).
    #[serde(default = "default_refresh_hz")]
    pub refresh_hz: u16,
}

const fn default_true() -> bool {
    true
}

const fn default_refresh_hz() -> u16 {
    30
}

impl DisplayTarget {
    /// Preset for ST7789 240x320 SPI TFT (MIPI DBI-2 RGB565 Big-Endian, 8 KiB DMA tile chunk).
    pub const fn st7789_240x320() -> Self {
        Self {
            width: 240,
            height: 320,
            pixel_format: PixelFormat::Rgb565Be,
            rotation: DisplayRotation::Deg0,
            max_tile_bytes: 8 * 1024,
            supports_partial_flush: true,
            supports_rle: true,
            refresh_hz: 30,
        }
    }

    /// Preset for ST7789 240x240 square SPI TFT (RGB565 Big-Endian).
    pub const fn st7789_240x240() -> Self {
        Self {
            width: 240,
            height: 240,
            pixel_format: PixelFormat::Rgb565Be,
            rotation: DisplayRotation::Deg0,
            max_tile_bytes: 8 * 1024,
            supports_partial_flush: true,
            supports_rle: true,
            refresh_hz: 30,
        }
    }

    /// Preset for ILI9341 320x240 landscape SPI TFT (RGB565 Big-Endian).
    pub const fn ili9341_320x240() -> Self {
        Self {
            width: 320,
            height: 240,
            pixel_format: PixelFormat::Rgb565Be,
            rotation: DisplayRotation::Deg0,
            max_tile_bytes: 8 * 1024,
            supports_partial_flush: true,
            supports_rle: true,
            refresh_hz: 30,
        }
    }

    /// Preset for Solomon Systech SSD1306 128x64 monochrome OLED (1-bit vertical page layout).
    pub const fn ssd1306_128x64() -> Self {
        Self {
            width: 128,
            height: 64,
            pixel_format: PixelFormat::Mono1VerticalPage,
            rotation: DisplayRotation::Deg0,
            max_tile_bytes: 1024,
            supports_partial_flush: true,
            supports_rle: true,
            refresh_hz: 20,
        }
    }

    /// Validates display dimensions and buffer constraints.
    pub fn validate(&self) -> Result<(), String> {
        if self.width == 0 || self.height == 0 {
            return Err("DisplayTarget width and height must be non-zero".to_string());
        }
        if self.width > 4096 || self.height > 4096 {
            return Err("DisplayTarget dimensions exceed 4096px safety limit".to_string());
        }
        if self.max_tile_bytes < 64 {
            return Err("DisplayTarget max_tile_bytes must be at least 64 bytes".to_string());
        }
        if self.refresh_hz == 0 {
            return Err("DisplayTarget refresh_hz must be non-zero".to_string());
        }
        Ok(())
    }

    /// Uncompressed full-frame byte size for this display.
    pub const fn full_frame_bytes(&self) -> usize {
        self.pixel_format.tile_byte_len(self.width, self.height)
    }

    /// Parses CLI spec `<width>x<height>:<format>` (e.g. `240x320:rgb565` or `128x64:ssd1306`)
    /// or named preset (`st7789`, `st7789-240x240`, `ili9341`, `ssd1306`).
    pub fn parse_cli(spec: &str) -> Result<Self, String> {
        let trimmed = spec.trim();
        match trimmed.to_ascii_lowercase().as_str() {
            "st7789" | "st7789-rgb565" | "st7789-240x320" => return Ok(Self::st7789_240x320()),
            "st7789-240x240" => return Ok(Self::st7789_240x240()),
            "ili9341" | "ili9341-rgb565" | "ili9341-320x240" => return Ok(Self::ili9341_320x240()),
            "ssd1306" | "ssd1306-mono1" | "ssd1306-128x64" => return Ok(Self::ssd1306_128x64()),
            _ => {}
        }

        let (dims, fmt_str) = trimmed.split_once(':').ok_or_else(|| {
            format!("display spec `{spec}` must be `<W>x<H>:<format>` or a preset")
        })?;
        let (w_str, h_str) = dims
            .split_once('x')
            .or_else(|| dims.split_once('X'))
            .ok_or_else(|| format!("display dimensions `{dims}` must be `<W>x<H>`"))?;
        let width: u16 = w_str
            .parse()
            .map_err(|_| format!("invalid display width `{w_str}`"))?;
        let height: u16 = h_str
            .parse()
            .map_err(|_| format!("invalid display height `{h_str}`"))?;
        let pixel_format = PixelFormat::parse_cli(fmt_str)
            .ok_or_else(|| format!("unsupported display pixel format `{fmt_str}`"))?;
        let max_tile_bytes = match pixel_format {
            PixelFormat::Mono1Msb | PixelFormat::Mono1VerticalPage => 1024,
            PixelFormat::Gray8 => 4 * 1024,
            PixelFormat::Rgb565Be | PixelFormat::Rgb565Le => 8 * 1024,
        };
        let target = Self {
            width,
            height,
            pixel_format,
            rotation: DisplayRotation::Deg0,
            max_tile_bytes,
            supports_partial_flush: true,
            supports_rle: true,
            refresh_hz: 30,
        };
        target.validate()?;
        Ok(target)
    }
}

impl Default for DisplayTarget {
    fn default() -> Self {
        Self::st7789_240x320()
    }
}
