//! Linux FreeDesktop XDG Desktop Portal PermissionStore (`Lookup`) over pure-Rust Session D-Bus.

use ironside_core::os_capabilities::OsPermission;
#[cfg(target_os = "linux")]
use ironside_core::os_capabilities::{OsCapabilityResult, PermissionStatus};

use crate::desktop_services::dbus::DbusBodyEncoder;
#[cfg(target_os = "linux")]
use crate::desktop_services::dbus::SessionDbusConnection;

#[cfg(target_os = "linux")]
use super::map_xdg_portal_permission_values;

/// Maps an [`OsPermission`] to its FreeDesktop XDG Desktop Portal PermissionStore `(table, id)`.
pub fn xdg_portal_permission_target(
    permission: OsPermission,
) -> Option<(&'static str, &'static str)> {
    match permission {
        OsPermission::Camera => Some(("devices", "camera")),
        OsPermission::Microphone => Some(("devices", "microphone")),
        OsPermission::LocationWhenInUse | OsPermission::LocationAlways => {
            Some(("location", "location"))
        }
        OsPermission::Notifications => Some(("notifications", "notification")),
        OsPermission::Bluetooth => Some(("devices", "bluetooth")),
        OsPermission::Contacts => Some(("contacts", "contacts")),
        OsPermission::Files | OsPermission::Photos | OsPermission::Biometrics => None,
    }
}

/// Encodes `org.freedesktop.impl.portal.PermissionStore.Lookup(table, id)` (`ss`).
pub fn encode_portal_permission_lookup_body(table: &str, id: &str) -> Vec<u8> {
    let mut enc = DbusBodyEncoder::new();
    enc.push_string(table);
    enc.push_string(id);
    enc.into_bytes()
}

/// Decodes permission tokens from an XDG PermissionStore `Lookup` reply (`a{sas}v`).
///
/// When `app_id` is `Some(id)`, entries matching `id` (or empty wildcard `""`) are collected;
/// otherwise all entries in the returned dictionary are collected.
pub fn decode_portal_permission_values(body: &[u8], app_id: Option<&str>) -> Option<Vec<String>> {
    let dict_byte_len = u32::from_le_bytes(body.get(0..4)?.try_into().ok()?) as usize;
    let dict_start = 8usize; // array of `{sas}` dict entries starts on 8-byte boundary
    let dict_end = dict_start.checked_add(dict_byte_len)?;
    if dict_end > body.len() {
        return None;
    }

    let mut pos = dict_start;
    let mut tokens = Vec::new();
    while pos < dict_end {
        pos = (pos + 7) & !7;
        if pos >= dict_end {
            break;
        }
        let (entry_app, next_pos) = read_dbus_string(body, pos)?;
        let arr_len_pos = (next_pos + 3) & !3;
        let arr_byte_len =
            u32::from_le_bytes(body.get(arr_len_pos..arr_len_pos + 4)?.try_into().ok()?) as usize;
        let arr_start = arr_len_pos.checked_add(4)?;
        let arr_end = arr_start.checked_add(arr_byte_len)?;
        if arr_end > dict_end {
            return None;
        }
        let matches = match app_id {
            Some(target) => entry_app == target || entry_app.is_empty(),
            None => true,
        };
        let mut elem_pos = arr_start;
        while elem_pos < arr_end {
            let (tok, after) = read_dbus_string(body, elem_pos)?;
            if matches {
                tokens.push(tok);
            }
            elem_pos = after;
        }
        pos = arr_end;
    }
    Some(tokens)
}

fn read_dbus_string(buf: &[u8], offset: usize) -> Option<(String, usize)> {
    let pos = (offset + 3) & !3;
    let len = u32::from_le_bytes(buf.get(pos..pos + 4)?.try_into().ok()?) as usize;
    let start = pos.checked_add(4)?;
    let end = start.checked_add(len)?;
    let s = std::str::from_utf8(buf.get(start..end)?).ok()?.to_string();
    Some((s, end.checked_add(1)?))
}

#[cfg(target_os = "linux")]
pub fn query(permission: OsPermission) -> OsCapabilityResult<PermissionStatus> {
    if matches!(permission, OsPermission::Files | OsPermission::Photos) {
        return Ok(PermissionStatus::Granted);
    }
    let Some((table, id)) = xdg_portal_permission_target(permission) else {
        return Ok(PermissionStatus::NotDetermined);
    };

    let Ok(mut conn) = SessionDbusConnection::connect() else {
        return Ok(PermissionStatus::NotDetermined);
    };
    let payload = encode_portal_permission_lookup_body(table, id);
    let reply = conn.call(
        "org.freedesktop.impl.portal.PermissionStore",
        "/org/freedesktop/impl/portal/PermissionStore",
        "org.freedesktop.impl.portal.PermissionStore",
        "Lookup",
        "ss",
        &payload,
    );
    let Ok(body) = reply else {
        return Ok(PermissionStatus::NotDetermined);
    };
    let app_id = std::env::var("FLATPAK_ID").ok();
    let Some(values) = decode_portal_permission_values(&body, app_id.as_deref()) else {
        return Ok(PermissionStatus::NotDetermined);
    };
    Ok(map_xdg_portal_permission_values(&values))
}
