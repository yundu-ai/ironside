//! Consistent Overhead Byte Stuffing (COBS) per Cheshire & Baker,
//! *IEEE/ACM Transactions on Networking*, Vol. 7, No. 2, April 1999.
//!
//! Guarantees that encoded output contains no `0x00` bytes so `0x00` acts as an unambiguous
//! serial/UART packet delimiter with worst-case overhead `ceil(len / 254) + 1` bytes.

use core::fmt;

/// Packet delimiter byte placed after each COBS-encoded frame on serial links.
pub const FRAME_DELIMITER: u8 = 0x00;

/// Errors returned while encoding or decoding COBS frames.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CobsError {
    OutputTooSmall,
    UnexpectedZero,
    TruncatedFrame,
    BufferOverflow,
}

impl fmt::Display for CobsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::OutputTooSmall => f.write_str("COBS output buffer too small"),
            Self::UnexpectedZero => f.write_str("unexpected 0x00 delimiter inside COBS payload"),
            Self::TruncatedFrame => f.write_str("truncated COBS frame"),
            Self::BufferOverflow => f.write_str("COBS frame accumulator exceeded capacity"),
        }
    }
}

#[cfg(feature = "std")]
impl std::error::Error for CobsError {}

/// Returns the maximum possible COBS-encoded length (excluding trailing `0x00` delimiter).
pub const fn max_encoded_len(source_len: usize) -> usize {
    if source_len == 0 {
        1
    } else {
        source_len + source_len.div_ceil(254)
    }
}

/// Encodes `src` into `dst` using standard COBS (without appending the trailing `0x00` delimiter).
pub fn encode(src: &[u8], dst: &mut [u8]) -> Result<usize, CobsError> {
    if dst.len() < max_encoded_len(src.len()) {
        return Err(CobsError::OutputTooSmall);
    }
    if src.is_empty() {
        dst[0] = 0x01;
        return Ok(1);
    }

    let mut code_idx = 0usize;
    let mut write_idx = 1usize;
    let mut code: u8 = 1;

    for &byte in src {
        if byte == 0 {
            dst[code_idx] = code;
            code_idx = write_idx;
            write_idx += 1;
            code = 1;
        } else {
            dst[write_idx] = byte;
            write_idx += 1;
            code += 1;
            if code == 0xFF {
                dst[code_idx] = code;
                code_idx = write_idx;
                write_idx += 1;
                code = 1;
            }
        }
    }
    dst[code_idx] = code;
    Ok(write_idx)
}

/// Decodes a single COBS frame (excluding any trailing `0x00` delimiter) into `dst`.
pub fn decode(src: &[u8], dst: &mut [u8]) -> Result<usize, CobsError> {
    if src.is_empty() {
        return Err(CobsError::TruncatedFrame);
    }
    let mut read_idx = 0usize;
    let mut write_idx = 0usize;

    while read_idx < src.len() {
        let code = src[read_idx];
        if code == 0 {
            return Err(CobsError::UnexpectedZero);
        }
        read_idx += 1;
        let count = (code - 1) as usize;
        if read_idx + count > src.len() {
            return Err(CobsError::TruncatedFrame);
        }
        if write_idx + count > dst.len() {
            return Err(CobsError::OutputTooSmall);
        }
        for &b in &src[read_idx..read_idx + count] {
            if b == 0 {
                return Err(CobsError::UnexpectedZero);
            }
            dst[write_idx] = b;
            write_idx += 1;
        }
        read_idx += count;
        if code < 0xFF && read_idx < src.len() {
            if write_idx >= dst.len() {
                return Err(CobsError::OutputTooSmall);
            }
            dst[write_idx] = 0;
            write_idx += 1;
        }
    }

    Ok(write_idx)
}

/// Fixed-capacity streaming COBS accumulator suitable for MCU UART/USB-CDC byte rings.
///
/// Automatically resynchronizes on the next `0x00` delimiter after noise or overflow.
pub struct CobsFrameAccumulator<const CAP: usize> {
    buf: [u8; CAP],
    len: usize,
    overflowed: bool,
}

impl<const CAP: usize> Default for CobsFrameAccumulator<CAP> {
    fn default() -> Self {
        Self::new()
    }
}

impl<const CAP: usize> CobsFrameAccumulator<CAP> {
    pub const fn new() -> Self {
        Self {
            buf: [0u8; CAP],
            len: 0,
            overflowed: false,
        }
    }

    pub fn reset(&mut self) {
        self.len = 0;
        self.overflowed = false;
    }

    /// Feeds one byte from a serial stream. Returns `Some(Ok(decoded_len))` when a `0x00`
    /// delimiter completes a valid frame, writing the decoded bytes into `out`.
    pub fn push_byte(&mut self, byte: u8, out: &mut [u8]) -> Option<Result<usize, CobsError>> {
        if byte == FRAME_DELIMITER {
            let had_overflow = self.overflowed;
            let frame_len = self.len;
            self.len = 0;
            self.overflowed = false;
            if had_overflow {
                return Some(Err(CobsError::BufferOverflow));
            }
            if frame_len == 0 {
                // Ignore empty sync delimiters.
                return None;
            }
            return Some(decode(&self.buf[..frame_len], out));
        }
        if self.overflowed {
            return None;
        }
        if self.len >= CAP {
            self.overflowed = true;
            return None;
        }
        self.buf[self.len] = byte;
        self.len += 1;
        None
    }
}
