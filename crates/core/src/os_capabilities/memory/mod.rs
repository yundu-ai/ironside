//! Deterministic, zero-I/O headless memory double for all eight OS capability domains.

mod host;

use std::collections::{BTreeMap, VecDeque};
use std::sync::{Mutex, MutexGuard};

use super::types::{
    BiometricAuthResult, BiometricAvailability, BiometricKind, ClipboardImagePayload,
    DeepLinkRecord, DeviceStateSnapshot, OsNotificationRequest, OsPermission, PermissionStatus,
    PickedItem, PushTokenResponse, SchemeRegistrationRequest, ShareRequest, ShareResult,
};
use super::{OsCapabilityError, OsCapabilityResult};

#[derive(Debug)]
pub(super) struct MemoryState {
    pub(super) invocations: u64,
    // 1. SecureStorage
    pub(super) secrets: BTreeMap<(String, String), Vec<u8>>,
    pub(super) secure_storage_error: Option<OsCapabilityError>,
    // 2. Permissions
    pub(super) permissions: BTreeMap<OsPermission, PermissionStatus>,
    pub(super) permission_request_overrides:
        BTreeMap<OsPermission, OsCapabilityResult<PermissionStatus>>,
    pub(super) permission_query_error: Option<OsCapabilityError>,
    // 3. Biometrics
    pub(super) biometric_availability: BiometricAvailability,
    pub(super) biometric_auth_default: OsCapabilityResult<BiometricAuthResult>,
    pub(super) biometric_auth_queue: VecDeque<OsCapabilityResult<BiometricAuthResult>>,
    // 4. Notifications
    pub(super) next_notification_seq: u64,
    pub(super) sent_notifications: Vec<(String, OsNotificationRequest)>,
    pub(super) cancelled_notifications: Vec<String>,
    pub(super) notification_error: Option<OsCapabilityError>,
    pub(super) push_token: OsCapabilityResult<PushTokenResponse>,
    // 5. ShareAndPicker
    pub(super) shared_requests: Vec<ShareRequest>,
    pub(super) share_outcome: OsCapabilityResult<ShareResult>,
    pub(super) pick_files_outcome: OsCapabilityResult<Vec<PickedItem>>,
    pub(super) pick_media_outcome: OsCapabilityResult<Vec<PickedItem>>,
    pub(super) save_file_outcome: OsCapabilityResult<Option<PickedItem>>,
    // 6. DeepLink
    pub(super) initial_links: Vec<DeepLinkRecord>,
    pub(super) opened_urls: Vec<String>,
    pub(super) open_url_outcome: OsCapabilityResult<bool>,
    pub(super) registered_schemes: Vec<SchemeRegistrationRequest>,
    // 7. Clipboard
    pub(super) clipboard_text: Option<String>,
    pub(super) clipboard_html: Option<(String, Option<String>)>,
    pub(super) clipboard_image: Option<ClipboardImagePayload>,
    pub(super) clipboard_files: Option<Vec<String>>,
    pub(super) clipboard_error: Option<OsCapabilityError>,
    // 8. DeviceState
    pub(super) device_state: DeviceStateSnapshot,
    pub(super) device_state_error: Option<OsCapabilityError>,
}

impl Default for MemoryState {
    fn default() -> Self {
        Self {
            invocations: 0,
            secrets: BTreeMap::new(),
            secure_storage_error: None,
            permissions: BTreeMap::new(),
            permission_request_overrides: BTreeMap::new(),
            permission_query_error: None,
            biometric_availability: BiometricAvailability {
                available: true,
                enrolled: true,
                kind: BiometricKind::Fingerprint,
                fallback_available: true,
                reason: None,
            },
            biometric_auth_default: Ok(BiometricAuthResult {
                authenticated: true,
                used_kind: BiometricKind::Fingerprint,
            }),
            biometric_auth_queue: VecDeque::new(),
            next_notification_seq: 1,
            sent_notifications: Vec::new(),
            cancelled_notifications: Vec::new(),
            notification_error: None,
            push_token: Ok(PushTokenResponse {
                token: "memory-push-token-0001".to_string(),
                provider: "memory".to_string(),
            }),
            shared_requests: Vec::new(),
            share_outcome: Ok(ShareResult {
                completed: true,
                target_activity: Some("memory.share".to_string()),
            }),
            pick_files_outcome: Ok(Vec::new()),
            pick_media_outcome: Ok(Vec::new()),
            save_file_outcome: Ok(None),
            initial_links: Vec::new(),
            opened_urls: Vec::new(),
            open_url_outcome: Ok(true),
            registered_schemes: Vec::new(),
            clipboard_text: None,
            clipboard_html: None,
            clipboard_image: None,
            clipboard_files: None,
            clipboard_error: None,
            device_state: DeviceStateSnapshot::default(),
            device_state_error: None,
        }
    }
}

/// Deterministic in-memory [`super::OsCapabilityHost`] for headless tests, WASI, and TUI
/// environments.
///
/// Every error branch (`Denied`, `Restricted`, `PermanentlyDenied`, `Cancelled`, `Unavailable`,
/// `Unsupported`) and device condition (low power, thermal throttling) can be scripted without OS
/// dependencies.
#[derive(Debug, Default)]
pub struct MemoryOsCapabilities {
    state: Mutex<MemoryState>,
}

