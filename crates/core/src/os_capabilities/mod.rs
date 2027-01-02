//! Unified six-platform native OS capabilities protocol (ADR-0035).
//!
//! This layer defines zero-SDK, serializable request/response DTOs, explicit structured error
//! codes, standard `os.*` capability namespaces, default risk tiers, the [`OsCapabilityHost`]
//! trait, and the deterministic headless [`MemoryOsCapabilities`] double.

mod memory;
#[cfg(test)]
mod tests;
mod types;

use std::fmt;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use crate::agent::ActionRisk;

pub use memory::MemoryOsCapabilities;
pub use types::{
    BiometricAuthRequest, BiometricAuthResult, BiometricAvailability, BiometricKind,
    ClipboardFormat, ClipboardImagePayload, ClipboardPayload, DeepLinkRecord, DeviceStateSnapshot,
    FileFilterSpec, FilePickerRequest, MediaKind, MediaPickerRequest, NetworkConnectivity,
    OsNotificationAction, OsNotificationReceipt, OsNotificationRequest, OsPermission,
    PermissionRequest, PermissionStatus, PickedItem, PowerSource, PushTokenResponse,
    SaveFileRequest, SchemeRegistrationRequest, SecureStorageEntry, SecureStorageKey, ShareRequest,
    ShareResult, ThermalState,
};

// ---------------------------------------------------------------------------
// Standard `os.*` Capability Namespace Constants
// ---------------------------------------------------------------------------

pub const CAP_SECURE_STORAGE_READ: &str = "os.secure_storage.read";
pub const CAP_SECURE_STORAGE_WRITE: &str = "os.secure_storage.write";
pub const CAP_PERMISSION_QUERY: &str = "os.permission.query";
pub const CAP_PERMISSION_REQUEST: &str = "os.permission.request";
pub const CAP_BIOMETRICS_AUTHENTICATE: &str = "os.biometrics.authenticate";
pub const CAP_NOTIFICATION_SEND: &str = "os.notification.send";
pub const CAP_SHARE: &str = "os.share";
pub const CAP_PICKER_OPEN: &str = "os.picker.open";
pub const CAP_DEEPLINK_OPEN: &str = "os.deeplink.open";
pub const CAP_CLIPBOARD_READ: &str = "os.clipboard.read";
pub const CAP_CLIPBOARD_WRITE: &str = "os.clipboard.write";
pub const CAP_DEVICE_OBSERVE: &str = "os.device.observe";

/// Complete list of standard `os.*` capabilities across all 8 OS capability domains.
pub const ALL_OS_CAPABILITIES: &[&str] = &[
    CAP_SECURE_STORAGE_READ,
    CAP_SECURE_STORAGE_WRITE,
    CAP_PERMISSION_QUERY,
    CAP_PERMISSION_REQUEST,
    CAP_BIOMETRICS_AUTHENTICATE,
    CAP_NOTIFICATION_SEND,
    CAP_SHARE,
    CAP_PICKER_OPEN,
    CAP_DEEPLINK_OPEN,
    CAP_CLIPBOARD_READ,
    CAP_CLIPBOARD_WRITE,
    CAP_DEVICE_OBSERVE,
];

/// Logical grouping of the eight cross-platform native OS capability domains.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum OsCapabilityDomain {
    SecureStorage,
    Permissions,
    Biometrics,
    Notifications,
    ShareAndPicker,
    DeepLink,
    Clipboard,
    DeviceState,
}

/// Maps a standard `os.*` capability identifier to its default [`ActionRisk`] tier.
///
/// High-sensitivity operations (reading/writing credentials, prompting sensitive permissions,
/// biometrics, system sharing, external deep links, and reading clipboard payloads) default to
/// `Destructive` or `External` so governance policies can gate them behind explicit approval.
pub fn default_capability_risk(capability: &str) -> Option<ActionRisk> {
    match capability {
        CAP_PERMISSION_QUERY | CAP_DEVICE_OBSERVE => Some(ActionRisk::Read),
        CAP_NOTIFICATION_SEND | CAP_PICKER_OPEN | CAP_CLIPBOARD_WRITE => Some(ActionRisk::Write),
        CAP_SECURE_STORAGE_WRITE => Some(ActionRisk::Destructive),
        CAP_SECURE_STORAGE_READ
        | CAP_PERMISSION_REQUEST
        | CAP_BIOMETRICS_AUTHENTICATE
        | CAP_SHARE
        | CAP_DEEPLINK_OPEN
        | CAP_CLIPBOARD_READ => Some(ActionRisk::External),
        _ => None,
    }
}

