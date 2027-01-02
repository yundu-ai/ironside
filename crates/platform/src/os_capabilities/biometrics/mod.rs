//! Zero-subprocess desktop biometric availability probing and authentication (ADR-0035).
//!
//! - macOS: `LocalAuthentication.framework` (`LAContext` `canEvaluatePolicy:` / `evaluatePolicy:`)
//! - Windows: Windows Hello (`Windows.Security.Credentials.UI.UserConsentVerifier` via WinRT COM)
//! - Linux: System D-Bus `net.reactivated.Fprint` + Polkit (`org.freedesktop.PolicyKit1.Authority`)
//!   fallback

#[cfg(any(target_os = "linux", test))]
pub(crate) mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

use ironside_core::os_capabilities::{
    BiometricAuthRequest, BiometricAuthResult, BiometricAvailability, BiometricKind,
    OsCapabilityError, OsCapabilityResult,
};

/// Probes host OS biometric hardware availability and enrollment without spawning subprocesses.
pub fn biometrics_availability() -> OsCapabilityResult<BiometricAvailability> {
    #[cfg(target_os = "macos")]
    {
        macos::availability()
    }
    #[cfg(target_os = "windows")]
    {
        windows::availability()
    }
    #[cfg(target_os = "linux")]
    {
        linux::availability()
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        Ok(BiometricAvailability::unavailable(
            "biometrics unsupported on this target",
        ))
    }
}

/// Runs a host OS user-presence / biometric verification prompt without spawning subprocesses.
pub fn biometrics_authenticate(
    request: &BiometricAuthRequest,
) -> OsCapabilityResult<BiometricAuthResult> {
    if request.reason.trim().is_empty() {
        return Err(OsCapabilityError::InvalidInput);
    }
    #[cfg(target_os = "macos")]
    {
        macos::authenticate(request)
    }
    #[cfg(target_os = "windows")]
    {
        windows::authenticate(request)
    }
    #[cfg(target_os = "linux")]
    {
        linux::authenticate(request)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        let _ = request;
        Err(OsCapabilityError::Unsupported)
    }
}

/// Maps Apple `LAError` codes to [`OsCapabilityError`].
pub fn map_macos_la_error(code: isize) -> OsCapabilityError {
    match code {
        -1 => OsCapabilityError::Denied, // LAErrorAuthenticationFailed
        -2 | -3 | -4 | -9 => OsCapabilityError::Cancelled, // UserCancel | UserFallback | SystemCancel | AppCancel
        -5 | -6 | -7 | -11 => OsCapabilityError::Unavailable, // PasscodeNotSet | BiometryNotAvailable | BiometryNotEnrolled | NotInteractive
        -8 => OsCapabilityError::Restricted,                  // BiometryLockout
        other => OsCapabilityError::Internal(format!("LocalAuthentication LAError={other}")),
    }
}

/// Maps Apple `LABiometryType` integer codes to [`BiometricKind`].
pub fn map_macos_biometry_type(raw: isize) -> BiometricKind {
    match raw {
        1 => BiometricKind::Fingerprint, // LABiometryTypeTouchID
        2 => BiometricKind::Face,        // LABiometryTypeFaceID
        4 => BiometricKind::Iris,        // LABiometryTypeOpticID
        _ => BiometricKind::None,
    }
}

/// Maps WinRT `UserConsentVerifierAvailability` enum values (`0..=4`) to [`BiometricAvailability`].
pub fn map_windows_hello_availability(code: u32) -> BiometricAvailability {
    match code {
        0 => BiometricAvailability {
            available: true,
            enrolled: true,
            kind: BiometricKind::Multiple,
            fallback_available: true,
            reason: None,
        },
        1 => BiometricAvailability::unavailable("Windows Hello biometric device not present"),
        2 => BiometricAvailability::unavailable("Windows Hello not configured for current user"),
        3 => BiometricAvailability::unavailable("Windows Hello disabled by system policy"),
        4 => BiometricAvailability {
            available: false,
            enrolled: true,
            kind: BiometricKind::Multiple,
            fallback_available: false,
            reason: Some("Windows Hello biometric device is busy".to_string()),
        },
        other => BiometricAvailability::unavailable(format!(
            "unknown Windows Hello availability code={other}"
        )),
    }
}

/// Maps WinRT `UserConsentVerificationResult` enum values (`0..=6`) to [`OsCapabilityResult`].
pub fn map_windows_hello_verification_result(code: u32) -> OsCapabilityResult<BiometricAuthResult> {
    match code {
        0 => Ok(BiometricAuthResult {
            authenticated: true,
            used_kind: BiometricKind::Multiple,
        }),
        1 | 2 | 4 => Err(OsCapabilityError::Unavailable),
        3 => Err(OsCapabilityError::Restricted),
        5 => Err(OsCapabilityError::Denied),
        6 => Err(OsCapabilityError::Cancelled),
        other => Err(OsCapabilityError::Internal(format!(
            "unknown Windows Hello verification result code={other}"
        ))),
    }
}

/// Maps a Linux Polkit `CheckAuthorization` `(is_authorized, is_challenge, dismissed)` tuple to
/// [`OsCapabilityResult`].
pub fn map_polkit_check_result(
    is_authorized: bool,
    is_challenge: bool,
    dismissed: bool,
    used_kind: BiometricKind,
) -> OsCapabilityResult<BiometricAuthResult> {
    if is_authorized {
        return Ok(BiometricAuthResult {
            authenticated: true,
            used_kind,
        });
    }
    if dismissed {
        return Err(OsCapabilityError::Cancelled);
    }
    if is_challenge {
        return Err(OsCapabilityError::Unavailable);
    }
    Err(OsCapabilityError::Denied)
}
