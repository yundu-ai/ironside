//! Zero-subprocess desktop OS dynamic permission probing and state machine (ADR-0035).
//!
//! - macOS: native ObjC runtime queries (`AVCaptureDevice`, `PHPhotoLibrary`,
//!   `CLLocationManager`, `CNContactStore`, `CBManager`, bundle-guarded `UNUserNotificationCenter`)
//! - Windows: `RegGetValueW` over HKLM/HKCU `CapabilityAccessManager\ConsentStore` and
//!   `PushNotifications\ToastEnabled`
//! - Linux: FreeDesktop XDG Desktop Portal PermissionStore (`Lookup`) over Session D-Bus

#[cfg(any(target_os = "linux", test))]
pub(crate) mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

use ironside_core::os_capabilities::{
    OsCapabilityError, OsCapabilityResult, OsPermission, PermissionRequest, PermissionStatus,
};

use super::biometrics::biometrics_availability;

/// Queries the current host OS authorization status for `permission` without spawning subprocesses.
pub fn permission_query(permission: OsPermission) -> OsCapabilityResult<PermissionStatus> {
    if permission == OsPermission::Biometrics {
        return Ok(match biometrics_availability() {
            Ok(avail) if avail.available && avail.enrolled => PermissionStatus::Granted,
            Ok(avail) if avail.available || avail.fallback_available => {
                PermissionStatus::NotDetermined
            }
            Ok(_) | Err(_) => PermissionStatus::Unsupported,
        });
    }

    #[cfg(target_os = "macos")]
    {
        macos::query(permission)
    }
    #[cfg(target_os = "windows")]
    {
        windows::query(permission)
    }
    #[cfg(target_os = "linux")]
    {
        linux::query(permission)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = permission;
        Ok(PermissionStatus::Unsupported)
    }
}

/// Evaluates a desktop permission request according to the deterministic authorization state
/// machine without spawning subprocesses.
pub fn permission_request(request: &PermissionRequest) -> OsCapabilityResult<PermissionStatus> {
    let status = permission_query(request.permission)?;
    match status {
        PermissionStatus::Granted | PermissionStatus::Limited => Ok(status),
        PermissionStatus::Restricted => Err(OsCapabilityError::Restricted),
        PermissionStatus::PermanentlyDenied => Err(OsCapabilityError::PermanentlyDenied),
        PermissionStatus::Denied => Err(OsCapabilityError::Denied),
        PermissionStatus::Unsupported => Err(OsCapabilityError::Unsupported),
        PermissionStatus::NotDetermined => Ok(PermissionStatus::NotDetermined),
    }
}

/// Maps Apple `AVAuthorizationStatus` / `CBManagerAuthorization` (`0..=3`) to [`PermissionStatus`].
pub fn map_apple_av_auth_status(raw: isize) -> PermissionStatus {
    match raw {
        0 => PermissionStatus::NotDetermined,
        1 => PermissionStatus::Restricted,
        2 => PermissionStatus::Denied,
        3 => PermissionStatus::Granted,
        _ => PermissionStatus::NotDetermined,
    }
}

/// Maps Apple `PHAuthorizationStatus` / `CNAuthorizationStatus` (`0..=4`) to [`PermissionStatus`].
pub fn map_apple_photos_auth_status(raw: isize) -> PermissionStatus {
    match raw {
        0 => PermissionStatus::NotDetermined,
        1 => PermissionStatus::Restricted,
        2 => PermissionStatus::Denied,
        3 => PermissionStatus::Granted,
        4 => PermissionStatus::Limited,
        _ => PermissionStatus::NotDetermined,
    }
}

/// Maps Apple `CLAuthorizationStatus` (`0..=4`) to [`PermissionStatus`].
pub fn map_apple_location_auth_status(raw: i32, always_required: bool) -> PermissionStatus {
    match raw {
        0 => PermissionStatus::NotDetermined,
        1 => PermissionStatus::Restricted,
        2 => PermissionStatus::Denied,
        3 => PermissionStatus::Granted,
        4 => {
            if always_required {
                PermissionStatus::Limited
            } else {
                PermissionStatus::Granted
            }
        }
        _ => PermissionStatus::NotDetermined,
    }
}

/// Maps Apple `UNAuthorizationStatus` (`0..=4`) to [`PermissionStatus`].
pub fn map_apple_notification_auth_status(raw: isize) -> PermissionStatus {
    match raw {
        0 => PermissionStatus::NotDetermined,
        1 => PermissionStatus::Denied,
        2 => PermissionStatus::Granted,
        3 | 4 => PermissionStatus::Limited,
        _ => PermissionStatus::NotDetermined,
    }
}

/// Maps Windows `CapabilityAccessManager\ConsentStore` string values to [`PermissionStatus`].
pub fn map_windows_consent_value(raw: &str) -> PermissionStatus {
    if raw.eq_ignore_ascii_case("Allow") {
        PermissionStatus::Granted
    } else if raw.eq_ignore_ascii_case("Deny") {
        PermissionStatus::Denied
    } else {
        PermissionStatus::NotDetermined
    }
}

/// Maps an [`OsPermission`] to its Windows `ConsentStore` subkey name when applicable.
pub fn windows_consent_subkey(permission: OsPermission) -> Option<&'static str> {
    match permission {
        OsPermission::Camera => Some("webcam"),
        OsPermission::Microphone => Some("microphone"),
        OsPermission::LocationWhenInUse | OsPermission::LocationAlways => Some("location"),
        OsPermission::Contacts => Some("contacts"),
        OsPermission::Photos => Some("picturesLibrary"),
        OsPermission::Files => Some("broadFileSystemAccess"),
        OsPermission::Bluetooth => Some("bluetoothSync"),
        OsPermission::Notifications | OsPermission::Biometrics => None,
    }
}

/// Maps FreeDesktop XDG Desktop Portal PermissionStore token slices to [`PermissionStatus`].
pub fn map_xdg_portal_permission_values(values: &[String]) -> PermissionStatus {
    if values
        .iter()
        .any(|v| v.eq_ignore_ascii_case("no") || v.eq_ignore_ascii_case("deny"))
    {
        return PermissionStatus::Denied;
    }
    if values.iter().any(|v| {
        v.eq_ignore_ascii_case("yes")
            || v.eq_ignore_ascii_case("allow")
            || v.eq_ignore_ascii_case("read")
            || v.eq_ignore_ascii_case("write")
    }) {
        return PermissionStatus::Granted;
    }
    PermissionStatus::NotDetermined
}
