//! macOS zero-subprocess device state probe via `NSProcessInfo`, `IOKit`, `CoreFoundation`, and
//! `SystemConfiguration`.

#![allow(unsafe_code)]

use std::ffi::{CStr, c_char, c_void};
use std::ptr;

use ironside_core::os_capabilities::{
    DeviceStateSnapshot, NetworkConnectivity, OsCapabilityResult, PowerSource, ThermalState,
};
use objc2::msg_send;
use objc2::rc::autoreleasepool;
use objc2::runtime::{AnyClass, AnyObject, Bool};

use super::{map_apple_interface_type, map_apple_power_source, map_apple_thermal_state};

type CFTypeRef = *const c_void;
type CFAllocatorRef = *const c_void;
type CFStringRef = *const c_void;
type CFArrayRef = *const c_void;
type CFDictionaryRef = *const c_void;

const K_CF_STRING_ENCODING_UTF8: u32 = 0x0800_0100;
const K_CF_NUMBER_SINT32_TYPE: isize = 3;
const K_SC_REACHABLE: u32 = 1 << 1;
const K_SC_CONN_REQUIRED: u32 = 1 << 2;
const K_SC_IS_WWAN: u32 = 1 << 18;

#[repr(C)]
struct SockAddrIn {
    sin_len: u8,
    sin_family: u8,
    sin_port: u16,
    sin_addr: u32,
    sin_zero: [u8; 8],
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFAllocatorDefault: CFAllocatorRef;

    fn CFRelease(cf: CFTypeRef);
    fn CFGetTypeID(cf: CFTypeRef) -> usize;
    fn CFStringGetTypeID() -> usize;
    fn CFBooleanGetTypeID() -> usize;
    fn CFNumberGetTypeID() -> usize;
    fn CFDictionaryGetTypeID() -> usize;

    fn CFStringCreateWithBytes(
        alloc: CFAllocatorRef,
        bytes: *const u8,
        num_bytes: isize,
        encoding: u32,
        is_external_representation: u8,
    ) -> CFStringRef;
    fn CFStringGetCString(
        the_string: CFStringRef,
        buffer: *mut c_char,
        buffer_size: isize,
        encoding: u32,
    ) -> u8;
    fn CFBooleanGetValue(boolean: CFTypeRef) -> u8;
    fn CFNumberGetValue(number: CFTypeRef, the_type: isize, value_ptr: *mut c_void) -> u8;
    fn CFArrayGetCount(the_array: CFArrayRef) -> isize;
    fn CFArrayGetValueAtIndex(the_array: CFArrayRef, idx: isize) -> CFTypeRef;
    fn CFDictionaryGetValue(the_dict: CFDictionaryRef, key: CFTypeRef) -> CFTypeRef;
}

#[link(name = "IOKit", kind = "framework")]
unsafe extern "C" {
    fn IOPSCopyPowerSourcesInfo() -> CFTypeRef;
    fn IOPSCopyPowerSourcesList(blob: CFTypeRef) -> CFArrayRef;
    fn IOPSGetPowerSourceDescription(blob: CFTypeRef, ps: CFTypeRef) -> CFDictionaryRef;
    fn IOPSGetProvidingPowerSourceType(snapshot: CFTypeRef) -> CFStringRef;
}

#[link(name = "SystemConfiguration", kind = "framework")]
unsafe extern "C" {
    fn SCNetworkReachabilityCreateWithAddress(
        allocator: CFAllocatorRef,
        address: *const SockAddrIn,
    ) -> CFTypeRef;
    fn SCNetworkReachabilityGetFlags(target: CFTypeRef, flags: *mut u32) -> u8;
    fn SCDynamicStoreCreate(
        allocator: CFAllocatorRef,
        name: CFStringRef,
        callout: *const c_void,
        context: *const c_void,
    ) -> CFTypeRef;
    fn SCDynamicStoreCopyValue(store: CFTypeRef, key: CFStringRef) -> CFTypeRef;
    fn SCNetworkInterfaceCopyAll() -> CFArrayRef;
    fn SCNetworkInterfaceGetBSDName(interface: CFTypeRef) -> CFStringRef;
    fn SCNetworkInterfaceGetInterfaceType(interface: CFTypeRef) -> CFStringRef;
}

struct CfOwned(CFTypeRef);

