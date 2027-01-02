//! Windows native dynamic permission probing via Win32 Registry `CapabilityAccessManager`
//! ConsentStore (HKLM policy + HKCU user consent) and `PushNotifications` (zero subprocesses).

#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr;

use ironside_core::os_capabilities::{OsCapabilityResult, OsPermission, PermissionStatus};

use super::{map_windows_consent_value, windows_consent_subkey};

const HKEY_CURRENT_USER: isize = -2147483647; // 0x8000_0001
const HKEY_LOCAL_MACHINE: isize = -2147483646; // 0x8000_0002
const RRF_RT_REG_SZ: u32 = 0x0000_0002;
const RRF_RT_REG_DWORD: u32 = 0x0000_0010;
const ERROR_SUCCESS: i32 = 0;

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegGetValueW(
        hkey: isize,
        sub_key: *const u16,
        value: *const u16,
        flags: u32,
        pdw_type: *mut u32,
        pv_data: *mut c_void,
        pcb_data: *mut u32,
    ) -> i32;
}

fn to_wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn read_reg_string(hive: isize, subkey: &str, value_name: &str) -> Option<String> {
    let wide_key = to_wide_nul(subkey);
    let wide_val = to_wide_nul(value_name);
    let mut buf = [0u16; 64];
    let mut byte_len = (buf.len() * 2) as u32;
    let status = unsafe {
        RegGetValueW(
            hive,
            wide_key.as_ptr(),
            wide_val.as_ptr(),
            RRF_RT_REG_SZ,
            ptr::null_mut(),
            buf.as_mut_ptr().cast::<c_void>(),
            &mut byte_len,
        )
    };
    if status != ERROR_SUCCESS {
        return None;
    }
    let u16_len = ((byte_len as usize) / 2).min(buf.len());
    let trimmed: Vec<u16> = buf[..u16_len]
        .iter()
        .copied()
        .take_while(|&c| c != 0)
        .collect();
    Some(String::from_utf16_lossy(&trimmed))
}

fn read_reg_dword(hive: isize, subkey: &str, value_name: &str) -> Option<u32> {
    let wide_key = to_wide_nul(subkey);
    let wide_val = to_wide_nul(value_name);
    let mut value: u32 = 0;
    let mut byte_len = std::mem::size_of::<u32>() as u32;
    let status = unsafe {
        RegGetValueW(
            hive,
            wide_key.as_ptr(),
            wide_val.as_ptr(),
            RRF_RT_REG_DWORD,
            ptr::null_mut(),
            (&mut value as *mut u32).cast::<c_void>(),
            &mut byte_len,
        )
    };
    (status == ERROR_SUCCESS).then_some(value)
}

pub fn query(permission: OsPermission) -> OsCapabilityResult<PermissionStatus> {
    if permission == OsPermission::Notifications {
        let enabled = read_reg_dword(
            HKEY_CURRENT_USER,
            "Software\\Microsoft\\Windows\\CurrentVersion\\PushNotifications",
            "ToastEnabled",
        );
        return Ok(match enabled {
            Some(0) => PermissionStatus::Denied,
            _ => PermissionStatus::Granted,
        });
    }

    let Some(sub) = windows_consent_subkey(permission) else {
        return Ok(PermissionStatus::NotDetermined);
    };
    let key_path = format!(
        "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\CapabilityAccessManager\\ConsentStore\\{sub}"
    );

    // System / enterprise machine-wide policy takes precedence over per-user consent.
    if let Some(machine_val) = read_reg_string(HKEY_LOCAL_MACHINE, &key_path, "Value")
        && machine_val.eq_ignore_ascii_case("Deny")
    {
        return Ok(PermissionStatus::Restricted);
    }

    if let Some(user_val) = read_reg_string(HKEY_CURRENT_USER, &key_path, "Value") {
        return Ok(map_windows_consent_value(&user_val));
    }
    Ok(PermissionStatus::NotDetermined)
}
