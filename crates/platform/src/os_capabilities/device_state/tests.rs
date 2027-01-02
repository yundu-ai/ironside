use ironside_core::os_capabilities::{
    DeviceStateSnapshot, NetworkConnectivity, PowerSource, ThermalState,
};

use super::{
    DeviceStateWatcher, classify_linux_iface, device_state_snapshot, map_apple_interface_type,
    map_apple_power_source, map_apple_thermal_state, map_millidegree_thermal, map_windows_if_type,
};

#[test]
fn device_state_mappers_cover_macos_windows_and_linux() {
    assert_eq!(map_apple_thermal_state(0), ThermalState::Nominal);
    assert_eq!(map_apple_thermal_state(1), ThermalState::Fair);
    assert_eq!(map_apple_thermal_state(2), ThermalState::Serious);
    assert_eq!(map_apple_thermal_state(3), ThermalState::Critical);

    assert_eq!(map_apple_power_source("AC Power"), PowerSource::Ac);
    assert_eq!(
        map_apple_power_source("Battery Power"),
        PowerSource::Battery
    );
    assert_eq!(map_apple_power_source("Other"), PowerSource::Unknown);

    assert_eq!(
        map_apple_interface_type("IEEE80211"),
        NetworkConnectivity::Wifi
    );
    assert_eq!(
        map_apple_interface_type("Ethernet"),
        NetworkConnectivity::Ethernet
    );
    assert_eq!(
        map_apple_interface_type("WWAN"),
        NetworkConnectivity::Cellular
    );

    assert_eq!(map_windows_if_type(71), NetworkConnectivity::Wifi);
    assert_eq!(map_windows_if_type(6), NetworkConnectivity::Ethernet);
    assert_eq!(map_windows_if_type(243), NetworkConnectivity::Cellular);
    assert_eq!(map_windows_if_type(999), NetworkConnectivity::Unknown);

    assert_eq!(map_millidegree_thermal(55_000), ThermalState::Nominal);
    assert_eq!(map_millidegree_thermal(72_000), ThermalState::Fair);
    assert_eq!(map_millidegree_thermal(86_000), ThermalState::Serious);
    assert_eq!(map_millidegree_thermal(98_000), ThermalState::Critical);

    assert_eq!(classify_linux_iface("wlan0"), NetworkConnectivity::Wifi);
    assert_eq!(
        classify_linux_iface("enp3s0"),
        NetworkConnectivity::Ethernet
    );
    assert_eq!(classify_linux_iface("wwan0"), NetworkConnectivity::Cellular);
}

#[test]
fn device_state_watcher_emits_only_on_changes_and_probes_live_host() {
    let initial = DeviceStateSnapshot::default();
    let mut watcher = DeviceStateWatcher::with_initial(initial.clone());
    assert_eq!(watcher.current(), &initial);
    assert_eq!(watcher.apply_snapshot(initial), None);

    let degraded = DeviceStateSnapshot {
        network: NetworkConnectivity::Cellular,
        network_metered: true,
        battery_level_percent: Some(11),
        charging: false,
        power_source: PowerSource::Battery,
        low_power_mode: true,
        thermal_state: ThermalState::Serious,
    };
    let changed = watcher.apply_snapshot(degraded.clone());
    assert_eq!(changed, Some(degraded.clone()));
    assert!(watcher.current().should_throttle());
    assert_eq!(watcher.apply_snapshot(degraded), None);

    let live = device_state_snapshot().expect("live device state snapshot must not fail");
    assert!(live.battery_level_percent.is_none_or(|p| p <= 100));
}
