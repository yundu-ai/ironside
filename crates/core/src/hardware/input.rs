//! Hardware panel and peripheral input events aligned with USB HID Usage Tables 1.7 and
//! Linux `input-event-codes.h` semantics (ADR-0044).

use serde::{Deserialize, Serialize};

/// Lifecycle state of a physical hardware push button.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum HardwareButtonState {
    Pressed,
    Released,
    Repeat,
    LongPress,
}

/// Phase of a hardware capacitive/resistive touch panel sample (`ABS_MT_POSITION_X/Y`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum HardwareTouchPhase {
    Down,
    Move,
    Up,
    Cancel,
}

/// Typed scalar telemetry reading forwarded from a board sensor or peripheral.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "type", content = "value", rename_all = "snake_case")]
pub enum HardwareSensorValue {
    Bool(bool),
    Int(i64),
    Float(f64),
    Text(String),
}

/// Physical input or peripheral event emitted by a **Hardware Preview Bridge** or standalone
/// embedded MCU target back into the Ironside runtime (ADR-0044).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum HardwareInputEvent {
    /// Physical push button or keypad switch transition.
    Button {
        /// Logical button index or board key code (e.g. `0` = BOOT, `1` = OK, `2` = BACK).
        code: u16,
        /// Optional human-readable semantic label (e.g. `"ok"`, `"back"`, `"boot"`).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        label: Option<String>,
        state: HardwareButtonState,
        /// Board-local monotonic timestamp in milliseconds (0 when unavailable).
        #[serde(default)]
        timestamp_ms: u32,
    },
    /// Quadrature rotary encoder detent movement (`REL_DIAL` semantics).
    RotaryEncoder {
        /// Encoder channel index on the board (0-based).
        id: u8,
        /// Signed detent delta (`+N` clockwise, `-N` counter-clockwise).
        delta: i16,
        /// Whether the integrated push switch is currently held during rotation.
        #[serde(default)]
        pressed: bool,
        #[serde(default)]
        timestamp_ms: u32,
    },
    /// Touch controller coordinate event in physical display pixels.
    Touch {
        contact_id: u8,
        x: u16,
        y: u16,
        phase: HardwareTouchPhase,
        #[serde(default)]
        timestamp_ms: u32,
    },
    /// Raw GPIO pin level change reported by the board.
    Gpio {
        pin: u16,
        high: bool,
        #[serde(default)]
        timestamp_ms: u32,
    },
    /// Structured sensor or peripheral reading (e.g. temperature, battery mV, ambient light).
    Sensor {
        channel: String,
        value: HardwareSensorValue,
        #[serde(default)]
        timestamp_ms: u32,
    },
}
