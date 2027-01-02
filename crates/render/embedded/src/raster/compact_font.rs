//! `#![no_std]` zero-allocation RLE-compressed bitmap font subset engine (`CompactFontAtlas`).
//!
//! Enables embedded MCUs with tight Flash/SRAM budgets to render crisp CJK characters and UI
//! icons alongside the built-in 5x7 ASCII font using O(log N) binary search over Unicode
//! codepoints and O(1)-memory RLE decoding.
//!
//! **1-bit RLE stream format:** each byte encodes a run of `1..=127` pixels in row-major order:
//! - Bit 7 (`0x80`): pixel value (`1` = foreground ink, `0` = transparent background).
//! - Bits 0..=6 (`0x7F`): run length (`1..=127`).

use super::font5x7::glyph_5x7;

/// Metadata entry for a single RLE-compressed glyph inside a [`CompactFontAtlas`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CompactGlyph {
    /// Unicode scalar value (`ch as u32`). Entries in an atlas MUST be sorted ascending.
    pub codepoint: u32,
    /// Glyph bitmap width in pixels.
    pub width: u8,
    /// Glyph bitmap height in pixels.
    pub height: u8,
    /// Horizontal cursor advance in pixels at `scale = 1`.
    pub advance_x: u8,
    /// Signed vertical baseline/top offset in pixels at `scale = 1`.
    pub offset_y: i8,
    /// Byte offset into `CompactFontAtlas::rle_data`.
    pub data_offset: u32,
    /// Byte length of the glyph's RLE stream.
    pub data_len: u16,
}

/// Zero-allocation read-only RLE bitmap font subset atlas.
#[derive(Debug, Clone, Copy)]
pub struct CompactFontAtlas<'a> {
    pub glyphs: &'a [CompactGlyph],
    pub rle_data: &'a [u8],
    pub line_height: u8,
}

impl<'a> CompactFontAtlas<'a> {
    pub const fn new(glyphs: &'a [CompactGlyph], rle_data: &'a [u8], line_height: u8) -> Self {
        Self {
            glyphs,
            rle_data,
            line_height,
        }
    }

    /// O(log N) binary-search lookup for a Unicode scalar value.
    pub fn lookup(&self, ch: char) -> Option<&'a CompactGlyph> {
        let cp = ch as u32;
        let idx = self
            .glyphs
            .binary_search_by_key(&cp, |g| g.codepoint)
            .ok()?;
        Some(&self.glyphs[idx])
    }

    /// Returns the raw RLE byte slice for `glyph`, or `None` if out of bounds.
    pub fn glyph_rle(&self, glyph: &CompactGlyph) -> Option<&'a [u8]> {
        let start = glyph.data_offset as usize;
        let end = start.checked_add(glyph.data_len as usize)?;
        self.rle_data.get(start..end)
    }

    /// Zero-allocation RLE rasterizer invoking `put_pixel(x, y)` for every lit foreground pixel.
    pub fn rasterize_glyph<F>(
        &self,
        glyph: &CompactGlyph,
        origin_x: i32,
        origin_y: i32,
        scale: i32,
        mut put_pixel: F,
    ) -> bool
    where
        F: FnMut(i32, i32),
    {
        let Some(stream) = self.glyph_rle(glyph) else {
            return false;
        };
        let scale = scale.max(1);
        let w = glyph.width as usize;
        let total = w * (glyph.height as usize);
        if total == 0 {
            return true;
        }

        let base_y = origin_y + (glyph.offset_y as i32) * scale;
        let mut px_idx = 0usize;
        for &token in stream {
            let lit = (token & 0x80) != 0;
            let count = (token & 0x7F) as usize;
            if count == 0 {
                return false;
            }
            if lit {
                for offset in 0..count {
                    let cur = px_idx + offset;
                    if cur >= total {
                        break;
                    }
                    let gx = (cur % w) as i32;
                    let gy = (cur / w) as i32;
                    for sy in 0..scale {
                        for sx in 0..scale {
                            put_pixel(origin_x + gx * scale + sx, base_y + gy * scale + sy);
                        }
                    }
                }
            }
            px_idx = px_idx.saturating_add(count);
            if px_idx >= total {
                break;
            }
        }
        true
    }

    /// Renders a UTF-8 string using `self` for matching glyphs and falling back to the built-in
    /// 5x7 ASCII font for all other characters. Returns the final cursor X coordinate.
    pub fn rasterize_text<F>(
        &self,
        text: &str,
        start_x: i32,
        start_y: i32,
        scale: i32,
        mut put_pixel: F,
    ) -> i32
    where
        F: FnMut(i32, i32),
    {
        let scale = scale.max(1);
        let line_step = (self.line_height.max(8) as i32) * scale;
        let mut cursor_x = start_x;
        let mut cursor_y = start_y;

        for ch in text.chars() {
            if ch == '\n' {
                cursor_x = start_x;
                cursor_y += line_step;
                continue;
            }
            if let Some(glyph) = self.lookup(ch) {
                self.rasterize_glyph(glyph, cursor_x, cursor_y, scale, &mut put_pixel);
                cursor_x += (glyph.advance_x as i32) * scale;
            } else {
                let g = glyph_5x7(ch);
                for (col_idx, &bits) in g.iter().enumerate() {
                    for row_idx in 0..7 {
                        if ((bits >> row_idx) & 1) != 0 {
                            for sy in 0..scale {
                                for sx in 0..scale {
                                    put_pixel(
                                        cursor_x + (col_idx as i32) * scale + sx,
                                        cursor_y + row_idx * scale + sy,
                                    );
                                }
                            }
                        }
                    }
                }
                cursor_x += 6 * scale;
            }
        }
        cursor_x
    }
}

