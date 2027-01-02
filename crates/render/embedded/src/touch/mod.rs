//! `#![no_std]` zero-allocation touch controller driver abstractions, calibration, and
//! raw I2C/SPI frame decoders for FT6336U, GT911, and XPT2046 embedded touch panels.

mod drivers;
mod mapper;

#[cfg(test)]
mod tests;

use crate::pixel::EmbeddedRotation;
use crate::wire::WireInput;

pub use drivers::{Ft6336u, Gt911, Xpt2046, Xpt2046Sample};
pub use mapper::TouchInputMapper;

/// Lifecycle phase of a touch contact (`WireInput::Touch::phase` encoding).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum TouchPhase {
    Down = 0,
    Move = 1,
    Up = 2,
    Cancel = 3,
}

impl TouchPhase {
    pub const fn to_wire_byte(self) -> u8 {
        self as u8
    }

    pub const fn from_wire_byte(byte: u8) -> Option<Self> {
        match byte {
            0 => Some(Self::Down),
            1 => Some(Self::Move),
            2 => Some(Self::Up),
            3 => Some(Self::Cancel),
            _ => None,
        }
    }
}

/// Decoded touch contact point in panel coordinates (pre- or post-calibration).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TouchPoint {
    pub contact_id: u8,
    pub x: u16,
    pub y: u16,
    /// Optional contact pressure or touch area size (`0` when unsupported).
    pub pressure: u16,
    pub pressed: bool,
}

impl TouchPoint {
    pub const fn new(contact_id: u8, x: u16, y: u16, pressure: u16, pressed: bool) -> Self {
        Self {
            contact_id,
            x,
            y,
            pressure,
            pressed,
        }
    }
}

/// Debounced touch transition ready to be sent over `BinaryV1` (`WireInput`) or dispatched
/// locally as `ironside_core::hardware::HardwareInputEvent` (when `scene` feature is enabled).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct TouchEvent {
    pub contact_id: u8,
    pub x: u16,
    pub y: u16,
    pub phase: TouchPhase,
    pub timestamp_ms: u32,
}

impl TouchEvent {
    pub const fn to_wire_input(self) -> WireInput {
        WireInput::Touch {
            contact_id: self.contact_id,
            x: self.x,
            y: self.y,
            phase: self.phase.to_wire_byte(),
            timestamp_ms: self.timestamp_ms,
        }
    }

    #[cfg(feature = "scene")]
    pub const fn to_hardware_input_event(self) -> ironside_core::hardware::HardwareInputEvent {
        let phase = match self.phase {
            TouchPhase::Down => ironside_core::hardware::HardwareTouchPhase::Down,
            TouchPhase::Move => ironside_core::hardware::HardwareTouchPhase::Move,
            TouchPhase::Up => ironside_core::hardware::HardwareTouchPhase::Up,
            TouchPhase::Cancel => ironside_core::hardware::HardwareTouchPhase::Cancel,
        };
        ironside_core::hardware::HardwareInputEvent::Touch {
            contact_id: self.contact_id,
            x: self.x,
            y: self.y,
            phase,
            timestamp_ms: self.timestamp_ms,
        }
    }
}

#[cfg(feature = "scene")]
impl From<TouchEvent> for ironside_core::hardware::HardwareInputEvent {
    fn from(event: TouchEvent) -> Self {
        event.to_hardware_input_event()
    }
}

/// Fixed-point affine / axis-bounds touch calibration with display rotation adaptation.
///
/// Supports both simple min/max axis calibration (`TouchCalibration::from_bounds`) and full
/// 6-coefficient integer affine calibration (`x' = (a*x + b*y + c) / div`,
/// `y' = (d*x + e*y + f) / div`) without floating-point math.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TouchCalibration {
    /// Affine numerator coefficients `[a, b, c, d, e, f]`.
    pub coeffs: [i64; 6],
    /// Non-zero affine denominator.
    pub divisor: i64,
    /// Display rotation applied after mapping to logical panel coordinates.
    pub rotation: EmbeddedRotation,
}

impl TouchCalibration {
    /// Identity mapping for pre-calibrated capacitive panels (FT6336U / GT911).
    pub const fn identity(rotation: EmbeddedRotation) -> Self {
        Self {
            coeffs: [1, 0, 0, 0, 1, 0],
            divisor: 1,
            rotation,
        }
    }