/// Returns `true` when `capability` defaults to a high-sensitivity risk tier
/// (`Destructive` or `External`).
pub fn is_high_sensitivity_capability(capability: &str) -> bool {
    default_capability_risk(capability).is_some_and(|risk| risk >= ActionRisk::Destructive)
}

/// Resolves the [`OsCapabilityDomain`] for a standard `os.*` capability identifier.
pub fn capability_domain(capability: &str) -> Option<OsCapabilityDomain> {
    match capability {
        CAP_SECURE_STORAGE_READ | CAP_SECURE_STORAGE_WRITE => {
            Some(OsCapabilityDomain::SecureStorage)
        }
        CAP_PERMISSION_QUERY | CAP_PERMISSION_REQUEST => Some(OsCapabilityDomain::Permissions),
        CAP_BIOMETRICS_AUTHENTICATE => Some(OsCapabilityDomain::Biometrics),
        CAP_NOTIFICATION_SEND => Some(OsCapabilityDomain::Notifications),
        CAP_SHARE | CAP_PICKER_OPEN => Some(OsCapabilityDomain::ShareAndPicker),
        CAP_DEEPLINK_OPEN => Some(OsCapabilityDomain::DeepLink),
        CAP_CLIPBOARD_READ | CAP_CLIPBOARD_WRITE => Some(OsCapabilityDomain::Clipboard),
        CAP_DEVICE_OBSERVE => Some(OsCapabilityDomain::DeviceState),
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// Structured Error Model
// ---------------------------------------------------------------------------

/// Structured, platform-agnostic error codes returned by [`OsCapabilityHost`] operations.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(tag = "code", content = "detail", rename_all = "snake_case")]
pub enum OsCapabilityError {
    /// Denied by user choice or host authorization policy.
    Denied,
    /// Blocked by OS enterprise/parental/sandbox restriction.
    Restricted,
    /// User denied permission permanently; requires manual change in OS settings.
    PermanentlyDenied,
    /// User dismissed or cancelled an interactive prompt/dialog.
    Cancelled,
    /// Capability exists on this OS but hardware/service is currently unavailable or not enrolled.
    Unavailable,
    /// Capability or specific modality is not supported on the current OS/target.
    Unsupported,
    /// Caller supplied invalid, empty, or malformed input parameters.
    InvalidInput,
    /// Underlying OS API failure with sanitized diagnostic detail.
    Internal(String),
}

impl OsCapabilityError {
    /// Stable snake_case machine-readable error code for logs and wire protocols.
    pub const fn code(&self) -> &'static str {
        match self {
            Self::Denied => "denied",
            Self::Restricted => "restricted",
            Self::PermanentlyDenied => "permanently_denied",
            Self::Cancelled => "cancelled",
            Self::Unavailable => "unavailable",
            Self::Unsupported => "unsupported",
            Self::InvalidInput => "invalid_input",
            Self::Internal(_) => "internal",
        }
    }
}

impl fmt::Display for OsCapabilityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Denied => write!(f, "os capability denied"),
            Self::Restricted => write!(f, "os capability restricted by system policy"),
            Self::PermanentlyDenied => {
                write!(
                    f,
                    "os capability permanently denied; user must enable in OS settings"
                )
            }
            Self::Cancelled => write!(f, "os capability operation cancelled by user"),
            Self::Unavailable => write!(f, "os capability currently unavailable"),
            Self::Unsupported => write!(f, "os capability unsupported on this platform"),
            Self::InvalidInput => write!(f, "invalid input for os capability"),
            Self::Internal(detail) => write!(f, "os capability internal error: {detail}"),
        }
    }
}