/// Zero-allocation encoder compressing a row-major 1-bit MSB-first glyph bitmap into `dst`.
///
/// Each row occupies `width.div_ceil(8)` bytes, with the leftmost pixel in bit 7 (`0x80`).
/// Returns the number of RLE bytes written, or `None` if `bits_msb_rows` / `dst` is too small.
pub fn encode_rle_1bit(
    bits_msb_rows: &[u8],
    width: u8,
    height: u8,
    dst: &mut [u8],
) -> Option<usize> {
    let w = width as usize;
    let h = height as usize;
    let row_bytes = w.div_ceil(8);
    if bits_msb_rows.len() < row_bytes * h {
        return None;
    }
    let total = w * h;
    if total == 0 {
        return Some(0);
    }

    let pixel_at = |idx: usize| -> bool {
        let y = idx / w;
        let x = idx % w;
        let byte = bits_msb_rows[y * row_bytes + (x / 8)];
        ((byte >> (7 - (x % 8))) & 1) != 0
    };

    let mut out_len = 0usize;
    let mut cur_val = pixel_at(0);
    let mut run: u8 = 1;

    for idx in 1..total {
        let v = pixel_at(idx);
        if v == cur_val && run < 127 {
            run += 1;
        } else {
            if out_len >= dst.len() {
                return None;
            }
            dst[out_len] = (if cur_val { 0x80 } else { 0x00 }) | run;
            out_len += 1;
            cur_val = v;
            run = 1;
        }
    }

    if out_len >= dst.len() {
        return None;
    }
    dst[out_len] = (if cur_val { 0x80 } else { 0x00 }) | run;
    out_len += 1;
    Some(out_len)
}

/// Built-in compact subset atlas containing 7 embedded UI icons (8x8) and 10 common CJK UI
/// characters (12x12: `中关定度开态止温状确`) compressed into just 562 bytes of Flash.
pub const BUILTIN_COMPACT_ATLAS: CompactFontAtlas<'static> =
    CompactFontAtlas::new(&BUILTIN_GLYPHS, &BUILTIN_RLE_DATA, 14);

