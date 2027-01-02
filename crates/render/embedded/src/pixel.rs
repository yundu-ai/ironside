//! Embedded display specifications and pixel encoders aligned with MIPI DBI-2 / MIPI DCS v2.1,
//! Solomon Systech SSD1306 vertical page layout, and IEC 61966-2-1:1999/COR1:2014 / ITU-R BT.709-6 luminance.

/// Target pixel encoding format for embedded hardware displays.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum EmbeddedPixelFormat {
    /// 16-bit RGB565 Big-Endian wire order (MIPI DBI-2 SPI Option 1/3, ST7789 / ILI9341).
    Rgb565Be = 1,
    /// 16-bit RGB565 Little-Endian memory order (parallel RGB / native CPU DMA).
    Rgb565Le = 2,
    /// 8-bit grayscale luminance (ITU-R BT.709-6).
    Gray8 = 3,
    /// 1-bit monochrome horizontal row-major MSB first (leftmost pixel in bit 7).
    Mono1Msb = 4,
    /// 1-bit monochrome vertical 8-pixel page layout (Solomon Systech SSD1306 native RAM).
    Mono1VerticalPage = 5,
}

impl EmbeddedPixelFormat {
    pub const fn to_wire_byte(self) -> u8 {
        self as u8
    }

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

    /// Bytes per RLE coding unit (`2` for RGB565, `1` for Gray8/Mono1).
    pub const fn rle_unit_bytes(self) -> usize {
        match self {
            Self::Rgb565Be | Self::Rgb565Le => 2,
            Self::Gray8 | Self::Mono1Msb | Self::Mono1VerticalPage => 1,
        }
    }

    /// Exact uncompressed byte count required for a `width x height` rectangular tile.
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
}

/// Clockwise display orientation aligned with MIPI DCS `MADCTL` (0x36).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
#[repr(u8)]
pub enum EmbeddedRotation {
    #[default]
    Deg0 = 0,
    Deg90 = 1,
    Deg180 = 2,
    Deg270 = 3,
}

impl EmbeddedRotation {
    pub const fn to_wire_byte(self) -> u8 {
        self as u8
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

/// Rectangular update window aligned with MIPI DCS `CASET` (0x2A) / `RASET` (0x2B).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TileRect {
    pub x: u16,
    pub y: u16,
    pub width: u16,
    pub height: u16,
}

impl TileRect {
    pub const fn new(x: u16, y: u16, width: u16, height: u16) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub const fn is_empty(self) -> bool {
        self.width == 0 || self.height == 0
    }

    pub const fn within(self, display_width: u16, display_height: u16) -> bool {
        let right = (self.x as u32) + (self.width as u32);
        let bottom = (self.y as u32) + (self.height as u32);
        !self.is_empty() && right <= (display_width as u32) && bottom <= (display_height as u32)
    }
}

/// Compact `#![no_std]` display descriptor mirroring `ironside_core::hardware::DisplayTarget`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct DisplaySpec {
    pub width: u16,
    pub height: u16,
    pub pixel_format: EmbeddedPixelFormat,
    pub rotation: EmbeddedRotation,
    pub max_tile_bytes: u32,
    pub supports_partial_flush: bool,
    pub supports_rle: bool,
    pub refresh_hz: u16,
}

impl DisplaySpec {
    pub const fn st7789_240x320() -> Self {
        Self {
            width: 240,
            height: 320,
            pixel_format: EmbeddedPixelFormat::Rgb565Be,
            rotation: EmbeddedRotation::Deg0,
            max_tile_bytes: 8 * 1024,
            supports_partial_flush: true,
            supports_rle: true,
            refresh_hz: 30,
        }
    }

    pub const fn ssd1306_128x64() -> Self {
        Self {
            width: 128,
            height: 64,
            pixel_format: EmbeddedPixelFormat::Mono1VerticalPage,
            rotation: EmbeddedRotation::Deg0,
            max_tile_bytes: 1024,
            supports_partial_flush: true,
            supports_rle: true,
            refresh_hz: 20,
        }
    }

    pub const fn full_rect(self) -> TileRect {
        TileRect::new(0, 0, self.width, self.height)
    }
}

/// Converts 8-bit sRGB channels to packed 16-bit RGB565 value (`RRRRR_GGGGGG_BBBBB`).
#[inline]
pub const fn rgb8_to_rgb565(r: u8, g: u8, b: u8) -> u16 {
    (((r as u16) & 0xF8) << 8) | (((g as u16) & 0xFC) << 3) | ((b as u16) >> 3)
}

/// Unpacks a 16-bit RGB565 value back to 8-bit sRGB `(r, g, b)` with MSB bit replication.
#[inline]
pub const fn rgb565_to_rgb8(px: u16) -> (u8, u8, u8) {
    let r5 = ((px >> 11) & 0x1F) as u8;
    let g6 = ((px >> 5) & 0x3F) as u8;
    let b5 = (px & 0x1F) as u8;
    (
        (r5 << 3) | (r5 >> 2),
        (g6 << 2) | (g6 >> 4),
        (b5 << 3) | (b5 >> 2),
    )
}

