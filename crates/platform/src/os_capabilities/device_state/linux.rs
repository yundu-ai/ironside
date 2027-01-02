//! Linux zero-subprocess device state probe via `/sys/class/power_supply`, `/sys/class/thermal`,
//! `/sys/class/net`, and `/sys/firmware/acpi/platform_profile`.

use std::fs;
use std::path::Path;

use ironside_core::os_capabilities::{
    DeviceStateSnapshot, NetworkConnectivity, OsCapabilityResult, PowerSource, ThermalState,
};

use super::{classify_linux_iface, map_millidegree_thermal};

pub fn snapshot() -> OsCapabilityResult<DeviceStateSnapshot> {
    let (battery_level_percent, charging, power_source) = read_power_supply();
    let thermal_state = read_thermal_state();
    let network = read_network_connectivity();
    let low_power_mode = read_power_saver_profile();
    Ok(DeviceStateSnapshot {
        network,
        network_metered: network == NetworkConnectivity::Cellular,
        battery_level_percent,
        charging,
        power_source,
        low_power_mode,
        thermal_state,
    })
}

fn read_power_supply() -> (Option<u8>, bool, PowerSource) {
    let Ok(entries) = fs::read_dir("/sys/class/power_supply") else {
        return (None, true, PowerSource::Unknown);
    };
    let mut pct = None;
    let mut charging = false;
    let mut source = PowerSource::Unknown;
    for entry in entries.flatten() {
        let path = entry.path();
        let kind = fs::read_to_string(path.join("type")).unwrap_or_default();
        match kind.trim() {
            "Battery" => {
                if let Ok(cap) = fs::read_to_string(path.join("capacity"))
                    && let Ok(val) = cap.trim().parse::<u8>()
                {
                    pct = Some(val.min(100));
                }
                let st = fs::read_to_string(path.join("status")).unwrap_or_default();
                if matches!(st.trim(), "Charging" | "Full") {
                    charging = true;
                    source = PowerSource::Ac;
                } else if st.trim() == "Discharging" {
                    source = PowerSource::Battery;
                }
            }
            "Mains"
                if fs::read_to_string(path.join("online"))
                    .map(|s| s.trim() == "1")
                    .unwrap_or(false) =>
            {
                charging = true;
                source = PowerSource::Ac;
            }
            "USB"
                if fs::read_to_string(path.join("online"))
                    .map(|s| s.trim() == "1")
                    .unwrap_or(false) =>
            {
                charging = true;
                if source == PowerSource::Unknown {
                    source = PowerSource::Usb;
                }
            }
            _ => {}
        }
    }
    (pct, charging, source)
}

fn read_thermal_state() -> ThermalState {
    let Ok(entries) = fs::read_dir("/sys/class/thermal") else {
        return ThermalState::Nominal;
    };
    let mut worst = ThermalState::Nominal;
    for entry in entries.flatten() {
        let path = entry.path();
        if let Ok(raw) = fs::read_to_string(path.join("temp"))
            && let Ok(mc) = raw.trim().parse::<i64>()
        {
            let tier = map_millidegree_thermal(mc);
            if tier > worst {
                worst = tier;
            }
        }
    }
    worst
}

fn read_network_connectivity() -> NetworkConnectivity {
    let Ok(entries) = fs::read_dir("/sys/class/net") else {
        return NetworkConnectivity::Unknown;
    };
    let mut detected = NetworkConnectivity::Offline;
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        if name == "lo" {
            continue;
        }
        let path = entry.path();
        let state = fs::read_to_string(path.join("operstate")).unwrap_or_default();
        if state.trim() == "up" {
            let kind = if path.join("wireless").exists() {
                NetworkConnectivity::Wifi
            } else {
                classify_linux_iface(&name)
            };
            if kind == NetworkConnectivity::Ethernet {
                return NetworkConnectivity::Ethernet;
            }
            if kind != NetworkConnectivity::Unknown {
                detected = kind;
            } else if detected == NetworkConnectivity::Offline {
                detected = NetworkConnectivity::Unknown;
            }
        }
    }
    detected
}

fn read_power_saver_profile() -> bool {
    let path = Path::new("/sys/firmware/acpi/platform_profile");
    fs::read_to_string(path)
        .map(|s| s.trim() == "low-power")
        .unwrap_or(false)
}