    /// Creates an axis-bounds calibration mapping `[raw_min_x..=raw_max_x]` and
    /// `[raw_min_y..=raw_max_y]` onto `[0..panel_width)` x `[0..panel_height)`.
    #[allow(clippy::too_many_arguments)]
    pub const fn from_bounds(
        raw_min_x: u16,
        raw_max_x: u16,
        raw_min_y: u16,
        raw_max_y: u16,
        panel_width: u16,
        panel_height: u16,
        swap_xy: bool,
        invert_x: bool,
        invert_y: bool,
        rotation: EmbeddedRotation,
    ) -> Self {
        let span_x = if raw_max_x > raw_min_x {
            (raw_max_x - raw_min_x) as i64
        } else {
            1
        };
        let span_y = if raw_max_y > raw_min_y {
            (raw_max_y - raw_min_y) as i64
        } else {
            1
        };
        let w = if panel_width > 1 {
            (panel_width - 1) as i64
        } else {
            1
        };
        let h = if panel_height > 1 {
            (panel_height - 1) as i64
        } else {
            1
        };
        let div = span_x * span_y;
        let sx = if swap_xy { span_y } else { span_x };
        let sy = if swap_xy { span_x } else { span_y };
        let scale_x = div / sx;
        let scale_y = div / sy;

        let (a, b, c) = match (swap_xy, invert_x) {
            (false, false) => (w * scale_x, 0, -w * (raw_min_x as i64) * scale_x),
            (false, true) => (-w * scale_x, 0, w * (raw_max_x as i64) * scale_x),
            (true, false) => (0, w * scale_x, -w * (raw_min_y as i64) * scale_x),
            (true, true) => (0, -w * scale_x, w * (raw_max_y as i64) * scale_x),
        };
        let (d, e, f) = match (swap_xy, invert_y) {
            (false, false) => (0, h * scale_y, -h * (raw_min_y as i64) * scale_y),
            (false, true) => (0, -h * scale_y, h * (raw_max_y as i64) * scale_y),
            (true, false) => (h * scale_y, 0, -h * (raw_min_x as i64) * scale_y),
            (true, true) => (-h * scale_y, 0, h * (raw_max_x as i64) * scale_y),
        };

        Self {
            coeffs: [a, b, c, d, e, f],
            divisor: div,
            rotation,
        }
    }

    /// Creates a custom 3-point affine calibration matrix.
    pub const fn from_affine(coeffs: [i64; 6], divisor: i64, rotation: EmbeddedRotation) -> Self {
        Self {
            coeffs,
            divisor: if divisor == 0 { 1 } else { divisor },
            rotation,
        }
    }

    /// Maps raw controller coordinates `(raw_x, raw_y)` into rotated display pixels clamped to
    /// `0..display_width` and `0..display_height`.
    pub const fn map(
        &self,
        raw_x: u16,
        raw_y: u16,
        panel_width: u16,
        panel_height: u16,
    ) -> (u16, u16) {
        if panel_width == 0 || panel_height == 0 {
            return (0, 0);
        }
        let rx = raw_x as i64;
        let ry = raw_y as i64;
        let div = if self.divisor == 0 { 1 } else { self.divisor };
        let mx = (self.coeffs[0] * rx + self.coeffs[1] * ry + self.coeffs[2]) / div;
        let my = (self.coeffs[3] * rx + self.coeffs[4] * ry + self.coeffs[5]) / div;

        let max_x = (panel_width - 1) as i64;
        let max_y = (panel_height - 1) as i64;
        let cx = clamp_i64(mx, 0, max_x) as u16;
        let cy = clamp_i64(my, 0, max_y) as u16;

        match self.rotation {
            EmbeddedRotation::Deg0 => (cx, cy),
            EmbeddedRotation::Deg90 => (panel_height - 1 - cy, cx),
            EmbeddedRotation::Deg180 => (panel_width - 1 - cx, panel_height - 1 - cy),
            EmbeddedRotation::Deg270 => (cy, panel_width - 1 - cx),
        }
    }

    /// Applies calibration and rotation to a [`TouchPoint`].
    pub const fn map_point(
        &self,
        point: TouchPoint,
        panel_width: u16,
        panel_height: u16,
    ) -> TouchPoint {
        let (x, y) = self.map(point.x, point.y, panel_width, panel_height);
        TouchPoint { x, y, ..point }
    }
}

const fn clamp_i64(v: i64, lo: i64, hi: i64) -> i64 {
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}