/// Computes ITU-R BT.709-6 integer luma approximation (`0.2126 R + 0.7152 G + 0.0722 B`).
#[inline]
pub const fn rgb8_to_luma_bt709(r: u8, g: u8, b: u8) -> u8 {
    // Fixed-point 16-bit weights summing to 65536: 13933 + 46871 + 4732 = 65536.
    let y = 13_933u32 * (r as u32) + 46_871u32 * (g as u32) + 4_732u32 * (b as u32);
    ((y + 32_768) >> 16) as u8
}

/// Encodes a sub-rectangle `rect` from a straight RGBA8 source framebuffer (`src_width` pixels
/// wide) into `dst` using `format`. Returns bytes written or `None` if bounds/buffer are invalid.
pub fn encode_rgba8_tile(
    src_rgba: &[u8],
    src_width: u16,
    src_height: u16,
    rect: TileRect,
    format: EmbeddedPixelFormat,
    dst: &mut [u8],
) -> Option<usize> {
    if !rect.within(src_width, src_height) {
        return None;
    }
    let expected_src = (src_width as usize) * (src_height as usize) * 4;
    if src_rgba.len() < expected_src {
        return None;
    }
    let needed = format.tile_byte_len(rect.width, rect.height);
    if dst.len() < needed {
        return None;
    }

    let stride = (src_width as usize) * 4;
    match format {
        EmbeddedPixelFormat::Rgb565Be | EmbeddedPixelFormat::Rgb565Le => {
            let big_endian = matches!(format, EmbeddedPixelFormat::Rgb565Be);
            let mut out = 0usize;
            for row in 0..rect.height as usize {
                let row_off = (rect.y as usize + row) * stride + (rect.x as usize) * 4;
                for col in 0..rect.width as usize {
                    let off = row_off + col * 4;
                    let px = rgb8_to_rgb565(src_rgba[off], src_rgba[off + 1], src_rgba[off + 2]);
                    let bytes = if big_endian {
                        px.to_be_bytes()
                    } else {
                        px.to_le_bytes()
                    };
                    dst[out] = bytes[0];
                    dst[out + 1] = bytes[1];
                    out += 2;
                }
            }
            Some(out)
        }
        EmbeddedPixelFormat::Gray8 => {
            let mut out = 0usize;
            for row in 0..rect.height as usize {
                let row_off = (rect.y as usize + row) * stride + (rect.x as usize) * 4;
                for col in 0..rect.width as usize {
                    let off = row_off + col * 4;
                    dst[out] =
                        rgb8_to_luma_bt709(src_rgba[off], src_rgba[off + 1], src_rgba[off + 2]);
                    out += 1;
                }
            }
            Some(out)
        }
        EmbeddedPixelFormat::Mono1Msb => {
            let row_bytes = (rect.width as usize).div_ceil(8);
            dst[..needed].fill(0);
            for row in 0..rect.height as usize {
                let row_off = (rect.y as usize + row) * stride + (rect.x as usize) * 4;
                for col in 0..rect.width as usize {
                    let off = row_off + col * 4;
                    let luma =
                        rgb8_to_luma_bt709(src_rgba[off], src_rgba[off + 1], src_rgba[off + 2]);
                    if luma >= 128 {
                        dst[row * row_bytes + (col / 8)] |= 1 << (7 - (col % 8));
                    }
                }
            }
            Some(needed)
        }
        EmbeddedPixelFormat::Mono1VerticalPage => {
            let pages = (rect.height as usize).div_ceil(8);
            let w = rect.width as usize;
            dst[..needed].fill(0);
            for page in 0..pages {
                for col in 0..w {
                    let mut byte = 0u8;
                    for bit in 0..8usize {
                        let row = page * 8 + bit;
                        if row >= rect.height as usize {
                            break;
                        }
                        let off = (rect.y as usize + row) * stride + (rect.x as usize + col) * 4;
                        let luma =
                            rgb8_to_luma_bt709(src_rgba[off], src_rgba[off + 1], src_rgba[off + 2]);
                        if luma >= 128 {
                            byte |= 1 << bit;
                        }
                    }
                    dst[page * w + col] = byte;
                }
            }
            Some(needed)
        }
    }
}

