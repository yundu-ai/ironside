//! Raw `#![no_std]` I2C/SPI touch controller frame decoders (FT6336U, GT911, XPT2046).

use super::{TouchCalibration, TouchPoint};

/// FocalTech FT6336U capacitive touch controller I2C register frame decoder (up to 2 points).
pub struct Ft6336u;

impl Ft6336u {
    /// Default 7-bit I2C slave address.
    pub const DEFAULT_I2C_ADDR: u8 = 0x38;
    /// Start register for `TD_STATUS` + `P1` + `P2` (13 bytes: `0x02..=0x0E`).
    pub const REG_TD_STATUS: u8 = 0x02;
    /// Maximum simultaneous touch contacts reported by FT6336U.
    pub const MAX_POINTS: usize = 2;

    /// Decodes a 13-byte I2C burst read starting at register `0x02` (`TD_STATUS`), or a 15-byte
    /// burst read starting at `0x00` (`DEV_MODE`). Returns the number of points written into `out`.
    pub fn decode_registers(regs: &[u8], out: &mut [TouchPoint]) -> Option<usize> {
        let slice = if regs.len() >= 15 {
            &regs[2..15]
        } else if regs.len() >= 13 {
            &regs[..13]
        } else {
            return None;
        };

        let count = (slice[0] & 0x0F) as usize;
        let capped = count.min(Self::MAX_POINTS).min(out.len());
        let mut written = 0usize;

        for idx in 0..capped {
            let base = 1 + idx * 6;
            let xh = slice[base];
            let xl = slice[base + 1];
            let yh = slice[base + 2];
            let yl = slice[base + 3];
            let weight = slice[base + 4] as u16;

            let event_flag = (xh >> 6) & 0x03; // 0 = Press Down, 1 = Lift Up, 2 = Contact
            let x = (((xh & 0x0F) as u16) << 8) | (xl as u16);
            let contact_id = (yh >> 4) & 0x0F;
            let y = (((yh & 0x0F) as u16) << 8) | (yl as u16);
            let pressed = event_flag == 0 || event_flag == 2;

            out[written] = TouchPoint::new(contact_id, x, y, weight, pressed);
            written += 1;
        }
        Some(written)
    }
}

/// Goodix GT911 multi-touch capacitive controller I2C register frame decoder (up to 5 points).
pub struct Gt911;

impl Gt911 {
    /// Primary 7-bit I2C address (`0x5D`); alternate strap address is `0x14`.
    pub const DEFAULT_I2C_ADDR: u8 = 0x5D;
    pub const ALT_I2C_ADDR: u8 = 0x14;
    /// 16-bit status register `GOODIX_READ_COOR_ADDR` (`0x814E`).
    pub const REG_STATUS: u16 = 0x814E;
    /// Maximum simultaneous touch contacts decoded from a single 41-byte read (`1 + 5 * 8`).
    pub const MAX_POINTS: usize = 5;

    /// Decodes a burst read starting at register `0x814E` (`[status, point0(8B), ...]`).
    /// Returns `None` if `buffer_status` (bit 7) is not ready or the buffer is truncated.
    pub fn decode_registers(regs: &[u8], out: &mut [TouchPoint]) -> Option<usize> {
        let status = *regs.first()?;
        if (status & 0x80) == 0 {
            return None;
        }
        let count = (status & 0x0F) as usize;
        let capped = count.min(Self::MAX_POINTS).min(out.len());
        if regs.len() < 1 + capped * 8 {
            return None;
        }

        for (idx, slot) in out.iter_mut().take(capped).enumerate() {
            let base = 1 + idx * 8;
            let contact_id = regs[base];
            let x = u16::from_le_bytes([regs[base + 1], regs[base + 2]]);
            let y = u16::from_le_bytes([regs[base + 3], regs[base + 4]]);
            let size = u16::from_le_bytes([regs[base + 5], regs[base + 6]]);
            *slot = TouchPoint::new(contact_id, x, y, size, true);
        }
        Some(capped)
    }
}

/// Raw 12-bit SPI ADC sample read from an XPT2046 resistive touch controller.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Xpt2046Sample {
    pub raw_x: u16,
    pub raw_y: u16,
    pub z1: u16,
    pub z2: u16,
}

