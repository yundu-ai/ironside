//! Windows Win32 `Shell_NotifyIconW(NIM_DELETE)` notification cancellation (zero subprocesses).

#![allow(unsafe_code)]

use ironside_core::os_capabilities::OsCapabilityResult;
use windows_sys::Win32::UI::Shell::{NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW};

use super::parse_numeric_notification_id;

pub fn cancel(id: &str, resolved_os_id: Option<u32>) -> OsCapabilityResult<bool> {
    let Some(num) = resolved_os_id.or_else(|| parse_numeric_notification_id(id)) else {
        return Ok(false);
    };
    let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    data.cbSize = std::mem::size_of::<NOTIFYICONDATAW>() as u32;
    data.uID = num;
    let removed = unsafe { Shell_NotifyIconW(NIM_DELETE, &data) };
    Ok(removed != 0)
}
