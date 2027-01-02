//! Hardware device discovery, `~/.ironside/hardware.toml` config loading, env overrides, and
//! deterministic ID resolution (`is hardware list` / `is hardware resolve`, ADR-0044).

use std::fs;
use std::path::PathBuf;

use ironside_core::hardware::{
    DisplayTarget, HardwareBridgeMode, HardwareDeviceDescriptor, HardwareTransportKind,
};
use ironside_devtools::preview::hardware::{DEFAULT_HARDWARE_BAUD, discover_serial_ports};
use ironside_render_embedded::wire::HARDWARE_PROTOCOL_VERSION;

/// Parsed user hardware configuration loaded from `~/.ironside/hardware.toml` (or `IRONSIDE_HW_CONFIG`).
#[derive(Debug, Clone, Default)]
pub struct HardwareUserConfig {
    pub default_device: Option<String>,
    pub default_baud: Option<u32>,
    pub default_display: Option<DisplayTarget>,
    pub tcp_endpoint: Option<String>,
    pub config_path: Option<PathBuf>,
}

/// Resolves the hardware config file path from `IRONSIDE_HW_CONFIG` or `~/.ironside/hardware.toml`.
pub fn resolve_config_path() -> Option<PathBuf> {
    if let Ok(custom) = std::env::var("IRONSIDE_HW_CONFIG")
        && !custom.trim().is_empty()
    {
        return Some(PathBuf::from(custom));
    }
    let home = std::env::var_os("HOME").or_else(|| std::env::var_os("USERPROFILE"))?;
    Some(PathBuf::from(home).join(".ironside").join("hardware.toml"))
}

/// Loads simple key-value settings from `~/.ironside/hardware.toml` without external TOML crates.
pub fn load_user_config() -> HardwareUserConfig {
    let Some(path) = resolve_config_path() else {
        return HardwareUserConfig::default();
    };
    let Ok(raw) = fs::read_to_string(&path) else {
        return HardwareUserConfig::default();
    };
    parse_hardware_toml(&raw, Some(path))
}

pub fn parse_hardware_toml(raw: &str, config_path: Option<PathBuf>) -> HardwareUserConfig {
    let mut cfg = HardwareUserConfig {
        config_path,
        ..HardwareUserConfig::default()
    };
    for raw_line in raw.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() || line.starts_with('[') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim().trim_matches('"').trim_matches('\'');
        match key {
            "default_device" if !val.is_empty() => cfg.default_device = Some(val.to_string()),
            "baud" | "default_baud" => {
                if let Ok(b) = val.parse::<u32>() {
                    cfg.default_baud = Some(b);
                }
            }
            "display" | "default_display" => {
                if let Ok(d) = DisplayTarget::parse_cli(val) {
                    cfg.default_display = Some(d);
                }
            }
            "tcp_endpoint" if !val.is_empty() => cfg.tcp_endpoint = Some(val.to_string()),
            _ => {}
        }
    }
    cfg
}

/// Resolves effective baud rate using precedence: CLI flag > `IRONSIDE_HW_BAUD` > config > default.
pub fn effective_baud(flag: Option<u32>, cfg: &HardwareUserConfig) -> (u32, &'static str) {
    if let Some(b) = flag {
        return (b, "flag");
    }
    if let Ok(env_b) = std::env::var("IRONSIDE_HW_BAUD")
        && let Ok(b) = env_b.trim().parse::<u32>()
    {
        return (b, "env");
    }
    if let Some(b) = cfg.default_baud {
        return (b, "config");
    }
    (DEFAULT_HARDWARE_BAUD, "default")
}

