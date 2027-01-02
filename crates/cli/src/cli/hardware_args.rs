//! Hardware CLI subcommand and option value enums (`is hardware ...` and `is dev --target esp32`).

use std::path::PathBuf;

use clap::{Subcommand, ValueEnum};

#[derive(Debug, Clone, Subcommand)]
pub enum HardwareCommand {
    /// Discover connected serial MCU boards, configured TCP bridges, and built-in simulators.
    List {
        /// Filter by transport channel.
        #[arg(long, value_enum, default_value_t = HardwareTransportFilterArg::All)]
        transport: HardwareTransportFilterArg,
        /// Maximum entries to return.
        #[arg(long, default_value_t = 20)]
        limit: usize,
    },
    /// Resolve a port path, board alias, `host:port`, or simulator query into a stable device ID.
    Resolve {
        /// Device ID, serial path, TCP address, or alias substring.
        query: String,
    },
    /// Perform a read-only BinaryV1 handshake and latency Ping against a hardware target.
    Inspect {
        /// Device ID, serial path, TCP address, or simulator ID (e.g. `sim-st7789`).
        device: String,
        /// Override serial baud rate (defaults to `IRONSIDE_HW_BAUD` or 921600).
        #[arg(long)]
        baud: Option<u32>,
    },
    /// Generate a `#![no_std]` ESP32/MCU Hardware Preview Bridge firmware project (`--dry-run` safe).
    InitBridge {
        /// Output directory for the generated bridge firmware crate.
        dir: PathBuf,
        /// Target board preset.
        #[arg(long, value_enum, default_value_t = HardwareBoardArg::Esp32s3)]
        board: HardwareBoardArg,
        /// Target physical display preset.
        #[arg(long, value_enum, default_value_t = HardwareDisplayPresetArg::St7789Rgb565)]
        display: HardwareDisplayPresetArg,
        /// Host-to-MCU link transport.
        #[arg(long, value_enum, default_value_t = HardwareBridgeTransportArg::UsbCdc)]
        transport: HardwareBridgeTransportArg,
        /// Preview planned files without writing to disk.
        #[arg(long)]
        dry_run: bool,
    },
    /// Controlled one-time flash of a Hardware Preview Bridge via `espflash` (`--dry-run` recommended first).
    FlashBridge {
        /// Path to the bridge firmware directory containing `Cargo.toml`.
        dir: PathBuf,
        /// Target serial device ID or port path.
        #[arg(long)]
        device: String,
        /// Serial flashing baud rate override.
        #[arg(long)]
        baud: Option<u32>,
        /// Print the resolved `espflash` command plan without writing MCU Flash.
        #[arg(long)]
        dry_run: bool,
    },
    /// Validate (Draft 2020-12) and inject a physical HardwareInputEvent into a target or simulator.
    SendInput {
        /// Target device ID or endpoint.
        device: String,
        /// Hardware input event category.
        #[arg(long, value_enum)]
        kind: HardwareInputKindArg,
        /// JSON object of event fields (e.g. `'{"id":0,"delta":2}'` or `'{"code":1,"state":"pressed"}'`).
        #[arg(long, default_value = "{}")]
        params: String,
        /// Validate schema without dispatching.
        #[arg(long)]
        dry_run: bool,
    },
    /// Raw BinaryV1 hardware frame escape hatch (`ping`, `hello`, `info`, or `raw`).
    Frame {
        /// Target device ID or endpoint.
        device: String,
        /// Low-level BinaryV1 frame operation.
        #[arg(long, value_enum, default_value_t = HardwareFrameOpArg::Ping)]
        op: HardwareFrameOpArg,
        /// Optional JSON payload (e.g. `'{"nonce":42}'`).
        #[arg(long)]
        payload: Option<String>,
        /// Optional serial baud override.
        #[arg(long)]
        baud: Option<u32>,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum HardwareTransportFilterArg {
    All,
    Serial,
    Tcp,
    Sim,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum HardwareTransportArg {
    Serial,
    Tcp,
    Sim,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum HardwareBoardArg {
    Esp32s3,
    Esp32c3,
    Generic,
}

impl HardwareBoardArg {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Esp32s3 => "esp32s3",
            Self::Esp32c3 => "esp32c3",
            Self::Generic => "generic",
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum HardwareDisplayPresetArg {
    #[value(name = "st7789-rgb565")]
    St7789Rgb565,
    #[value(name = "ssd1306-mono1")]
    Ssd1306Mono1,
    #[value(name = "ili9341-rgb565")]
    Ili9341Rgb565,
}

impl HardwareDisplayPresetArg {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::St7789Rgb565 => "st7789-rgb565",
            Self::Ssd1306Mono1 => "ssd1306-mono1",
            Self::Ili9341Rgb565 => "ili9341-rgb565",
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum HardwareBridgeTransportArg {
    #[value(name = "usb-cdc")]
    UsbCdc,
    Uart,
    #[value(name = "wifi-tcp")]
    WifiTcp,
}

impl HardwareBridgeTransportArg {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::UsbCdc => "usb-cdc",
            Self::Uart => "uart",
            Self::WifiTcp => "wifi-tcp",
        }
    }
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum HardwareInputKindArg {
    Button,
    Encoder,
    Touch,
    Gpio,
    Sensor,
}

#[derive(Debug, Clone, Copy, ValueEnum, PartialEq, Eq)]
pub enum HardwareFrameOpArg {
    Ping,
    Hello,
    Info,
    Raw,
}

impl HardwareFrameOpArg {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ping => "ping",
            Self::Hello => "hello",
            Self::Info => "info",
            Self::Raw => "raw",
        }
    }
}
