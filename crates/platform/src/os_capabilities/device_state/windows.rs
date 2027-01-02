//! Windows zero-subprocess device state probe via Win32 `GetSystemPowerStatus` (`kernel32`)
//! and `GetBestInterface` + `GetIfEntry` (`iphlpapi`).

#![allow(unsafe_code)]

use ironside_core::os_capabilities::{
    DeviceStateSnapshot, NetworkConnectivity, OsCapabilityResult, PowerSource, ThermalState,
};

use super::map_windows_if_type;

const NO_ERROR: u32 = 0;
const ERROR_NETWORK_UNREACHABLE: u32 = 1231;
const ERROR_HOST_UNREACHABLE: u32 = 1232;
const IF_OPER_STATUS_CONNECTED: u32 = 4;

#[repr(C)]
#[derive(Default)]
struct SystemPowerStatus {
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
    system_status_flag: u8,
    battery_life_time: u32,
    battery_full_life_time: u32,
}

#[repr(C)]
struct MibIfRow {
    wsz_name: [u16; 256],
    dw_index: u32,
    dw_type: u32,
    dw_mtu: u32,
    dw_speed: u32,
    dw_phys_addr_len: u32,
    b_phys_addr: [u8; 8],
    dw_admin_status: u32,
    dw_oper_status: u32,
    dw_last_change: u32,
    dw_in_octets: u32,
    dw_in_ucast_pkts: u32,
    dw_in_nucast_pkts: u32,
    dw_in_discards: u32,
    dw_in_errors: u32,
    dw_in_unknown_protos: u32,
    dw_out_octets: u32,
    dw_out_ucast_pkts: u32,
    dw_out_nucast_pkts: u32,
    dw_out_discards: u32,
    dw_out_errors: u32,
    dw_out_qlen: u32,
    dw_descr_len: u32,
    b_descr: [u8; 256],
}

#[link(name = "kernel32")]
unsafe extern "system" {
    fn GetSystemPowerStatus(lp_system_power_status: *mut SystemPowerStatus) -> i32;
}

#[link(name = "iphlpapi")]
unsafe extern "system" {
    fn GetBestInterface(dw_dest_addr: u32, pdw_best_if_index: *mut u32) -> u32;
    fn GetIfEntry(p_if_row: *mut MibIfRow) -> u32;
}

fn probe_network() -> (NetworkConnectivity, bool) {
    let mut if_index: u32 = 0;
    // Pure local routing table lookup (no packets sent); IPv4 1.1.1.1 in network byte order.
    let rc = unsafe { GetBestInterface(0x0101_0101, &mut if_index) };
    if rc == ERROR_NETWORK_UNREACHABLE || rc == ERROR_HOST_UNREACHABLE {
        return (NetworkConnectivity::Offline, false);
    }
    if rc != NO_ERROR || if_index == 0 {
        return (NetworkConnectivity::Unknown, false);
    }

    let mut row: MibIfRow = unsafe { std::mem::zeroed() };
    row.dw_index = if_index;
    if unsafe { GetIfEntry(&mut row) } != NO_ERROR {
        return (NetworkConnectivity::Unknown, false);
    }
    if row.dw_oper_status < IF_OPER_STATUS_CONNECTED {
        return (NetworkConnectivity::Offline, false);
    }
    let kind = map_windows_if_type(row.dw_type);
    (kind, kind == NetworkConnectivity::Cellular)
}

pub fn snapshot() -> OsCapabilityResult<DeviceStateSnapshot> {
    let (network, network_metered) = probe_network();
    let mut status = SystemPowerStatus::default();
    let ok = unsafe { GetSystemPowerStatus(&mut status) };
    if ok == 0 {
        return Ok(DeviceStateSnapshot {
            network,
            network_metered,
            ..DeviceStateSnapshot::default()
        });
    }
    let charging = status.ac_line_status == 1 || (status.battery_flag & 8) != 0;
    let power_source = match status.ac_line_status {
        1 => PowerSource::Ac,
        0 => PowerSource::Battery,
        _ => PowerSource::Unknown,
    };
    let battery_level_percent = if status.battery_life_percent <= 100 {
        Some(status.battery_life_percent)
    } else {
        None
    };
    let low_power_mode = status.system_status_flag == 1;
    Ok(DeviceStateSnapshot {
        network,
        network_metered,
        battery_level_percent,
        charging,
        power_source,
        low_power_mode,
        thermal_state: ThermalState::Nominal,
    })
}
