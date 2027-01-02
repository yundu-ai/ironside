//! Zero-subprocess native desktop secure credential storage (ADR-0035).
//!
//! - macOS: `Security.framework` Keychain Services (`SecItemAdd` / `SecItemUpdate` /
//!   `SecItemCopyMatching` / `SecItemDelete`)
//! - Windows: Win32 DPAPI (`CryptProtectData` / `CryptUnprotectData`) + Credential Manager
//!   (`CredWriteW` / `CredReadW` / `CredDeleteW`)
//! - Linux: FreeDesktop Secret Service (`org.freedesktop.secrets`) over pure-Rust Session D-Bus

#[cfg(any(target_os = "linux", test))]
pub(crate) mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

use ironside_core::os_capabilities::{
    OsCapabilityError, OsCapabilityResult, SecureStorageEntry, SecureStorageKey,
};

/// Reads a credential from the host desktop OS secure storage.
pub fn secure_storage_get(key: &SecureStorageKey) -> OsCapabilityResult<Option<Vec<u8>>> {
    if !key.is_valid() {
        return Err(OsCapabilityError::InvalidInput);
    }
    #[cfg(target_os = "macos")]
    {
        macos::get(key)
    }
    #[cfg(target_os = "windows")]
    {
        windows::get(key)
    }
    #[cfg(target_os = "linux")]
    {
        linux::get(key)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        Err(OsCapabilityError::Unsupported)
    }
}

/// Writes or atomically updates a credential in the host desktop OS secure storage.
pub fn secure_storage_set(entry: &SecureStorageEntry) -> OsCapabilityResult<()> {
    if !entry.is_valid() {
        return Err(OsCapabilityError::InvalidInput);
    }
    #[cfg(target_os = "macos")]
    {
        macos::set(entry)
    }
    #[cfg(target_os = "windows")]
    {
        windows::set(entry)
    }
    #[cfg(target_os = "linux")]
    {
        linux::set(entry)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        Err(OsCapabilityError::Unsupported)
    }
}

/// Deletes a credential from the host desktop OS secure storage.
/// Returns `Ok(true)` if an entry existed and was deleted, `Ok(false)` if not found.
pub fn secure_storage_delete(key: &SecureStorageKey) -> OsCapabilityResult<bool> {
    if !key.is_valid() {
        return Err(OsCapabilityError::InvalidInput);
    }
    #[cfg(target_os = "macos")]
    {
        macos::delete(key)
    }
    #[cfg(target_os = "windows")]
    {
        windows::delete(key)
    }
    #[cfg(target_os = "linux")]
    {
        linux::delete(key)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_os = "linux")))]
    {
        Err(OsCapabilityError::Unsupported)
    }
}

/// Maps macOS Security.framework `OSStatus` error codes to [`OsCapabilityError`].
pub fn map_macos_sec_status(status: i32) -> OsCapabilityError {
    match status {
        -128 => OsCapabilityError::Cancelled, // errSecUserCanceled
        -25293 | -25308 => OsCapabilityError::Denied, // errSecAuthFailed | errSecInteractionNotAllowed
        -25291 => OsCapabilityError::Unavailable,     // errSecNotAvailable
        -50 => OsCapabilityError::InvalidInput,       // errSecParam
        other => OsCapabilityError::Internal(format!("macOS Keychain OSStatus={other}")),
    }
}

/// Formats the canonical Windows Credential Manager target identifier for `(service, account)`.
pub fn format_windows_credential_target(key: &SecureStorageKey) -> String {
    format!("ironside:{}/{}", key.service, key.account)
}

/// Maps Win32 `GetLastError()` codes from Credential Manager / DPAPI to [`OsCapabilityError`].
pub fn map_windows_security_error(code: u32) -> OsCapabilityError {
    match code {
        5 => OsCapabilityError::Denied,                // ERROR_ACCESS_DENIED
        87 => OsCapabilityError::InvalidInput,         // ERROR_INVALID_PARAMETER
        1223 => OsCapabilityError::Cancelled,          // ERROR_CANCELLED
        1312 | 1332 => OsCapabilityError::Unavailable, // ERROR_NO_SUCH_LOGON_SESSION
        other => OsCapabilityError::Internal(format!("Win32 security error code={other}")),
    }
}
