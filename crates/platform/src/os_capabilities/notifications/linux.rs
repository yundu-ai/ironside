//! Linux pure-Rust Session D-Bus `org.freedesktop.Notifications.CloseNotification` cancellation.

#[cfg(target_os = "linux")]
use ironside_core::os_capabilities::{OsCapabilityError, OsCapabilityResult};

use crate::desktop_services::dbus::DbusBodyEncoder;
#[cfg(target_os = "linux")]
use crate::desktop_services::dbus::SessionDbusConnection;

#[cfg(target_os = "linux")]
use super::parse_numeric_notification_id;

/// Encodes `org.freedesktop.Notifications.CloseNotification(id: u32)` (`u`).
pub fn encode_close_notification_body(id: u32) -> Vec<u8> {
    let mut enc = DbusBodyEncoder::new();
    enc.push_u32(id);
    enc.into_bytes()
}

#[cfg(target_os = "linux")]
pub fn cancel(id: &str, resolved_os_id: Option<u32>) -> OsCapabilityResult<bool> {
    let Some(num) = resolved_os_id.or_else(|| parse_numeric_notification_id(id)) else {
        return Ok(false);
    };
    let mut conn = SessionDbusConnection::connect().map_err(|_| OsCapabilityError::Unavailable)?;
    let body = encode_close_notification_body(num);
    conn.call(
        "org.freedesktop.Notifications",
        "/org/freedesktop/Notifications",
        "org.freedesktop.Notifications",
        "CloseNotification",
        "u",
        &body,
    )
    .map(|_| true)
    .map_err(|_| OsCapabilityError::Unavailable)
}
