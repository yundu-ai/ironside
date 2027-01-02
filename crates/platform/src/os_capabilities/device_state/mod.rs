//! Zero-subprocess desktop device state observation and change watching: network connectivity,
//! battery/power source, low-power mode, and thermal pressure (ADR-0035).
//!
//! - macOS: `NSProcessInfo` (`thermalState`, `isLowPowerModeEnabled`) + `IOKit` power sources +
//!   `SystemConfiguration` reachability and primary interface type
//! - Windows: Win32 `GetSystemPowerStatus` (`kernel32`) + `GetBestInterface`/`GetIfEntry`
//!   (`iphlpapi`)
//! - Linux: `/sys/class/power_supply`, `/sys/class/thermal`, `/sys/class/net`, and
//!   `/sys/firmware/acpi/platform_profile` sysfs probes

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(test)]
mod tests;

use ironside_core::os_capabilities::{
    DeviceStateSnapshot, NetworkConnectivity, OsCapabilityResult, PowerSource, ThermalState,
};

/// Captures a point-in-time snapshot of host desktop network, power, and thermal state without
/// spawning any external subprocesses.
pub fn device_state_snapshot() -> OsCapabilityResult<DeviceStateSnapshot> {
    #[cfg(target_os = "macos")]
    {
        macos::snapshot()
    }
    #[cfg(target_os = "windows")]
    {
        windows::snapshot()
    }
    #[cfg(target_os = "linux")]
    {
        linux::snapshot()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        Ok(DeviceStateSnapshot::default())
    }
}

/// Lightweight zero-subprocess change detector for live desktop network, battery, low-power, and
/// thermal pressure updates (mirrors `VisualPreferencesWatcher`).
#[derive(Debug, Clone)]
pub struct DeviceStateWatcher {
    last: DeviceStateSnapshot,
}

impl DeviceStateWatcher {
    /// Captures an initial snapshot from the host OS.
    pub fn new() -> Self {
        Self {
            last: device_state_snapshot().unwrap_or_default(),
        }
    }

    /// Creates a watcher seeded with an explicit snapshot (useful for deterministic testing).
    pub const fn with_initial(initial: DeviceStateSnapshot) -> Self {
        Self { last: initial }
    }

    /// Returns the most recently observed device state snapshot.
    pub const fn current(&self) -> &DeviceStateSnapshot {
        &self.last
    }

    /// Polls the host OS and returns `Ok(Some(next))` only when any device state field changed.
    pub fn poll_changed(&mut self) -> OsCapabilityResult<Option<DeviceStateSnapshot>> {
        let next = device_state_snapshot()?;
        Ok(self.apply_snapshot(next))
    }

    /// Applies an externally observed snapshot and returns `Some(next)` when it differs from the
    /// previously observed state.
    pub fn apply_snapshot(&mut self, next: DeviceStateSnapshot) -> Option<DeviceStateSnapshot> {
        if next != self.last {
            self.last = next.clone();
            Some(next)
        } else {
            None
        }
    }
}

impl Default for DeviceStateWatcher {
    fn default() -> Self {
        Self::new()
    }
}

/// Maps Apple `NSProcessInfoThermalState` (`0..=3`) to [`ThermalState`].
pub fn map_apple_thermal_state(raw: isize) -> ThermalState {
    match raw {
        0 => ThermalState::Nominal,
        1 => ThermalState::Fair,
        2 => ThermalState::Serious,
        3 => ThermalState::Critical,
        _ => ThermalState::Nominal,
    }
}

/// Maps Apple IOKit power source strings (`"AC Power"`, `"Battery Power"`, etc.) to
/// [`PowerSource`].
pub fn map_apple_power_source(raw: &str) -> PowerSource {
    if raw.eq_ignore_ascii_case("AC Power") {
        PowerSource::Ac
    } else if raw.eq_ignore_ascii_case("Battery Power") || raw.eq_ignore_ascii_case("UPS Power") {
        PowerSource::Battery
    } else {
        PowerSource::Unknown
    }
}

/// Maps Apple `SCNetworkInterfaceGetInterfaceType` strings (`"IEEE80211"`, `"Ethernet"`, `"WWAN"`)
/// to [`NetworkConnectivity`].
pub fn map_apple_interface_type(raw: &str) -> NetworkConnectivity {
    if raw.eq_ignore_ascii_case("IEEE80211") {
        NetworkConnectivity::Wifi
    } else if raw.eq_ignore_ascii_case("Ethernet") || raw.eq_ignore_ascii_case("Bridge") {
        NetworkConnectivity::Ethernet
    } else if raw.eq_ignore_ascii_case("WWAN")
        || raw.eq_ignore_ascii_case("Modem")
        || raw.eq_ignore_ascii_case("PPP")
    {
        NetworkConnectivity::Cellular
    } else {
        NetworkConnectivity::Unknown
    }
}

/// Maps Windows `MIB_IFROW.dwType` (`IF_TYPE_*`) interface constants to [`NetworkConnectivity`].
pub fn map_windows_if_type(if_type: u32) -> NetworkConnectivity {
    match if_type {
        71 => NetworkConnectivity::Wifi, // IF_TYPE_IEEE80211
        6 | 62 | 69 | 117 => NetworkConnectivity::Ethernet, // Ethernet / FastEther / Gigabit
        243 | 244 => NetworkConnectivity::Cellular, // IF_TYPE_WWANPP / IF_TYPE_WWANPP2
        _ => NetworkConnectivity::Unknown,
    }
}

/// Maps a Linux thermal zone millidegree Celsius temperature reading to [`ThermalState`].
pub fn map_millidegree_thermal(millic: i64) -> ThermalState {
    if millic >= 95_000 {
        ThermalState::Critical
    } else if millic >= 82_000 {
        ThermalState::Serious
    } else if millic >= 68_000 {
        ThermalState::Fair
    } else {
        ThermalState::Nominal
    }
}

/// Maps a Linux network interface name (`wlan0`, `enp0s3`, `eth0`, `wwan0`, etc.) to
/// [`NetworkConnectivity`].
pub fn classify_linux_iface(name: &str) -> NetworkConnectivity {
    if name.starts_with("wl") || name.starts_with("wifi") {
        NetworkConnectivity::Wifi
    } else if name.starts_with("ww") || name.starts_with("rmnet") || name.starts_with("ccmni") {
        NetworkConnectivity::Cellular
    } else if name.starts_with("eth") || name.starts_with("en") {
        NetworkConnectivity::Ethernet
    } else {
        NetworkConnectivity::Unknown
    }
}
