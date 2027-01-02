//! Pure, zero-SDK data transfer objects for all eight native OS capability domains (ADR-0035).

mod security;
mod system;

pub use security::{
    BiometricAuthRequest, BiometricAuthResult, BiometricAvailability, BiometricKind, OsPermission,
    PermissionRequest, PermissionStatus, SecureStorageEntry, SecureStorageKey,
};
pub use system::{
    ClipboardFormat, ClipboardImagePayload, ClipboardPayload, DeepLinkRecord, DeviceStateSnapshot,
    FileFilterSpec, FilePickerRequest, MediaKind, MediaPickerRequest, NetworkConnectivity,
    OsNotificationAction, OsNotificationReceipt, OsNotificationRequest, PickedItem, PowerSource,
    PushTokenResponse, SaveFileRequest, SchemeRegistrationRequest, ShareRequest, ShareResult,
    ThermalState,
};