/// Returns the built-in deterministic simulated hardware boards available offline with zero hardware.
pub fn builtin_simulated_devices() -> Vec<HardwareDeviceDescriptor> {
    vec![
        HardwareDeviceDescriptor {
            id: "sim-st7789".to_string(),
            name: "Simulated ESP32-S3 + ST7789 (240x320 RGB565Be)".to_string(),
            transport: HardwareTransportKind::Simulated,
            endpoint: "sim://esp32s3/st7789-240x320".to_string(),
            chip_family: Some("esp32s3".to_string()),
            usb_vid: Some(0x303A),
            usb_pid: Some(0x1001),
            usb_vendor: Some("Espressif".to_string()),
            display: DisplayTarget::st7789_240x320(),
            protocol_version: HARDWARE_PROTOCOL_VERSION,
            supported_modes: vec![
                HardwareBridgeMode::DirtyTileStream,
                HardwareBridgeMode::SceneBinary,
            ],
            config_source: "builtin_sim".to_string(),
        },
        HardwareDeviceDescriptor {
            id: "sim-ssd1306".to_string(),
            name: "Simulated ESP32-C3 + SSD1306 OLED (128x64 Mono1)".to_string(),
            transport: HardwareTransportKind::Simulated,
            endpoint: "sim://esp32c3/ssd1306-128x64".to_string(),
            chip_family: Some("esp32c3".to_string()),
            usb_vid: Some(0x303A),
            usb_pid: Some(0x1001),
            usb_vendor: Some("Espressif".to_string()),
            display: DisplayTarget::ssd1306_128x64(),
            protocol_version: HARDWARE_PROTOCOL_VERSION,
            supported_modes: vec![
                HardwareBridgeMode::DirtyTileStream,
                HardwareBridgeMode::SceneBinary,
            ],
            config_source: "builtin_sim".to_string(),
        },
    ]
}

/// Discovers connected serial boards, configured TCP bridges, and built-in simulated devices.
pub fn discover_devices(
    transport_filter: Option<HardwareTransportKind>,
    cfg: &HardwareUserConfig,
) -> Vec<HardwareDeviceDescriptor> {
    let mut devices = Vec::new();
    let default_display = cfg
        .default_display
        .clone()
        .unwrap_or_else(DisplayTarget::st7789_240x320);

    // 1. OS serial port enumeration (macOS /dev/cu.*, Linux /sys/class/tty, Windows COM*).
    if transport_filter.is_none() || transport_filter == Some(HardwareTransportKind::Serial) {
        for (idx, port) in discover_serial_ports().into_iter().enumerate() {
            let short = port
                .path
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or("serial")
                .to_ascii_lowercase()
                .replace('.', "-");
            let id = format!("serial-{idx}-{short}");
            let label = match (&port.usb_vendor, &port.chip_hint) {
                (Some(v), Some(c)) => format!("{v} ({c}) on {}", port.path),
                (Some(v), None) => format!("{v} USB-UART on {}", port.path),
                _ => format!("USB Serial on {}", port.path),
            };
            devices.push(HardwareDeviceDescriptor {
                id,
                name: label,
                transport: HardwareTransportKind::Serial,
                endpoint: port.path,
                chip_family: port.chip_hint,
                usb_vid: port.usb_vid,
                usb_pid: port.usb_pid,
                usb_vendor: port.usb_vendor,
                display: default_display.clone(),
                protocol_version: HARDWARE_PROTOCOL_VERSION,
                supported_modes: vec![
                    HardwareBridgeMode::DirtyTileStream,
                    HardwareBridgeMode::SceneBinary,
                ],
                config_source: "probe".to_string(),
            });
        }
    }

    // 2. Env or config TCP endpoint (`IRONSIDE_HW_TCP` > `~/.ironside/hardware.toml`).
    if transport_filter.is_none() || transport_filter == Some(HardwareTransportKind::Tcp) {
        let tcp_entry = std::env::var("IRONSIDE_HW_TCP")
            .ok()
            .filter(|v| !v.trim().is_empty())
            .map(|v| (v, "env"))
            .or_else(|| cfg.tcp_endpoint.clone().map(|v| (v, "config")));
        if let Some((addr, source)) = tcp_entry {
            devices.push(HardwareDeviceDescriptor {
                id: format!("tcp-{}", addr.replace([':', '.'], "-")),
                name: format!("Hardware TCP Bridge ({addr})"),
                transport: HardwareTransportKind::Tcp,
                endpoint: addr,
                chip_family: Some("esp32".to_string()),
                usb_vid: None,
                usb_pid: None,
                usb_vendor: None,
                display: default_display,
                protocol_version: HARDWARE_PROTOCOL_VERSION,
                supported_modes: vec![
                    HardwareBridgeMode::DirtyTileStream,
                    HardwareBridgeMode::SceneBinary,
                ],
                config_source: source.to_string(),
            });
        }
    }

    // 3. Built-in simulated targets for offline development & CI verification.
    if transport_filter.is_none() || transport_filter == Some(HardwareTransportKind::Simulated) {
        devices.extend(builtin_simulated_devices());
    }

    devices
}

