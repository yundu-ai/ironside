//! `OsCapabilityHost` implementation for [`MemoryOsCapabilities`].

use super::MemoryOsCapabilities;
use crate::os_capabilities::types::{
    BiometricAuthRequest, BiometricAuthResult, BiometricAvailability, ClipboardFormat,
    ClipboardPayload, DeepLinkRecord, DeviceStateSnapshot, FilePickerRequest, MediaPickerRequest,
    OsNotificationReceipt, OsNotificationRequest, OsPermission, PermissionRequest,
    PermissionStatus, PickedItem, PushTokenResponse, SaveFileRequest, SchemeRegistrationRequest,
    SecureStorageEntry, SecureStorageKey, ShareRequest, ShareResult,
};
use crate::os_capabilities::{OsCapabilityError, OsCapabilityHost, OsCapabilityResult};

impl OsCapabilityHost for MemoryOsCapabilities {
    fn secure_storage_get(&self, key: &SecureStorageKey) -> OsCapabilityResult<Option<Vec<u8>>> {
        let mut state = self.lock();
        state.invocations += 1;
        if !key.is_valid() {
            return Err(OsCapabilityError::InvalidInput);
        }
        if let Some(err) = state.secure_storage_error.clone() {
            return Err(err);
        }
        Ok(state
            .secrets
            .get(&(key.service.clone(), key.account.clone()))
            .cloned())
    }

    fn secure_storage_set(&self, entry: &SecureStorageEntry) -> OsCapabilityResult<()> {
        let mut state = self.lock();
        state.invocations += 1;
        if !entry.is_valid() {
            return Err(OsCapabilityError::InvalidInput);
        }
        if let Some(err) = state.secure_storage_error.clone() {
            return Err(err);
        }
        state.secrets.insert(
            (entry.service.clone(), entry.account.clone()),
            entry.secret.clone(),
        );
        Ok(())
    }

    fn secure_storage_delete(&self, key: &SecureStorageKey) -> OsCapabilityResult<bool> {
        let mut state = self.lock();
        state.invocations += 1;
        if !key.is_valid() {
            return Err(OsCapabilityError::InvalidInput);
        }
        if let Some(err) = state.secure_storage_error.clone() {
            return Err(err);
        }
        Ok(state
            .secrets
            .remove(&(key.service.clone(), key.account.clone()))
            .is_some())
    }

    fn secure_storage_has(&self, key: &SecureStorageKey) -> OsCapabilityResult<bool> {
        let mut state = self.lock();
        state.invocations += 1;
        if !key.is_valid() {
            return Err(OsCapabilityError::InvalidInput);
        }
        if let Some(err) = state.secure_storage_error.clone() {
            return Err(err);
        }
        Ok(state
            .secrets
            .contains_key(&(key.service.clone(), key.account.clone())))
    }

    fn permission_query(&self, permission: OsPermission) -> OsCapabilityResult<PermissionStatus> {
        let mut state = self.lock();
        state.invocations += 1;
        if let Some(err) = state.permission_query_error.clone() {
            return Err(err);
        }
        Ok(state
            .permissions
            .get(&permission)
            .copied()
            .unwrap_or(PermissionStatus::NotDetermined))
    }

    fn permission_request(
        &self,
        request: &PermissionRequest,
    ) -> OsCapabilityResult<PermissionStatus> {
        let mut state = self.lock();
        state.invocations += 1;
        if let Some(scripted) = state
            .permission_request_overrides
            .get(&request.permission)
            .cloned()
        {
            if let Ok(status) = scripted {
                state.permissions.insert(request.permission, status);
            }
            return scripted;
        }
        let current = state
            .permissions
            .get(&request.permission)
            .copied()
            .unwrap_or(PermissionStatus::NotDetermined);
        match current {
            PermissionStatus::Granted | PermissionStatus::Limited => Ok(current),
            PermissionStatus::Restricted => Err(OsCapabilityError::Restricted),
            PermissionStatus::PermanentlyDenied => Err(OsCapabilityError::PermanentlyDenied),
            PermissionStatus::Unsupported => Err(OsCapabilityError::Unsupported),
            PermissionStatus::Denied => Err(OsCapabilityError::Denied),
            PermissionStatus::NotDetermined => {
                state
                    .permissions
                    .insert(request.permission, PermissionStatus::Granted);
                Ok(PermissionStatus::Granted)
            }
        }
    }

    fn biometrics_availability(&self) -> OsCapabilityResult<BiometricAvailability> {
        let mut state = self.lock();
        state.invocations += 1;
        Ok(state.biometric_availability.clone())
    }

    fn biometrics_authenticate(
        &self,
        request: &BiometricAuthRequest,
    ) -> OsCapabilityResult<BiometricAuthResult> {
        let mut state = self.lock();
        state.invocations += 1;
        if request.reason.trim().is_empty() {
            return Err(OsCapabilityError::InvalidInput);
        }
        if let Some(scripted) = state.biometric_auth_queue.pop_front() {
            return scripted;
        }
        if !state.biometric_availability.available
            && !(request.allow_device_credential_fallback
                && state.biometric_availability.fallback_available)
        {
            return Err(OsCapabilityError::Unavailable);
        }
        state.biometric_auth_default.clone()
    }

