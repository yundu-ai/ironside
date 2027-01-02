//! O(1)-stack-memory pixel-unit Run-Length Encoding (RLE) for embedded dirty-tile streams.
//!
//! PackBits-style unit coding operating on `unit_bytes` (`1` for Gray8/Mono1, `2` for RGB565):
//! - Control byte `ctrl >= 0x80`: repeat the following single unit `(ctrl & 0x7F) + 1` times (1..=128).
//! - Control byte `ctrl < 0x80`: copy the following `ctrl + 1` literal units verbatim (1..=128).

use core::fmt;

/// Tile payload compression tag carried in `DirtyTile` frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TileCompression {
    Raw = 0,
    Rle = 1,
}

impl TileCompression {
    pub const fn to_wire_byte(self) -> u8 {
        self as u8
    }

    pub const fn from_wire_byte(byte: u8) -> Option<Self> {
        match byte {
            0 => Some(Self::Raw),
            1 => Some(Self::Rle),
            _ => None,
        }
    }
}

/// Errors returned by RLE encoding/decoding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RleError {
    InvalidUnitSize,
    UnalignedInput,
    OutputTooSmall,
    TruncatedStream,
}

impl fmt::Display for RleError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUnitSize => f.write_str("RLE unit_bytes must be 1 or 2"),
            Self::UnalignedInput => f.write_str("RLE input length not divisible by unit_bytes"),
            Self::OutputTooSmall => f.write_str("RLE output buffer too small"),
            Self::TruncatedStream => f.write_str("truncated RLE byte stream"),
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for RleError {}

/// Encodes `src` using pixel-unit RLE (`unit_bytes` must be `1` or `2`).
pub fn encode_rle(src: &[u8], unit_bytes: usize, dst: &mut [u8]) -> Result<usize, RleError> {
    if unit_bytes != 1 && unit_bytes != 2 {
        return Err(RleError::InvalidUnitSize);
    }
    if src.len() % unit_bytes != 0 {
        return Err(RleError::UnalignedInput);
    }
    let total_units = src.len() / unit_bytes;
    let mut u = 0usize;
    let mut out = 0usize;

    while u < total_units {
        // Measure identical run length starting at `u`.
        let unit = &src[u * unit_bytes..(u + 1) * unit_bytes];
        let mut run = 1usize;
        while run < 128 && u + run < total_units {
            let next = &src[(u + run) * unit_bytes..(u + run + 1) * unit_bytes];
            if next != unit {
                break;
            }
            run += 1;
        }

        if run >= 3 || (run == 2 && unit_bytes == 2) {
            if out + 1 + unit_bytes > dst.len() {
                return Err(RleError::OutputTooSmall);
            }
            dst[out] = 0x80 | ((run - 1) as u8);
            out += 1;
            dst[out..out + unit_bytes].copy_from_slice(unit);
            out += unit_bytes;
            u += run;
            continue;
        }

        // Accumulate literal run until we hit a profitable repeat or 128 units.
        let lit_start = u;
        let mut lit = 0usize;
        while lit < 128 && u + lit < total_units {
            let cur = &src[(u + lit) * unit_bytes..(u + lit + 1) * unit_bytes];
            let mut look = 1usize;
            while look < 3 && u + lit + look < total_units {
                let nxt = &src[(u + lit + look) * unit_bytes..(u + lit + look + 1) * unit_bytes];
                if nxt != cur {
                    break;
                }
                look += 1;
            }
            let profitable = look >= 3 || (look == 2 && unit_bytes == 2);
            if profitable && lit > 0 {
                break;
            }
            lit += 1;
        }

        let byte_len = lit * unit_bytes;
        if out + 1 + byte_len > dst.len() {
            return Err(RleError::OutputTooSmall);
        }
        dst[out] = (lit - 1) as u8;
        out += 1;
        dst[out..out + byte_len]
            .copy_from_slice(&src[lit_start * unit_bytes..lit_start * unit_bytes + byte_len]);
        out += byte_len;
        u += lit;
    }

    Ok(out)
}

/// Decodes a pixel-unit RLE stream (`unit_bytes` must be `1` or `2`) into `dst`.
pub fn decode_rle(src: &[u8], unit_bytes: usize, dst: &mut [u8]) -> Result<usize, RleError> {
    if unit_bytes != 1 && unit_bytes != 2 {
        return Err(RleError::InvalidUnitSize);
    }
    let mut i = 0usize;
    let mut out = 0usize;

    while i < src.len() {
        let ctrl = src[i];
        i += 1;
        let is_repeat = (ctrl & 0x80) != 0;
        let count = ((ctrl & 0x7F) as usize) + 1;
        let out_bytes = count * unit_bytes;
        if out + out_bytes > dst.len() {
            return Err(RleError::OutputTooSmall);
        }
        if is_repeat {
            if i + unit_bytes > src.len() {
                return Err(RleError::TruncatedStream);
            }
            let unit = &src[i..i + unit_bytes];
            i += unit_bytes;
            for _ in 0..count {
                dst[out..out + unit_bytes].copy_from_slice(unit);
                out += unit_bytes;
            }
        } else {
            if i + out_bytes > src.len() {
                return Err(RleError::TruncatedStream);
            }
            dst[out..out + out_bytes].copy_from_slice(&src[i..i + out_bytes]);
            i += out_bytes;
            out += out_bytes;
        }
    }

    Ok(out)
}

/// Encodes `raw_tile` into `dst`, automatically falling back to `TileCompression::Raw` when
/// RLE does not strictly reduce byte size.
pub fn encode_tile_best(
    raw_tile: &[u8],
    unit_bytes: usize,
    allow_rle: bool,
    dst: &mut [u8],
) -> Result<(TileCompression, usize), RleError> {
    if allow_rle
        && let Ok(rle_len) = encode_rle(raw_tile, unit_bytes, dst)
        && rle_len < raw_tile.len()
    {
        return Ok((TileCompression::Rle, rle_len));
    }
    if dst.len() < raw_tile.len() {
        return Err(RleError::OutputTooSmall);
    }
    dst[..raw_tile.len()].copy_from_slice(raw_tile);
    Ok((TileCompression::Raw, raw_tile.len()))
}