impl MemoryOsCapabilities {
    pub fn new() -> Self {
        Self::default()
    }

    pub(super) fn lock(&self) -> MutexGuard<'_, MemoryState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Total number of [`super::OsCapabilityHost`] calls observed by this double.
    pub fn invocation_count(&self) -> u64 {
        self.lock().invocations
    }

    /// Injects a forced error (or clears it with `None`) for all `SecureStorage` operations.
    pub fn set_secure_storage_error(&self, error: Option<OsCapabilityError>) {
        self.lock().secure_storage_error = error;
    }

    /// Sets the stored [`PermissionStatus`] for `permission`.
    pub fn set_permission_status(&self, permission: OsPermission, status: PermissionStatus) {
        self.lock().permissions.insert(permission, status);
    }

    /// Scripts the exact outcome returned when `permission_request` is called for `permission`.
    pub fn set_permission_request_outcome(
        &self,
        permission: OsPermission,
        outcome: OsCapabilityResult<PermissionStatus>,
    ) {
        self.lock()
            .permission_request_overrides
            .insert(permission, outcome);
    }

    /// Injects a forced error for `permission_query`.
    pub fn set_permission_query_error(&self, error: Option<OsCapabilityError>) {
        self.lock().permission_query_error = error;
    }

    /// Sets the reported [`BiometricAvailability`].
    pub fn set_biometric_availability(&self, availability: BiometricAvailability) {
        self.lock().biometric_availability = availability;
    }

    /// Sets the default result returned by `biometrics_authenticate` when the scripted queue is
    /// empty.
    pub fn set_biometric_auth_result(&self, result: OsCapabilityResult<BiometricAuthResult>) {
        self.lock().biometric_auth_default = result;
    }

    /// Enqueues a single deterministic response for the next `biometrics_authenticate` call.
    pub fn push_biometric_auth_result(&self, result: OsCapabilityResult<BiometricAuthResult>) {
        self.lock().biometric_auth_queue.push_back(result);
    }

    /// Sets a forced error for local notification operations.
    pub fn set_notification_error(&self, error: Option<OsCapabilityError>) {
        self.lock().notification_error = error;
    }

    /// Sets the scripted push token response or error.
    pub fn set_push_token(&self, outcome: OsCapabilityResult<PushTokenResponse>) {
        self.lock().push_token = outcome;
    }

    pub fn sent_notifications(&self) -> Vec<(String, OsNotificationRequest)> {
        self.lock().sent_notifications.clone()
    }

    pub fn cancelled_notifications(&self) -> Vec<String> {
        self.lock().cancelled_notifications.clone()
    }

    /// Scripts the outcome of `share`.
    pub fn set_share_outcome(&self, outcome: OsCapabilityResult<ShareResult>) {
        self.lock().share_outcome = outcome;
    }

    pub fn shared_requests(&self) -> Vec<ShareRequest> {
        self.lock().shared_requests.clone()
    }

    /// Scripts the outcome of `pick_files`.
    pub fn set_pick_files_outcome(&self, outcome: OsCapabilityResult<Vec<PickedItem>>) {
        self.lock().pick_files_outcome = outcome;
    }

    /// Scripts the outcome of `pick_media`.
    pub fn set_pick_media_outcome(&self, outcome: OsCapabilityResult<Vec<PickedItem>>) {
        self.lock().pick_media_outcome = outcome;
    }

    /// Scripts the outcome of `save_file`.
    pub fn set_save_file_outcome(&self, outcome: OsCapabilityResult<Option<PickedItem>>) {
        self.lock().save_file_outcome = outcome;
    }

    /// Sets the initial cold-start deep links returned by `deeplink_initial_links`.
    pub fn set_initial_links(&self, links: Vec<DeepLinkRecord>) {
        self.lock().initial_links = links;
    }

    /// Scripts the outcome of `deeplink_open_url`.
    pub fn set_open_url_outcome(&self, outcome: OsCapabilityResult<bool>) {
        self.lock().open_url_outcome = outcome;
    }

    pub fn opened_urls(&self) -> Vec<String> {
        self.lock().opened_urls.clone()
    }

    pub fn registered_schemes(&self) -> Vec<SchemeRegistrationRequest> {
        self.lock().registered_schemes.clone()
    }

    /// Injects a forced error for clipboard reads and writes.
    pub fn set_clipboard_error(&self, error: Option<OsCapabilityError>) {
        self.lock().clipboard_error = error;
    }

    /// Sets the reported [`DeviceStateSnapshot`] (network, battery, low-power, thermal state).
    pub fn set_device_state(&self, snapshot: DeviceStateSnapshot) {
        self.lock().device_state = snapshot;
    }

    /// Injects a forced error for `device_state_snapshot`.
    pub fn set_device_state_error(&self, error: Option<OsCapabilityError>) {
        self.lock().device_state_error = error;
    }
}