/// Blits an encoded tile payload directly into a straight RGBA8 framebuffer (used by virtual
/// hardware simulators and pixel-level roundtrip verification).
pub fn blit_tile_to_rgba8(
    tile_bytes: &[u8],
    rect: TileRect,
    format: EmbeddedPixelFormat,
    dst_rgba: &mut [u8],
    dst_width: u16,
    dst_height: u16,
) -> bool {
    if !rect.within(dst_width, dst_height) {
        return false;
    }
    let expected_tile = format.tile_byte_len(rect.width, rect.height);
    if tile_bytes.len() < expected_tile {
        return false;
    }
    let expected_dst = (dst_width as usize) * (dst_height as usize) * 4;
    if dst_rgba.len() < expected_dst {
        return false;
    }
    let stride = (dst_width as usize) * 4;
    match format {
        EmbeddedPixelFormat::Rgb565Be | EmbeddedPixelFormat::Rgb565Le => {
            let big_endian = matches!(format, EmbeddedPixelFormat::Rgb565Be);
            let mut idx = 0usize;
            for row in 0..rect.height as usize {
                let row_off = (rect.y as usize + row) * stride + (rect.x as usize) * 4;
                for col in 0..rect.width as usize {
                    let px = if big_endian {
                        u16::from_be_bytes([tile_bytes[idx], tile_bytes[idx + 1]])
                    } else {
                        u16::from_le_bytes([tile_bytes[idx], tile_bytes[idx + 1]])
                    };
                    idx += 2;
                    let (r, g, b) = rgb565_to_rgb8(px);
                    let off = row_off + col * 4;
                    dst_rgba[off] = r;
                    dst_rgba[off + 1] = g;
                    dst_rgba[off + 2] = b;
                    dst_rgba[off + 3] = 255;
                }
            }
        }
        EmbeddedPixelFormat::Gray8 => {
            let mut idx = 0usize;
            for row in 0..rect.height as usize {
                let row_off = (rect.y as usize + row) * stride + (rect.x as usize) * 4;
                for col in 0..rect.width as usize {
                    let y = tile_bytes[idx];
                    idx += 1;
                    let off = row_off + col * 4;
                    dst_rgba[off] = y;
                    dst_rgba[off + 1] = y;
                    dst_rgba[off + 2] = y;
                    dst_rgba[off + 3] = 255;
                }
            }
        }
        EmbeddedPixelFormat::Mono1Msb => {
            let row_bytes = (rect.width as usize).div_ceil(8);
            for row in 0..rect.height as usize {
                let row_off = (rect.y as usize + row) * stride + (rect.x as usize) * 4;
                for col in 0..rect.width as usize {
                    let bit = (tile_bytes[row * row_bytes + (col / 8)] >> (7 - (col % 8))) & 1;
                    let v = if bit != 0 { 255 } else { 0 };
                    let off = row_off + col * 4;
                    dst_rgba[off] = v;
                    dst_rgba[off + 1] = v;
                    dst_rgba[off + 2] = v;
                    dst_rgba[off + 3] = 255;
                }
            }
        }
        EmbeddedPixelFormat::Mono1VerticalPage => {
            let w = rect.width as usize;
            let pages = (rect.height as usize).div_ceil(8);
            for page in 0..pages {
                for col in 0..w {
                    let byte = tile_bytes[page * w + col];
                    for bit in 0..8usize {
                        let row = page * 8 + bit;
                        if row >= rect.height as usize {
                            break;
                        }
                        let v = if ((byte >> bit) & 1) != 0 { 255 } else { 0 };
                        let off = (rect.y as usize + row) * stride + (rect.x as usize + col) * 4;
                        dst_rgba[off] = v;
                        dst_rgba[off + 1] = v;
                        dst_rgba[off + 2] = v;
                        dst_rgba[off + 3] = 255;
                    }
                }
            }
        }
    }
    true
}

#[cfg(feature = "scene")]
impl From<ironside_core::hardware::PixelFormat> for EmbeddedPixelFormat {
    fn from(fmt: ironside_core::hardware::PixelFormat) -> Self {
        match fmt {
            ironside_core::hardware::PixelFormat::Rgb565Be => Self::Rgb565Be,
            ironside_core::hardware::PixelFormat::Rgb565Le => Self::Rgb565Le,
            ironside_core::hardware::PixelFormat::Gray8 => Self::Gray8,
            ironside_core::hardware::PixelFormat::Mono1Msb => Self::Mono1Msb,
            ironside_core::hardware::PixelFormat::Mono1VerticalPage => Self::Mono1VerticalPage,
        }
    }
}

#[cfg(feature = "scene")]
impl From<ironside_core::hardware::DisplayRotation> for EmbeddedRotation {
    fn from(rot: ironside_core::hardware::DisplayRotation) -> Self {
        match rot {
            ironside_core::hardware::DisplayRotation::Deg0 => Self::Deg0,
            ironside_core::hardware::DisplayRotation::Deg90 => Self::Deg90,
            ironside_core::hardware::DisplayRotation::Deg180 => Self::Deg180,
            ironside_core::hardware::DisplayRotation::Deg270 => Self::Deg270,
        }
    }
}

#[cfg(feature = "scene")]
impl From<&ironside_core::hardware::DisplayTarget> for DisplaySpec {
    fn from(target: &ironside_core::hardware::DisplayTarget) -> Self {
        Self {
            width: target.width,
            height: target.height,
            pixel_format: target.pixel_format.into(),
            rotation: target.rotation.into(),
            max_tile_bytes: target.max_tile_bytes,
            supports_partial_flush: target.supports_partial_flush,
            supports_rle: target.supports_rle,
            refresh_hz: target.refresh_hz,
        }
    }
}