impl std::error::Error for OsCapabilityError {}

pub type OsCapabilityResult<T> = Result<T, OsCapabilityError>;

// ---------------------------------------------------------------------------
// Unified Host Trait
// ---------------------------------------------------------------------------

/// Platform-agnostic synchronous contract covering all eight native OS capability domains.
///
/// Default method implementations return [`OsCapabilityError::Unsupported`] so partial platform
/// adapters can land capabilities incrementally without panicking.
pub trait OsCapabilityHost: Send + Sync {
    // 1. SecureStorage
    fn secure_storage_get(&self, _key: &SecureStorageKey) -> OsCapabilityResult<Option<Vec<u8>>> {
        Err(OsCapabilityError::Unsupported)
    }

    fn secure_storage_set(&self, _entry: &SecureStorageEntry) -> OsCapabilityResult<()> {
        Err(OsCapabilityError::Unsupported)
    }

    fn secure_storage_delete(&self, _key: &SecureStorageKey) -> OsCapabilityResult<bool> {
        Err(OsCapabilityError::Unsupported)
    }

    fn secure_storage_has(&self, key: &SecureStorageKey) -> OsCapabilityResult<bool> {
        self.secure_storage_get(key).map(|value| value.is_some())
    }

    // 2. Permissions
    fn permission_query(&self, _permission: OsPermission) -> OsCapabilityResult<PermissionStatus> {
        Err(OsCapabilityError::Unsupported)
    }

    fn permission_request(
        &self,
        _request: &PermissionRequest,
    ) -> OsCapabilityResult<PermissionStatus> {
        Err(OsCapabilityError::Unsupported)
    }

    // 3. Biometrics
    fn biometrics_availability(&self) -> OsCapabilityResult<BiometricAvailability> {
        Err(OsCapabilityError::Unsupported)
    }

    fn biometrics_authenticate(
        &self,
        _request: &BiometricAuthRequest,
    ) -> OsCapabilityResult<BiometricAuthResult> {
        Err(OsCapabilityError::Unsupported)
    }

    // 4. Notifications
    fn notification_send(
        &self,
        _request: &OsNotificationRequest,
    ) -> OsCapabilityResult<OsNotificationReceipt> {
        Err(OsCapabilityError::Unsupported)
    }

    fn notification_cancel(&self, _id: &str) -> OsCapabilityResult<bool> {
        Err(OsCapabilityError::Unsupported)
    }

    fn notification_request_push_token(&self) -> OsCapabilityResult<PushTokenResponse> {
        Err(OsCapabilityError::Unsupported)
    }

    // 5. ShareAndPicker
    fn share(&self, _request: &ShareRequest) -> OsCapabilityResult<ShareResult> {
        Err(OsCapabilityError::Unsupported)
    }

    fn pick_files(&self, _request: &FilePickerRequest) -> OsCapabilityResult<Vec<PickedItem>> {
        Err(OsCapabilityError::Unsupported)
    }

    fn pick_media(&self, _request: &MediaPickerRequest) -> OsCapabilityResult<Vec<PickedItem>> {
        Err(OsCapabilityError::Unsupported)
    }

    fn save_file(&self, _request: &SaveFileRequest) -> OsCapabilityResult<Option<PickedItem>> {
        Err(OsCapabilityError::Unsupported)
    }

    // 6. DeepLink
    fn deeplink_initial_links(&self) -> OsCapabilityResult<Vec<DeepLinkRecord>> {
        Err(OsCapabilityError::Unsupported)
    }

    fn deeplink_open_url(&self, _url: &str) -> OsCapabilityResult<bool> {
        Err(OsCapabilityError::Unsupported)
    }

    fn deeplink_register_scheme(
        &self,
        _request: &SchemeRegistrationRequest,
    ) -> OsCapabilityResult<()> {
        Err(OsCapabilityError::Unsupported)
    }