impl Xpt2046Sample {
    /// Decodes a 12-bit unsigned ADC value from a 2-byte SPI RX transfer (`(b0 << 8 | b1) >> 3`).
    #[inline]
    pub const fn decode_12bit(rx: [u8; 2]) -> u16 {
        (((rx[0] as u16) << 8) | (rx[1] as u16)) >> 3 & 0x0FFF
    }

    /// Decodes a full 8-byte SPI response `[x_hi, x_lo, y_hi, y_lo, z1_hi, z1_lo, z2_hi, z2_lo]`.
    pub const fn from_spi_bytes(rx: [u8; 8]) -> Self {
        Self {
            raw_x: Self::decode_12bit([rx[0], rx[1]]),
            raw_y: Self::decode_12bit([rx[2], rx[3]]),
            z1: Self::decode_12bit([rx[4], rx[5]]),
            z2: Self::decode_12bit([rx[6], rx[7]]),
        }
    }

    /// Computes a monotonic integer pressure proxy (`z1 + 4095 - z2`).
    #[inline]
    pub const fn pressure(&self) -> u16 {
        if self.z1 == 0 {
            return 0;
        }
        self.z1.saturating_add(4095u16.saturating_sub(self.z2))
    }
}

/// XPT2046 12-bit resistive touch controller with fixed 5-sample median filter and calibration.
#[derive(Debug, Clone, Copy)]
pub struct Xpt2046 {
    pub calibration: TouchCalibration,
    pub panel_width: u16,
    pub panel_height: u16,
    pub pressure_threshold: u16,
    xs: [u16; 5],
    ys: [u16; 5],
    filled: usize,
    cursor: usize,
}

impl Xpt2046 {
    /// Standard SPI control bytes (12-bit differential mode).
    pub const CMD_READ_X: u8 = 0xD0;
    pub const CMD_READ_Y: u8 = 0x90;
    pub const CMD_READ_Z1: u8 = 0xB0;
    pub const CMD_READ_Z2: u8 = 0xC0;

    pub const fn new(
        calibration: TouchCalibration,
        panel_width: u16,
        panel_height: u16,
        pressure_threshold: u16,
    ) -> Self {
        Self {
            calibration,
            panel_width,
            panel_height,
            pressure_threshold,
            xs: [0; 5],
            ys: [0; 5],
            filled: 0,
            cursor: 0,
        }
    }

    /// Resets the internal median filter window (called automatically when pen is lifted).
    pub fn reset_filter(&mut self) {
        self.filled = 0;
        self.cursor = 0;
    }

    /// Feeds one 12-bit SPI ADC sample, applies median filtering and calibration, and returns
    /// a calibrated [`TouchPoint`] when the contact pressure exceeds `pressure_threshold`.
    pub fn push_sample(&mut self, sample: Xpt2046Sample) -> Option<TouchPoint> {
        let pressure = sample.pressure();
        if pressure < self.pressure_threshold {
            self.reset_filter();
            return None;
        }

        self.xs[self.cursor] = sample.raw_x & 0x0FFF;
        self.ys[self.cursor] = sample.raw_y & 0x0FFF;
        self.cursor = (self.cursor + 1) % 5;
        if self.filled < 5 {
            self.filled += 1;
        }

        let med_x = median_u16(&self.xs[..self.filled]);
        let med_y = median_u16(&self.ys[..self.filled]);
        let (x, y) = self
            .calibration
            .map(med_x, med_y, self.panel_width, self.panel_height);
        Some(TouchPoint::new(0, x, y, pressure, true))
    }
}

fn median_u16(slice: &[u16]) -> u16 {
    let mut buf = [0u16; 5];
    let n = slice.len().min(5);
    if n == 0 {
        return 0;
    }
    buf[..n].copy_from_slice(&slice[..n]);
    for i in 1..n {
        let key = buf[i];
        let mut j = i;
        while j > 0 && buf[j - 1] > key {
            buf[j] = buf[j - 1];
            j -= 1;
        }
        buf[j] = key;
    }
    buf[n / 2]
}