const BUILTIN_GLYPHS: [CompactGlyph; 17] = [
    // '°' U+00B0
    CompactGlyph {
        codepoint: 0x00B0,
        width: 8,
        height: 8,
        advance_x: 9,
        offset_y: 0,
        data_offset: 0,
        data_len: 13,
    },
    // '▲' U+25B2
    CompactGlyph {
        codepoint: 0x25B2,
        width: 8,
        height: 8,
        advance_x: 9,
        offset_y: 0,
        data_offset: 13,
        data_len: 15,
    },
    // '▼' U+25BC
    CompactGlyph {
        codepoint: 0x25BC,
        width: 8,
        height: 8,
        advance_x: 9,
        offset_y: 0,
        data_offset: 28,
        data_len: 15,
    },
    // '★' U+2605
    CompactGlyph {
        codepoint: 0x2605,
        width: 8,
        height: 8,
        advance_x: 9,
        offset_y: 0,
        data_offset: 43,
        data_len: 19,
    },
    // '♥' U+2665
    CompactGlyph {
        codepoint: 0x2665,
        width: 8,
        height: 8,
        advance_x: 9,
        offset_y: 0,
        data_offset: 62,
        data_len: 13,
    },
    // '⚡' U+26A1
    CompactGlyph {
        codepoint: 0x26A1,
        width: 8,
        height: 8,
        advance_x: 9,
        offset_y: 0,
        data_offset: 75,
        data_len: 15,
    },
    // '✓' U+2713
    CompactGlyph {
        codepoint: 0x2713,
        width: 8,
        height: 8,
        advance_x: 9,
        offset_y: 0,
        data_offset: 90,
        data_len: 15,
    },
    // '中' U+4E2D
    CompactGlyph {
        codepoint: 0x4E2D,
        width: 12,
        height: 12,
        advance_x: 13,
        offset_y: 0,
        data_offset: 105,
        data_len: 37,
    },
    // '关' U+5173
    CompactGlyph {
        codepoint: 0x5173,
        width: 12,
        height: 12,
        advance_x: 13,
        offset_y: 0,
        data_offset: 142,
        data_len: 35,
    },
    // '定' U+5B9A
    CompactGlyph {
        codepoint: 0x5B9A,
        width: 12,
        height: 12,
        advance_x: 13,
        offset_y: 0,
        data_offset: 177,
        data_len: 35,
    },
    // '度' U+5EA6
    CompactGlyph {
        codepoint: 0x5EA6,
        width: 12,
        height: 12,
        advance_x: 13,
        offset_y: 0,
        data_offset: 212,
        data_len: 49,
    },
    // '开' U+5F00
    CompactGlyph {
        codepoint: 0x5F00,
        width: 12,
        height: 12,
        advance_x: 13,
        offset_y: 0,
        data_offset: 261,
        data_len: 37,
    },
    // '态' U+6001
    CompactGlyph {
        codepoint: 0x6001,
        width: 12,
        height: 12,
        advance_x: 13,
        offset_y: 0,
        data_offset: 298,
        data_len: 47,
    },
    // '止' U+6B62
    CompactGlyph {
        codepoint: 0x6B62,
        width: 12,
        height: 12,
        advance_x: 13,
        offset_y: 0,
        data_offset: 345,
        data_len: 33,
    },
    // '温' U+6E29
    CompactGlyph {
        codepoint: 0x6E29,
        width: 12,
        height: 12,
        advance_x: 13,
        offset_y: 0,
        data_offset: 378,
        data_len: 55,
    },
    // '状' U+72B6
    CompactGlyph {
        codepoint: 0x72B6,
        width: 12,
        height: 12,
        advance_x: 13,
        offset_y: 0,
        data_offset: 433,
        data_len: 61,
    },
    // '确' U+786E
    CompactGlyph {
        codepoint: 0x786E,
        width: 12,
        height: 12,
        advance_x: 13,
        offset_y: 0,
        data_offset: 494,
        data_len: 68,
    },
];