impl Drop for CfOwned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { CFRelease(self.0) };
        }
    }
}

fn cf_str(s: &str) -> Option<CfOwned> {
    let raw = unsafe {
        CFStringCreateWithBytes(
            kCFAllocatorDefault,
            s.as_ptr(),
            s.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
            0,
        )
    };
    if raw.is_null() {
        None
    } else {
        Some(CfOwned(raw))
    }
}

fn cf_to_string(val: CFTypeRef) -> Option<String> {
    if val.is_null() || unsafe { CFGetTypeID(val) != CFStringGetTypeID() } {
        return None;
    }
    let mut buf = [0i8; 256];
    let ok = unsafe {
        CFStringGetCString(
            val,
            buf.as_mut_ptr(),
            buf.len() as isize,
            K_CF_STRING_ENCODING_UTF8,
        )
    };
    if ok == 0 {
        return None;
    }
    let cstr = unsafe { CStr::from_ptr(buf.as_ptr()) };
    cstr.to_str().ok().map(str::to_string)
}

fn cf_to_bool(val: CFTypeRef) -> Option<bool> {
    if val.is_null() || unsafe { CFGetTypeID(val) != CFBooleanGetTypeID() } {
        return None;
    }
    Some(unsafe { CFBooleanGetValue(val) != 0 })
}

fn cf_to_i32(val: CFTypeRef) -> Option<i32> {
    if val.is_null() || unsafe { CFGetTypeID(val) != CFNumberGetTypeID() } {
        return None;
    }
    let mut out: i32 = 0;
    let ok = unsafe {
        CFNumberGetValue(
            val,
            K_CF_NUMBER_SINT32_TYPE,
            (&mut out as *mut i32).cast::<c_void>(),
        )
    };
    (ok != 0).then_some(out)
}

fn dict_value(dict: CFDictionaryRef, key: &str) -> CFTypeRef {
    let Some(k) = cf_str(key) else {
        return ptr::null();
    };
    unsafe { CFDictionaryGetValue(dict, k.0) }
}

fn probe_process_info() -> (bool, ThermalState) {
    autoreleasepool(|_| unsafe {
        match AnyClass::get(c"NSProcessInfo") {
            Some(cls) => {
                let info: *mut AnyObject = msg_send![cls, processInfo];
                if info.is_null() {
                    (false, map_apple_thermal_state(0))
                } else {
                    let low: Bool = msg_send![info, isLowPowerModeEnabled];
                    let thermal: isize = msg_send![info, thermalState];
                    (low.as_bool(), map_apple_thermal_state(thermal))
                }
            }
            None => (false, map_apple_thermal_state(0)),
        }
    })
}

fn probe_power_sources() -> (Option<u8>, bool, PowerSource) {
    let blob_raw = unsafe { IOPSCopyPowerSourcesInfo() };
    if blob_raw.is_null() {
        return (None, true, PowerSource::Unknown);
    }
    let blob = CfOwned(blob_raw);
    let provider_str = cf_to_string(unsafe { IOPSGetProvidingPowerSourceType(blob.0) });
    let mut power_source = provider_str
        .as_deref()
        .map(map_apple_power_source)
        .unwrap_or(PowerSource::Unknown);
    let mut charging = power_source == PowerSource::Ac;
    let mut battery_pct = None;

    let list_raw = unsafe { IOPSCopyPowerSourcesList(blob.0) };
    if list_raw.is_null() {
        return (battery_pct, charging, power_source);
    }
    let list = CfOwned(list_raw);
    let count = unsafe { CFArrayGetCount(list.0) };
    if count <= 0 {
        if power_source == PowerSource::Unknown {
            power_source = PowerSource::Ac;
        }
        return (None, true, power_source);
    }

    for idx in 0..count {
        let item = unsafe { CFArrayGetValueAtIndex(list.0, idx) };
        if item.is_null() {
            continue;
        }
        let desc = unsafe { IOPSGetPowerSourceDescription(blob.0, item) };
        if desc.is_null() {
            continue;
        }
        if let (Some(cur), Some(max)) = (
            cf_to_i32(dict_value(desc, "Current Capacity")),
            cf_to_i32(dict_value(desc, "Max Capacity")),
        ) && max > 0
        {
            let pct = ((i64::from(cur.clamp(0, max)) * 100) / i64::from(max)).clamp(0, 100) as u8;
            battery_pct = Some(pct);
        }
        if let Some(state) = cf_to_string(dict_value(desc, "Power Source State")) {
            power_source = map_apple_power_source(&state);
        }
        if let Some(is_chg) = cf_to_bool(dict_value(desc, "Is Charging")) {
            charging = is_chg || (power_source == PowerSource::Ac && battery_pct == Some(100));
        } else {
            charging = power_source == PowerSource::Ac;
        }
        break;
    }

    (battery_pct, charging, power_source)
}

