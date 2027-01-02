//! Embedded display target specifications, hardware input events, and bridge status contracts
//! aligned with MIPI DBI-2/DCS v2.1, SSD1306, USB HID Usage Tables 1.7 / Linux evdev, and JSON Schema Draft 2020-12
//! (ADR-0044).

pub mod device;
pub mod display;
pub mod input;

#[cfg(test)]
mod tests;

pub use device::{
    HardwareBridgeMode, HardwareBridgeStatus, HardwareDeviceDescriptor, HardwareTransportKind,
};
pub use display::{DisplayRotation, DisplayTarget, PixelFormat};
pub use input::{HardwareButtonState, HardwareInputEvent, HardwareSensorValue, HardwareTouchPhase};
