//! Windows zero-subprocess deep-link opening (`ShellExecuteW`) and per-user URL scheme
//! registration under `HKCU\Software\Classes\<scheme>` via Win32 `advapi32` Registry APIs.

#![allow(unsafe_code)]

use std::ffi::c_void;
use std::ptr;

use ironside_core::os_capabilities::{OsCapabilityError, OsCapabilityResult};

use crate::desktop_services::UrlSchemeRegistration;

const HKEY_CURRENT_USER: isize = -2147483647; // 0x8000_0001
const KEY_SET_VALUE: u32 = 0x0002;
const KEY_CREATE_SUB_KEY: u32 = 0x0004;
const REG_SZ: u32 = 1;
const ERROR_SUCCESS: i32 = 0;
const ERROR_ACCESS_DENIED: i32 = 5;

#[link(name = "shell32")]
unsafe extern "system" {
    fn ShellExecuteW(
        hwnd: *mut c_void,
        lp_operation: *const u16,
        lp_file: *const u16,
        lp_parameters: *const u16,
        lp_directory: *const u16,
        n_show_cmd: i32,
    ) -> isize;
}

#[link(name = "advapi32")]
unsafe extern "system" {
    fn RegCreateKeyExW(
        hkey: isize,
        lp_sub_key: *const u16,
        reserved: u32,
        lp_class: *const u16,
        dw_options: u32,
        sam_desired: u32,
        lp_security_attributes: *const c_void,
        phk_result: *mut isize,
        lpdw_disposition: *mut u32,
    ) -> i32;
    fn RegSetValueExW(
        hkey: isize,
        lp_value_name: *const u16,
        reserved: u32,
        dw_type: u32,
        lp_data: *const u8,
        cb_data: u32,
    ) -> i32;
    fn RegCloseKey(hkey: isize) -> i32;
}

struct RegKeyOwned(isize);

impl Drop for RegKeyOwned {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                let _ = RegCloseKey(self.0);
            }
        }
    }
}

fn to_wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

fn map_reg_error(status: i32) -> OsCapabilityError {
    if status == ERROR_ACCESS_DENIED {
        OsCapabilityError::Denied
    } else {
        OsCapabilityError::Internal(format!("Win32 registry error={status}"))
    }
}

fn set_reg_sz(hkey: isize, name: Option<&str>, value: &str) -> OsCapabilityResult<()> {
    let wide_name = name.map(to_wide_nul);
    let wide_val = to_wide_nul(value);
    let byte_len =
        u32::try_from(wide_val.len() * 2).map_err(|_| OsCapabilityError::InvalidInput)?;
    let status = unsafe {
        RegSetValueExW(
            hkey,
            wide_name.as_ref().map_or(ptr::null(), |v| v.as_ptr()),
            0,
            REG_SZ,
            wide_val.as_ptr().cast::<u8>(),
            byte_len,
        )
    };
    if status == ERROR_SUCCESS {
        Ok(())
    } else {
        Err(map_reg_error(status))
    }
}

fn create_hkcu_key(subkey: &str) -> OsCapabilityResult<RegKeyOwned> {
    let wide = to_wide_nul(subkey);
    let mut handle: isize = 0;
    let status = unsafe {
        RegCreateKeyExW(
            HKEY_CURRENT_USER,
            wide.as_ptr(),
            0,
            ptr::null(),
            0,
            KEY_SET_VALUE | KEY_CREATE_SUB_KEY,
            ptr::null(),
            &mut handle,
            ptr::null_mut(),
        )
    };
    if status != ERROR_SUCCESS {
        return Err(map_reg_error(status));
    }
    Ok(RegKeyOwned(handle))
}

pub fn open_url(url: &str) -> OsCapabilityResult<bool> {
    let op = to_wide_nul("open");
    let target = to_wide_nul(url);
    let rc = unsafe {
        ShellExecuteW(
            ptr::null_mut(),
            op.as_ptr(),
            target.as_ptr(),
            ptr::null(),
            ptr::null(),
            1,
        )
    };
    Ok(rc > 32)
}

pub fn register_scheme(reg: &UrlSchemeRegistration) -> OsCapabilityResult<()> {
    let scheme = reg.scheme.to_ascii_lowercase();
    let root_path = format!("Software\\Classes\\{scheme}");
    let root = create_hkcu_key(&root_path)?;
    set_reg_sz(root.0, None, &format!("URL:{} Protocol", reg.app_name))?;
    set_reg_sz(root.0, Some("URL Protocol"), "")?;

    let icon_key = create_hkcu_key(&format!("{root_path}\\DefaultIcon"))?;
    set_reg_sz(icon_key.0, None, &format!("{},0", reg.executable_path))?;

    let cmd_key = create_hkcu_key(&format!("{root_path}\\shell\\open\\command"))?;
    set_reg_sz(
        cmd_key.0,
        None,
        &format!("\"{}\" \"%1\"", reg.executable_path),
    )?;
    Ok(())
}