    fn notification_send(
        &self,
        request: &OsNotificationRequest,
    ) -> OsCapabilityResult<OsNotificationReceipt> {
        let mut state = self.lock();
        state.invocations += 1;
        if request.title.trim().is_empty() && request.body.trim().is_empty() {
            return Err(OsCapabilityError::InvalidInput);
        }
        if let Some(err) = state.notification_error.clone() {
            return Err(err);
        }
        let id = request.id.clone().unwrap_or_else(|| {
            let seq = state.next_notification_seq;
            state.next_notification_seq += 1;
            format!("mem-notif-{seq}")
        });
        state.sent_notifications.push((id.clone(), request.clone()));
        Ok(OsNotificationReceipt {
            id,
            delivered: true,
        })
    }

    fn notification_cancel(&self, id: &str) -> OsCapabilityResult<bool> {
        let mut state = self.lock();
        state.invocations += 1;
        if id.trim().is_empty() {
            return Err(OsCapabilityError::InvalidInput);
        }
        if let Some(err) = state.notification_error.clone() {
            return Err(err);
        }
        let existed = state.sent_notifications.iter().any(|(nid, _)| nid == id);
        if existed {
            state.cancelled_notifications.push(id.to_string());
        }
        Ok(existed)
    }

    fn notification_request_push_token(&self) -> OsCapabilityResult<PushTokenResponse> {
        let mut state = self.lock();
        state.invocations += 1;
        state.push_token.clone()
    }

    fn share(&self, request: &ShareRequest) -> OsCapabilityResult<ShareResult> {
        let mut state = self.lock();
        state.invocations += 1;
        if request.is_empty() {
            return Err(OsCapabilityError::InvalidInput);
        }
        state.shared_requests.push(request.clone());
        state.share_outcome.clone()
    }

    fn pick_files(&self, _request: &FilePickerRequest) -> OsCapabilityResult<Vec<PickedItem>> {
        let mut state = self.lock();
        state.invocations += 1;
        state.pick_files_outcome.clone()
    }

    fn pick_media(&self, _request: &MediaPickerRequest) -> OsCapabilityResult<Vec<PickedItem>> {
        let mut state = self.lock();
        state.invocations += 1;
        state.pick_media_outcome.clone()
    }

    fn save_file(&self, _request: &SaveFileRequest) -> OsCapabilityResult<Option<PickedItem>> {
        let mut state = self.lock();
        state.invocations += 1;
        state.save_file_outcome.clone()
    }

    fn deeplink_initial_links(&self) -> OsCapabilityResult<Vec<DeepLinkRecord>> {
        let mut state = self.lock();
        state.invocations += 1;
        Ok(state.initial_links.clone())
    }

    fn deeplink_open_url(&self, url: &str) -> OsCapabilityResult<bool> {
        let mut state = self.lock();
        state.invocations += 1;
        if url.trim().is_empty() || !url.contains(':') {
            return Err(OsCapabilityError::InvalidInput);
        }
        state.opened_urls.push(url.to_string());
        state.open_url_outcome.clone()
    }

    fn deeplink_register_scheme(
        &self,
        request: &SchemeRegistrationRequest,
    ) -> OsCapabilityResult<()> {
        let mut state = self.lock();
        state.invocations += 1;
        if request.scheme.trim().is_empty() || request.display_name.trim().is_empty() {
            return Err(OsCapabilityError::InvalidInput);
        }
        state.registered_schemes.push(request.clone());
        Ok(())
    }

    fn clipboard_read(
        &self,
        format: ClipboardFormat,
    ) -> OsCapabilityResult<Option<ClipboardPayload>> {
        let mut state = self.lock();
        state.invocations += 1;
        if let Some(err) = state.clipboard_error.clone() {
            return Err(err);
        }
        let payload = match format {
            ClipboardFormat::Text => state
                .clipboard_text
                .clone()
                .map(|text| ClipboardPayload::Text { text }),
            ClipboardFormat::Html => state
                .clipboard_html
                .clone()
                .map(|(html, alt_text)| ClipboardPayload::Html { html, alt_text }),
            ClipboardFormat::ImageRgba => {
                state.clipboard_image.clone().map(ClipboardPayload::Image)
            }
            ClipboardFormat::Files => state
                .clipboard_files
                .clone()
                .map(|paths| ClipboardPayload::Files { paths }),
        };
        Ok(payload)
    }

    fn clipboard_write(&self, payload: &ClipboardPayload) -> OsCapabilityResult<()> {
        let mut state = self.lock();
        state.invocations += 1;
        if let Some(err) = state.clipboard_error.clone() {
            return Err(err);
        }
        match payload {
            ClipboardPayload::Text { text } => state.clipboard_text = Some(text.clone()),
            ClipboardPayload::Html { html, alt_text } => {
                state.clipboard_html = Some((html.clone(), alt_text.clone()));
            }
            ClipboardPayload::Image(img) => {
                if !img.is_valid() {
                    return Err(OsCapabilityError::InvalidInput);
                }
                state.clipboard_image = Some(img.clone());
            }
            ClipboardPayload::Files { paths } => state.clipboard_files = Some(paths.clone()),
        }
        Ok(())
    }

    fn device_state_snapshot(&self) -> OsCapabilityResult<DeviceStateSnapshot> {
        let mut state = self.lock();
        state.invocations += 1;
        if let Some(err) = state.device_state_error.clone() {
            return Err(err);
        }
        Ok(state.device_state.clone())
    }
}