const BUILTIN_RLE_DATA: [u8; 562] = [
    0x02, 0x84, 0x03, 0x81, 0x04, 0x81, 0x02, 0x81, 0x04, 0x81, 0x03, 0x84, 0x22, 0x03, 0x82, 0x06,
    0x82, 0x05, 0x84, 0x04, 0x84, 0x03, 0x86, 0x02, 0x86, 0x01, 0x88, 0x08, 0x08, 0x88, 0x01, 0x86,
    0x02, 0x86, 0x03, 0x84, 0x04, 0x84, 0x05, 0x82, 0x06, 0x82, 0x03, 0x03, 0x82, 0x06, 0x82, 0x03,
    0x88, 0x01, 0x86, 0x03, 0x84, 0x03, 0x82, 0x02, 0x82, 0x01, 0x81, 0x06, 0x81, 0x08, 0x01, 0x82,
    0x02, 0x82, 0x01, 0x98, 0x01, 0x86, 0x03, 0x84, 0x05, 0x82, 0x0B, 0x04, 0x82, 0x05, 0x82, 0x05,
    0x82, 0x05, 0x86, 0x05, 0x82, 0x05, 0x82, 0x05, 0x82, 0x0C, 0x0F, 0x81, 0x06, 0x83, 0x04, 0x82,
    0x01, 0x82, 0x02, 0x82, 0x03, 0x84, 0x05, 0x82, 0x0C, 0x05, 0x81, 0x0B, 0x81, 0x07, 0x89, 0x03,
    0x81, 0x03, 0x81, 0x03, 0x81, 0x03, 0x81, 0x03, 0x81, 0x03, 0x81, 0x03, 0x81, 0x03, 0x81, 0x03,
    0x81, 0x03, 0x89, 0x07, 0x81, 0x0B, 0x81, 0x0B, 0x81, 0x0B, 0x81, 0x0B, 0x81, 0x06, 0x02, 0x81,
    0x05, 0x81, 0x06, 0x81, 0x03, 0x81, 0x05, 0x89, 0x07, 0x81, 0x0B, 0x81, 0x06, 0x8B, 0x06, 0x81,
    0x0A, 0x81, 0x01, 0x81, 0x08, 0x81, 0x03, 0x81, 0x06, 0x81, 0x05, 0x81, 0x04, 0x81, 0x07, 0x81,
    0x0E, 0x05, 0x81, 0x07, 0x89, 0x03, 0x81, 0x07, 0x81, 0x04, 0x87, 0x08, 0x81, 0x0B, 0x84, 0x06,
    0x81, 0x01, 0x81, 0x09, 0x81, 0x01, 0x81, 0x08, 0x81, 0x02, 0x81, 0x07, 0x81, 0x03, 0x81, 0x06,
    0x81, 0x05, 0x85, 0x0D, 0x05, 0x81, 0x07, 0x8A, 0x02, 0x81, 0x0B, 0x81, 0x02, 0x81, 0x03, 0x81,
    0x04, 0x81, 0x01, 0x88, 0x02, 0x81, 0x02, 0x81, 0x03, 0x81, 0x04, 0x81, 0x02, 0x85, 0x04, 0x81,
    0x0B, 0x81, 0x02, 0x86, 0x03, 0x81, 0x03, 0x81, 0x02, 0x81, 0x03, 0x81, 0x05, 0x82, 0x04, 0x81,
    0x02, 0x83, 0x02, 0x83, 0x01, 0x0D, 0x89, 0x06, 0x81, 0x02, 0x81, 0x08, 0x81, 0x02, 0x81, 0x08,
    0x81, 0x02, 0x81, 0x04, 0x8B, 0x05, 0x81, 0x02, 0x81, 0x08, 0x81, 0x02, 0x81, 0x07, 0x81, 0x03,
    0x81, 0x06, 0x81, 0x04, 0x81, 0x05, 0x81, 0x05, 0x81, 0x10, 0x05, 0x81, 0x07, 0x89, 0x07, 0x81,
    0x0A, 0x81, 0x01, 0x81, 0x08, 0x81, 0x03, 0x81, 0x06, 0x81, 0x02, 0x81, 0x02, 0x81, 0x04, 0x81,
    0x07, 0x81, 0x10, 0x81, 0x02, 0x81, 0x03, 0x81, 0x03, 0x81, 0x02, 0x81, 0x05, 0x81, 0x02, 0x81,
    0x02, 0x81, 0x03, 0x81, 0x01, 0x81, 0x06, 0x84, 0x03, 0x05, 0x81, 0x0B, 0x81, 0x0B, 0x81, 0x08,
    0x81, 0x02, 0x85, 0x04, 0x81, 0x02, 0x81, 0x08, 0x81, 0x02, 0x81, 0x08, 0x81, 0x02, 0x81, 0x08,
    0x81, 0x02, 0x81, 0x08, 0x81, 0x02, 0x81, 0x06, 0x8B, 0x19, 0x01, 0x81, 0x03, 0x86, 0x03, 0x81,
    0x02, 0x81, 0x04, 0x81, 0x06, 0x86, 0x01, 0x81, 0x04, 0x81, 0x04, 0x81, 0x02, 0x81, 0x03, 0x86,
    0x0F, 0x81, 0x02, 0x86, 0x03, 0x81, 0x02, 0x81, 0x01, 0x81, 0x01, 0x81, 0x03, 0x81, 0x03, 0x81,
    0x01, 0x81, 0x01, 0x81, 0x03, 0x81, 0x03, 0x81, 0x01, 0x81, 0x01, 0x81, 0x02, 0x81, 0x03, 0x88,
    0x0C, 0x02, 0x81, 0x03, 0x81, 0x05, 0x81, 0x01, 0x81, 0x03, 0x81, 0x02, 0x81, 0x03, 0x82, 0x03,
    0x81, 0x03, 0x81, 0x03, 0x81, 0x01, 0x87, 0x03, 0x81, 0x03, 0x81, 0x06, 0x82, 0x03, 0x81, 0x05,
    0x81, 0x01, 0x81, 0x02, 0x81, 0x01, 0x81, 0x06, 0x81, 0x02, 0x81, 0x01, 0x81, 0x06, 0x81, 0x01,
    0x81, 0x03, 0x81, 0x05, 0x81, 0x01, 0x81, 0x04, 0x81, 0x04, 0x82, 0x06, 0x81, 0x0D, 0x84, 0x03,
    0x81, 0x06, 0x81, 0x03, 0x84, 0x03, 0x81, 0x03, 0x81, 0x03, 0x81, 0x03, 0x83, 0x01, 0x81, 0x01,
    0x81, 0x01, 0x81, 0x02, 0x81, 0x02, 0x81, 0x01, 0x85, 0x02, 0x81, 0x02, 0x81, 0x01, 0x81, 0x01,
    0x81, 0x01, 0x81, 0x02, 0x81, 0x02, 0x81, 0x01, 0x85, 0x03, 0x83, 0x01, 0x81, 0x01, 0x81, 0x01,
    0x81, 0x07, 0x81, 0x01, 0x81, 0x01, 0x81, 0x06, 0x81, 0x02, 0x81, 0x01, 0x81, 0x05, 0x81, 0x04,
    0x82, 0x0E,
];