    // 7. Clipboard
    fn clipboard_read(
        &self,
        _format: ClipboardFormat,
    ) -> OsCapabilityResult<Option<ClipboardPayload>> {
        Err(OsCapabilityError::Unsupported)
    }

    fn clipboard_write(&self, _payload: &ClipboardPayload) -> OsCapabilityResult<()> {
        Err(OsCapabilityError::Unsupported)
    }

    // 8. DeviceState
    fn device_state_snapshot(&self) -> OsCapabilityResult<DeviceStateSnapshot> {
        Err(OsCapabilityError::Unsupported)
    }
}

macro_rules! delegate_os_capability_host {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl<T: OsCapabilityHost + ?Sized> OsCapabilityHost for $ty {
                fn secure_storage_get(&self, key: &SecureStorageKey) -> OsCapabilityResult<Option<Vec<u8>>> {
                    (**self).secure_storage_get(key)
                }
                fn secure_storage_set(&self, entry: &SecureStorageEntry) -> OsCapabilityResult<()> {
                    (**self).secure_storage_set(entry)
                }
                fn secure_storage_delete(&self, key: &SecureStorageKey) -> OsCapabilityResult<bool> {
                    (**self).secure_storage_delete(key)
                }
                fn secure_storage_has(&self, key: &SecureStorageKey) -> OsCapabilityResult<bool> {
                    (**self).secure_storage_has(key)
                }
                fn permission_query(&self, permission: OsPermission) -> OsCapabilityResult<PermissionStatus> {
                    (**self).permission_query(permission)
                }
                fn permission_request(&self, request: &PermissionRequest) -> OsCapabilityResult<PermissionStatus> {
                    (**self).permission_request(request)
                }
                fn biometrics_availability(&self) -> OsCapabilityResult<BiometricAvailability> {
                    (**self).biometrics_availability()
                }
                fn biometrics_authenticate(&self, request: &BiometricAuthRequest) -> OsCapabilityResult<BiometricAuthResult> {
                    (**self).biometrics_authenticate(request)
                }
                fn notification_send(&self, request: &OsNotificationRequest) -> OsCapabilityResult<OsNotificationReceipt> {
                    (**self).notification_send(request)
                }
                fn notification_cancel(&self, id: &str) -> OsCapabilityResult<bool> {
                    (**self).notification_cancel(id)
                }
                fn notification_request_push_token(&self) -> OsCapabilityResult<PushTokenResponse> {
                    (**self).notification_request_push_token()
                }
                fn share(&self, request: &ShareRequest) -> OsCapabilityResult<ShareResult> {
                    (**self).share(request)
                }
                fn pick_files(&self, request: &FilePickerRequest) -> OsCapabilityResult<Vec<PickedItem>> {
                    (**self).pick_files(request)
                }
                fn pick_media(&self, request: &MediaPickerRequest) -> OsCapabilityResult<Vec<PickedItem>> {
                    (**self).pick_media(request)
                }
                fn save_file(&self, request: &SaveFileRequest) -> OsCapabilityResult<Option<PickedItem>> {
                    (**self).save_file(request)
                }
                fn deeplink_initial_links(&self) -> OsCapabilityResult<Vec<DeepLinkRecord>> {
                    (**self).deeplink_initial_links()
                }
                fn deeplink_open_url(&self, url: &str) -> OsCapabilityResult<bool> {
                    (**self).deeplink_open_url(url)
                }
                fn deeplink_register_scheme(&self, request: &SchemeRegistrationRequest) -> OsCapabilityResult<()> {
                    (**self).deeplink_register_scheme(request)
                }
                fn clipboard_read(&self, format: ClipboardFormat) -> OsCapabilityResult<Option<ClipboardPayload>> {
                    (**self).clipboard_read(format)
                }
                fn clipboard_write(&self, payload: &ClipboardPayload) -> OsCapabilityResult<()> {
                    (**self).clipboard_write(payload)
                }
                fn device_state_snapshot(&self) -> OsCapabilityResult<DeviceStateSnapshot> {
                    (**self).device_state_snapshot()
                }
            }
        )+
    };
}

delegate_os_capability_host!(&T, Box<T>, Arc<T>);
