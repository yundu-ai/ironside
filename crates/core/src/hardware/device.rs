//! Hardware device discovery descriptors and live bridge status DTOs (ADR-0044).

use serde::{Deserialize, Serialize};

use super::display::DisplayTarget;

/// Physical or simulated transport channel connecting the host relay to a hardware board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum HardwareTransportKind {
    Serial,
    Tcp,
    Simulated,
}

impl HardwareTransportKind {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Serial => "serial",
            Self::Tcp => "tcp",
            Self::Simulated => "sim",
        }
    }
}

/// Negotiated frame rendering mode between host **Preview Relay** and **Hardware Preview Bridge**.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum HardwareBridgeMode {
    /// Host software-renders dirty rectangles into target pixel tiles (`BinaryV1`, default).
    #[default]
    DirtyTileStream,
    /// Reserved forward-compatible mode for compact binary `RenderScene` command streams.
    SceneBinary,
}

/// Machine-readable descriptor for a discovered or configured embedded hardware device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct HardwareDeviceDescriptor {
    /// Stable device identifier suitable for `--device <id>` across commands.
    pub id: String,
    /// Human-readable display label (e.g. `"ESP32-S3 USB-JTAG"` or `"Simulated ST7789"`).
    pub name: String,
    pub transport: HardwareTransportKind,
    /// Connection endpoint (serial device path, `host:port`, or `sim://...` URI).
    pub endpoint: String,
    /// Chip family hint when known (e.g. `"esp32s3"`, `"esp32c3"`, `"generic"`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub chip_family: Option<String>,
    /// USB Vendor ID when enumerated from a USB-UART or USB-JTAG serial device (e.g. `0x303A`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usb_vid: Option<u16>,
    /// USB Product ID when enumerated from a USB serial device (e.g. `0x1001`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usb_pid: Option<u16>,
    /// Canonical USB vendor name resolved via Espressif/standard bridge VID registry.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub usb_vendor: Option<String>,
    /// Negotiated or configured physical display target specification.
    pub display: DisplayTarget,
    /// Wire protocol version reported by the bridge (`1` for `BinaryV1`).
    pub protocol_version: u8,
    /// Supported bridge rendering modes advertised during handshake.
    pub supported_modes: Vec<HardwareBridgeMode>,
    /// Origin of this entry (`"probe"`, `"config"`, `"env"`, `"flag"`, or `"builtin_sim"`).
    pub config_source: String,
}

/// Live telemetry and connection status of an attached **Hardware Preview Bridge** session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(deny_unknown_fields)]
pub struct HardwareBridgeStatus {
    pub connected: bool,
    pub device_id: String,
    pub display: DisplayTarget,
    pub active_mode: HardwareBridgeMode,
    pub frames_sent: u64,
    pub frames_acked: u64,
    pub tiles_sent: u64,
    pub bytes_sent: u64,
    pub bytes_saved_rle: u64,
    pub last_rtt_us: u64,
    pub rebuilding: bool,
}
