//! Zero-subprocess native desktop local notification delivery and cancellation (ADR-0035).
//!
//! - macOS: `UNUserNotificationCenter` (bundle-guarded; zero external subprocesses)
//! - Windows: Win32 `Shell_NotifyIconW` (`NIF_INFO` / `NIM_DELETE`; zero external subprocesses)
//! - Linux: Pure-Rust Session D-Bus `org.freedesktop.Notifications` (`Notify` / `CloseNotification`)

#[cfg(any(target_os = "linux", test))]
pub(crate) mod linux;
#[cfg(target_os = "macos")]
mod macos;
pub(crate) mod registry;
#[cfg(target_os = "windows")]
mod windows;

#[cfg(test)]
mod tests;

use ironside_core::os_capabilities::{
    OsCapabilityError, OsCapabilityResult, OsNotificationReceipt, OsNotificationRequest,
    PushTokenResponse,
};

use crate::desktop_services::notify::{
    NotificationCloseEvent, NotificationCloseReason, NotificationSpec, dispatch_notification_close,
    send_desktop_notification_with_replaces_id,
};

use self::registry::global_registry;

/// Converts an [`OsNotificationRequest`] into a platform [`NotificationSpec`], forwarding all
/// WHATWG extended options (`badge`, `sound`/`silent`, `tag`, `icon`, `require_interaction`,
/// `custom_id`, `subtitle`, and `actions`).
pub(crate) fn build_notification_spec(request: &OsNotificationRequest) -> NotificationSpec {
    let mut spec = NotificationSpec::new(request.title.clone(), request.body.clone())
        .with_sound(request.sound)
        .with_silent(request.silent)
        .with_require_interaction(request.require_interaction);
    if let Some(sub) = request.subtitle.as_deref().filter(|s| !s.trim().is_empty()) {
        spec = spec.with_subtitle(sub);
    }
    if let Some(badge) = request.badge {
        spec = spec.with_badge(badge);
    }
    if let Some(tag) = request
        .tag
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        spec = spec.with_tag(tag);
    }
    if let Some(icon) = request
        .icon
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        spec = spec.with_icon(icon);
    }
    if let Some(cid) = request
        .id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        spec = spec.with_custom_id(cid);
    }
    for action in &request.actions {
        spec = spec.with_action(action.id.clone(), action.label.clone());
    }
    spec
}

pub(crate) fn send_with_backend(
    request: &OsNotificationRequest,
    backend_send: impl FnOnce(&NotificationSpec, u32) -> Result<u32, String>,
) -> OsCapabilityResult<OsNotificationReceipt> {
    if request.title.trim().is_empty() && request.body.trim().is_empty() {
        return Err(OsCapabilityError::InvalidInput);
    }
    for action in &request.actions {
        if action.id.trim().is_empty() || action.label.trim().is_empty() {
            return Err(OsCapabilityError::InvalidInput);
        }
    }

    let spec = build_notification_spec(request);
    let replaces_id = global_registry()
        .read()
        .map(|reg| reg.resolve_replaces_id(spec.custom_id.as_deref(), spec.tag.as_deref()))
        .unwrap_or(0);

    let os_id = backend_send(&spec, replaces_id).map_err(|err| map_notification_error(&err))?;

    if let Ok(mut reg) = global_registry().write() {
        reg.register(os_id, spec.custom_id.as_deref(), spec.tag.as_deref());
    }

    Ok(OsNotificationReceipt {
        id: spec.custom_id.unwrap_or_else(|| os_id.to_string()),
        delivered: true,
    })
}

/// Dispatches a native desktop local notification without spawning external subprocesses.
pub fn notification_send(
    request: &OsNotificationRequest,
) -> OsCapabilityResult<OsNotificationReceipt> {
    send_with_backend(request, send_desktop_notification_with_replaces_id)
}

pub(crate) fn cancel_with_backend(
    id: &str,
    backend_cancel: impl FnOnce(&str, Option<u32>, &[String]) -> OsCapabilityResult<bool>,
) -> OsCapabilityResult<bool> {
    let trimmed = id.trim();
    if trimmed.is_empty() {
        return Err(OsCapabilityError::InvalidInput);
    }

    let target = global_registry()
        .read()
        .map(|reg| reg.resolve_target(trimmed))
        .unwrap_or_else(|_| registry::ResolvedNotificationTarget {
            os_id: parse_numeric_notification_id(trimmed),
            aliases: vec![trimmed.to_string()],
        });

    let cancelled = backend_cancel(trimmed, target.os_id, &target.aliases)?;
    if cancelled {
        let removed_os_id = global_registry()
            .write()
            .ok()
            .and_then(|mut reg| reg.remove_by_key(trimmed))
            .or(target.os_id);
        if let Some(notification_id) = removed_os_id {
            dispatch_notification_close(NotificationCloseEvent {
                notification_id,
                reason: NotificationCloseReason::Cancelled,
            });
        }
    }
    Ok(cancelled)
}

/// Cancels a previously presented or pending desktop local notification without subprocesses.
pub fn notification_cancel(id: &str) -> OsCapabilityResult<bool> {
    cancel_with_backend(id, |trimmed, resolved_os_id, aliases| {
        #[cfg(target_os = "macos")]
        {
            macos::cancel(trimmed, resolved_os_id, aliases)
        }
        #[cfg(target_os = "windows")]
        {
            let _ = aliases;
            windows::cancel(trimmed, resolved_os_id)
        }
        #[cfg(target_os = "linux")]
        {
            let _ = aliases;
            linux::cancel(trimmed, resolved_os_id)
        }
        #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
        {
            let _ = (trimmed, resolved_os_id, aliases);
            Err(OsCapabilityError::Unsupported)
        }
    })
}

/// Desktop processes do not own a mobile push registration daemon; surfaces structured
/// [`OsCapabilityError::Unsupported`].
pub fn notification_request_push_token() -> OsCapabilityResult<PushTokenResponse> {
    Err(OsCapabilityError::Unsupported)
}

/// Parses a numeric notification identifier from either a plain integer (`"42"`) or the
/// Ironside-prefixed format (`"ironside-notify-42"`).
pub fn parse_numeric_notification_id(id: &str) -> Option<u32> {
    let trimmed = id.trim();
    let raw = trimmed.strip_prefix("ironside-notify-").unwrap_or(trimmed);
    raw.parse::<u32>().ok().filter(|&n| n > 0)
}

/// Maps low-level desktop notification backend error messages into structured
/// [`OsCapabilityError`] variants.
pub fn map_notification_error(msg: &str) -> OsCapabilityError {
    let lower = msg.to_ascii_lowercase();
    if lower.contains("cannot both be empty") || lower.contains("invalid") {
        OsCapabilityError::InvalidInput
    } else if lower.contains("denied") || lower.contains("authorization") && lower.contains("deny")
    {
        OsCapabilityError::Denied
    } else if lower.contains("unsupported") {
        OsCapabilityError::Unsupported
    } else if lower.contains("bundled .app")
        || lower.contains("not linked")
        || lower.contains("dbus_session_bus_address")
        || lower.contains("failed to connect")
        || lower.contains("unavailable")
        || lower.contains("returned null")
        || lower.contains("shell_notifyiconw")
    {
        OsCapabilityError::Unavailable
    } else {
        OsCapabilityError::Internal(msg.to_string())
    }
}