fn probe_primary_interface_kind() -> NetworkConnectivity {
    let Some(name) = cf_str("ironside-net-probe") else {
        return NetworkConnectivity::Unknown;
    };
    let store_raw =
        unsafe { SCDynamicStoreCreate(kCFAllocatorDefault, name.0, ptr::null(), ptr::null()) };
    if store_raw.is_null() {
        return NetworkConnectivity::Unknown;
    }
    let store = CfOwned(store_raw);

    let primary_bsd = ["State:/Network/Global/IPv4", "State:/Network/Global/IPv6"]
        .into_iter()
        .find_map(|key| {
            let cf_key = cf_str(key)?;
            let val_raw = unsafe { SCDynamicStoreCopyValue(store.0, cf_key.0) };
            if val_raw.is_null() {
                return None;
            }
            let val = CfOwned(val_raw);
            if unsafe { CFGetTypeID(val.0) != CFDictionaryGetTypeID() } {
                return None;
            }
            cf_to_string(dict_value(val.0, "PrimaryInterface"))
        });

    let Some(primary_bsd) = primary_bsd else {
        return NetworkConnectivity::Unknown;
    };

    let ifaces_raw = unsafe { SCNetworkInterfaceCopyAll() };
    if ifaces_raw.is_null() {
        return NetworkConnectivity::Unknown;
    }
    let ifaces = CfOwned(ifaces_raw);
    let count = unsafe { CFArrayGetCount(ifaces.0) };
    for idx in 0..count {
        let iface = unsafe { CFArrayGetValueAtIndex(ifaces.0, idx) };
        if iface.is_null() {
            continue;
        }
        let bsd = cf_to_string(unsafe { SCNetworkInterfaceGetBSDName(iface) });
        if bsd.as_deref() == Some(primary_bsd.as_str()) {
            let kind_str = cf_to_string(unsafe { SCNetworkInterfaceGetInterfaceType(iface) });
            return kind_str
                .as_deref()
                .map(map_apple_interface_type)
                .unwrap_or(NetworkConnectivity::Unknown);
        }
    }
    NetworkConnectivity::Unknown
}

fn probe_network() -> (NetworkConnectivity, bool) {
    let addr = SockAddrIn {
        sin_len: std::mem::size_of::<SockAddrIn>() as u8,
        sin_family: 2, // AF_INET
        sin_port: 0,
        sin_addr: 0,
        sin_zero: [0; 8],
    };
    let target_raw = unsafe { SCNetworkReachabilityCreateWithAddress(kCFAllocatorDefault, &addr) };
    if target_raw.is_null() {
        return (NetworkConnectivity::Unknown, false);
    }
    let target = CfOwned(target_raw);
    let mut flags: u32 = 0;
    let ok = unsafe { SCNetworkReachabilityGetFlags(target.0, &mut flags) };
    if ok == 0 {
        return (NetworkConnectivity::Unknown, false);
    }
    let reachable = (flags & K_SC_REACHABLE) != 0 && (flags & K_SC_CONN_REQUIRED) == 0;
    if !reachable {
        return (NetworkConnectivity::Offline, false);
    }
    if (flags & K_SC_IS_WWAN) != 0 {
        return (NetworkConnectivity::Cellular, true);
    }
    let kind = probe_primary_interface_kind();
    (kind, kind == NetworkConnectivity::Cellular)
}

pub fn snapshot() -> OsCapabilityResult<DeviceStateSnapshot> {
    let (low_power_mode, thermal_state) = probe_process_info();
    let (battery_level_percent, charging, power_source) = probe_power_sources();
    let (network, network_metered) = probe_network();

    Ok(DeviceStateSnapshot {
        network,
        network_metered,
        battery_level_percent,
        charging,
        power_source,
        low_power_mode,
        thermal_state,
    })
}