/// Resolves a human query (device ID, serial path, `host:port`, `sim://...`, or alias substring)
/// into a stable [`HardwareDeviceDescriptor`].
pub fn resolve_device(
    query: &str,
    cfg: &HardwareUserConfig,
) -> Result<HardwareDeviceDescriptor, String> {
    let q = query.trim();
    if q.is_empty() {
        return Err("hardware device query cannot be empty".to_string());
    }

    // Direct `tcp://host:port` or `host:port` resolution.
    let tcp_candidate = q.strip_prefix("tcp://").unwrap_or(q);
    if tcp_candidate.parse::<std::net::SocketAddr>().is_ok() {
        return Ok(HardwareDeviceDescriptor {
            id: format!("tcp-{}", tcp_candidate.replace([':', '.'], "-")),
            name: format!("Hardware TCP Bridge ({tcp_candidate})"),
            transport: HardwareTransportKind::Tcp,
            endpoint: tcp_candidate.to_string(),
            chip_family: Some("esp32".to_string()),
            usb_vid: None,
            usb_pid: None,
            usb_vendor: None,
            display: cfg
                .default_display
                .clone()
                .unwrap_or_else(DisplayTarget::st7789_240x320),
            protocol_version: HARDWARE_PROTOCOL_VERSION,
            supported_modes: vec![
                HardwareBridgeMode::DirtyTileStream,
                HardwareBridgeMode::SceneBinary,
            ],
            config_source: "flag".to_string(),
        });
    }

    // Direct serial path (`/dev/...` or `COM...`).
    if q.starts_with("/dev/")
        || q.to_ascii_uppercase().starts_with("COM")
        || q.starts_with(r"\\.\COM")
    {
        return Ok(HardwareDeviceDescriptor {
            id: format!(
                "serial-{}",
                q.rsplit(['/', '\\'])
                    .next()
                    .unwrap_or("port")
                    .to_ascii_lowercase()
                    .replace('.', "-")
            ),
            name: format!("Serial Hardware Bridge ({q})"),
            transport: HardwareTransportKind::Serial,
            endpoint: q.to_string(),
            chip_family: Some("esp32".to_string()),
            usb_vid: None,
            usb_pid: None,
            usb_vendor: None,
            display: cfg
                .default_display
                .clone()
                .unwrap_or_else(DisplayTarget::st7789_240x320),
            protocol_version: HARDWARE_PROTOCOL_VERSION,
            supported_modes: vec![
                HardwareBridgeMode::DirtyTileStream,
                HardwareBridgeMode::SceneBinary,
            ],
            config_source: "flag".to_string(),
        });
    }

    let all = discover_devices(None, cfg);
    if let Some(exact) = all
        .iter()
        .find(|d| d.id.eq_ignore_ascii_case(q) || d.endpoint.eq_ignore_ascii_case(q))
    {
        return Ok(exact.clone());
    }

    let lower = q.to_ascii_lowercase();
    let matches: Vec<_> = all
        .into_iter()
        .filter(|d| {
            d.id.to_ascii_lowercase().contains(&lower)
                || d.name.to_ascii_lowercase().contains(&lower)
                || d.endpoint.to_ascii_lowercase().contains(&lower)
        })
        .collect();

    let mut iter = matches.into_iter();
    match (iter.next(), iter.next()) {
        (Some(only), None) => Ok(only),
        (None, _) => Err(format!(
            "no hardware device matched `{q}`; run `is --json hardware list` to inspect available targets"
        )),
        (Some(first), Some(second)) => {
            let mut ids = vec![first.id, second.id];
            ids.extend(iter.map(|m| m.id));
            Err(format!(
                "ambiguous hardware device query `{q}` matched: {}",
                ids.join(", ")
            ))
        }
    }
}
