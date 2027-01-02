//! Callback-driven [`OsCapabilityHost`] for mobile and embedded host bridges (ADR-0035).
//!
//! Serializes all 8 OS capability domains into canonical JSON envelopes
//! `{"domain":"...","op":"...","params":{...}}` for synchronous native host execution
//! (Swift / Kotlin / ArkTS) and parses structured responses or normalized [`OsCapabilityError`]s.

mod json;
#[cfg(test)]
mod tests;
mod wire;

use std::fmt;
use std::sync::{Arc, RwLock};

use ironside_core::os_capabilities::{
    BiometricAuthRequest, BiometricAuthResult, BiometricAvailability, ClipboardFormat,
    ClipboardPayload, DeepLinkRecord, DeviceStateSnapshot, FilePickerRequest, MediaKind,
    MediaPickerRequest, OsCapabilityError, OsCapabilityHost, OsCapabilityResult,
    OsNotificationReceipt, OsNotificationRequest, OsPermission, PermissionRequest,
    PermissionStatus, PickedItem, PushTokenResponse, SaveFileRequest, SchemeRegistrationRequest,
    SecureStorageEntry, SecureStorageKey, ShareRequest, ShareResult,
};

use json::{JsonObj, j_arr, j_opt, j_str, parse_json};
use wire::{
    b64_decode, b64_encode, j_filters, parse_bio, parse_clipboard, parse_deep_links,
    parse_device_state, parse_perm, parse_picked_item, parse_picked_items, perm_wire,
};

/// Thread-safe synchronous host bridge callback (`request_json -> Option<response_json>`).
pub type OsCapabilityCallback = Arc<dyn Fn(&str) -> Option<String> + Send + Sync>;

/// Native callback-backed [`OsCapabilityHost`] for iOS, Android, HarmonyOS, and custom hosts.
///
/// Unhandled capabilities (`None` return or no registered callback) strictly return
/// [`OsCapabilityError::Unsupported`]; memory fallback is only active when explicitly constructed
/// for tests via [`Self::with_fallback`] or [`Self::with_callback_and_fallback`].
pub struct CallbackOsCapabilityHost {
    callback: RwLock<Option<OsCapabilityCallback>>,
    fallback: Option<Arc<dyn OsCapabilityHost>>,
}

impl Default for CallbackOsCapabilityHost {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Debug for CallbackOsCapabilityHost {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CallbackOsCapabilityHost")
            .field("has_callback", &self.has_callback())
            .field("has_fallback", &self.fallback.is_some())
            .finish()
    }
}

impl CallbackOsCapabilityHost {
    pub fn new() -> Self {
        Self {
            callback: RwLock::new(None),
            fallback: None,
        }
    }

    pub fn with_callback<F: Fn(&str) -> Option<String> + Send + Sync + 'static>(cb: F) -> Self {
        Self {
            callback: RwLock::new(Some(Arc::new(cb))),
            fallback: None,
        }
    }

    /// Explicit test-only fallback constructor when a memory double is desired for unhandled ops.
    pub fn with_fallback(fallback: Arc<dyn OsCapabilityHost>) -> Self {
        Self {
            callback: RwLock::new(None),
            fallback: Some(fallback),
        }
    }

    /// Combines a live native callback with an explicit fallback host for partial testing.
    pub fn with_callback_and_fallback<F: Fn(&str) -> Option<String> + Send + Sync + 'static>(
        cb: F,
        fallback: Arc<dyn OsCapabilityHost>,
    ) -> Self {
        Self {
            callback: RwLock::new(Some(Arc::new(cb))),
            fallback: Some(fallback),
        }
    }

    pub fn set_callback<F: Fn(&str) -> Option<String> + Send + Sync + 'static>(&self, cb: F) {
        *self.callback.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::new(cb));
    }

    pub fn clear_callback(&self) {
        *self.callback.write().unwrap_or_else(|e| e.into_inner()) = None;
    }

    pub fn has_callback(&self) -> bool {
        self.callback
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .is_some()
    }

    /// Normalizes a wire error code token into a canonical [`OsCapabilityError`].
    pub fn parse_error_code(code: &str, detail: Option<&str>) -> OsCapabilityError {
        match code.trim().to_ascii_lowercase().as_str() {
            "denied" => OsCapabilityError::Denied,
            "restricted" => OsCapabilityError::Restricted,
            "permanently_denied" => OsCapabilityError::PermanentlyDenied,
            "cancelled" | "canceled" => OsCapabilityError::Cancelled,
            "unavailable" => OsCapabilityError::Unavailable,
            "unsupported" => OsCapabilityError::Unsupported,
            "invalid_input" => OsCapabilityError::InvalidInput,
            other => {
                let msg = detail
                    .filter(|d| !d.is_empty())
                    .unwrap_or(if other.is_empty() { "internal" } else { other });
                OsCapabilityError::Internal(msg.to_string())
            }
        }
    }

    fn call_raw(
        &self,
        domain: &str,
        op: &str,
        params: &str,
    ) -> OsCapabilityResult<Option<JsonObj>> {
        let cb = self
            .callback
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let Some(cb) = cb else { return Ok(None) };
        let req = format!(
            "{{\"domain\":{},\"op\":{},\"params\":{params}}}",
            j_str(domain),
            j_str(op)
        );
        let Some(raw) = cb(&req) else { return Ok(None) };
        let root = parse_json(&raw)?.into_obj()?;
        match root.bool("ok") {
            Some(true) => Ok(Some(root.obj("data").cloned().unwrap_or(root))),
            Some(false) => Err(Self::parse_error_code(
                root.str("code").unwrap_or("internal"),
                root.str("error").or_else(|| root.str("detail")),
            )),
            None => Err(OsCapabilityError::Internal("missing `ok` field".into())),
        }
    }

    fn fb<T>(
        &self,
        f: impl FnOnce(&dyn OsCapabilityHost) -> OsCapabilityResult<T>,
    ) -> OsCapabilityResult<T> {
        self.fallback
            .as_deref()
            .map_or(Err(OsCapabilityError::Unsupported), f)
    }
}

impl OsCapabilityHost for CallbackOsCapabilityHost {
    fn secure_storage_get(&self, key: &SecureStorageKey) -> OsCapabilityResult<Option<Vec<u8>>> {
        if !key.is_valid() {
            return Err(OsCapabilityError::InvalidInput);
        }
        let p = format!(
            "{{\"service\":{},\"account\":{}}}",
            j_str(&key.service),
            j_str(&key.account)
        );
        match self.call_raw("secure_storage", "get", &p)? {
            Some(d) if d.bool("found") == Some(false) => Ok(None),
            Some(d) => d.str("secret_base64").map(b64_decode).transpose(),
            None => self.fb(|f| f.secure_storage_get(key)),
        }
    }

    fn secure_storage_set(&self, entry: &SecureStorageEntry) -> OsCapabilityResult<()> {
        if !entry.is_valid() {
            return Err(OsCapabilityError::InvalidInput);
        }
        let p = format!(
            "{{\"service\":{},\"account\":{},\"secret_base64\":{}}}",
            j_str(&entry.service),
            j_str(&entry.account),
            j_str(&b64_encode(&entry.secret))
        );
        match self.call_raw("secure_storage", "set", &p)? {
            Some(_) => Ok(()),
            None => self.fb(|f| f.secure_storage_set(entry)),
        }
    }

    fn secure_storage_delete(&self, key: &SecureStorageKey) -> OsCapabilityResult<bool> {
        if !key.is_valid() {
            return Err(OsCapabilityError::InvalidInput);
        }
        let p = format!(
            "{{\"service\":{},\"account\":{}}}",
            j_str(&key.service),
            j_str(&key.account)
        );
        match self.call_raw("secure_storage", "delete", &p)? {
            Some(d) => Ok(d.bool("deleted").unwrap_or(false)),
            None => self.fb(|f| f.secure_storage_delete(key)),
        }
    }

    fn permission_query(&self, permission: OsPermission) -> OsCapabilityResult<PermissionStatus> {
        let p = format!("{{\"permission\":{}}}", j_str(perm_wire(permission)));
        match self.call_raw("permissions", "check", &p)? {
            Some(d) => parse_perm(d.str("status").unwrap_or("")),
            None => self.fb(|f| f.permission_query(permission)),
        }
    }

    fn permission_request(&self, req: &PermissionRequest) -> OsCapabilityResult<PermissionStatus> {
        let p = format!(
            "{{\"permission\":{},\"rationale\":{}}}",
            j_str(perm_wire(req.permission)),
            j_opt(req.rationale.as_deref())
        );
        match self.call_raw("permissions", "request", &p)? {
            Some(d) => parse_perm(d.str("status").unwrap_or("")),
            None => self.fb(|f| f.permission_request(req)),
        }
    }

    fn biometrics_availability(&self) -> OsCapabilityResult<BiometricAvailability> {
        match self.call_raw("biometrics", "availability", "{}")? {
            Some(d) => Ok(BiometricAvailability {
                available: d.bool("available").unwrap_or(false),
                enrolled: d.bool("enrolled").unwrap_or(false),
                kind: parse_bio(d.str("kind").unwrap_or("none")),
                fallback_available: d.bool("fallback_available").unwrap_or(false),
                reason: d.str("reason").map(str::to_string),
            }),
            None => self.fb(|f| f.biometrics_availability()),
        }
    }

    fn biometrics_authenticate(
        &self,
        req: &BiometricAuthRequest,
    ) -> OsCapabilityResult<BiometricAuthResult> {
        if req.reason.trim().is_empty() {
            return Err(OsCapabilityError::InvalidInput);
        }
        let p = format!(
            "{{\"reason\":{},\"allow_device_credential_fallback\":{},\"cancel_label\":{}}}",
            j_str(&req.reason),
            req.allow_device_credential_fallback,
            j_opt(req.cancel_label.as_deref())
        );
        match self.call_raw("biometrics", "authenticate", &p)? {
            Some(d) => Ok(BiometricAuthResult {
                authenticated: d.bool("authenticated").unwrap_or(false),
                used_kind: parse_bio(d.str("used_kind").unwrap_or("none")),
            }),
            None => self.fb(|f| f.biometrics_authenticate(req)),
        }
    }

    fn notification_send(
        &self,
        req: &OsNotificationRequest,
    ) -> OsCapabilityResult<OsNotificationReceipt> {
        if req.title.trim().is_empty() && req.body.trim().is_empty() {
            return Err(OsCapabilityError::InvalidInput);
        }
        let actions: Vec<String> = req
            .actions
            .iter()
            .map(|a| format!("{{\"id\":{},\"label\":{}}}", j_str(&a.id), j_str(&a.label)))
            .collect();
        let badge = req.badge.map_or_else(|| "null".into(), |b| b.to_string());
        let p = format!(
            "{{\"id\":{},\"title\":{},\"subtitle\":{},\"body\":{},\"badge\":{badge},\"sound\":{},\"actions\":[{}]}}",
            j_opt(req.id.as_deref()),
            j_str(&req.title),
            j_opt(req.subtitle.as_deref()),
            j_str(&req.body),
            req.sound,
            actions.join(",")
        );
        match self.call_raw("notifications", "post", &p)? {
            Some(d) => Ok(OsNotificationReceipt {
                id: d
                    .str("id")
                    .ok_or_else(|| OsCapabilityError::Internal("missing id".into()))?
                    .into(),
                delivered: d.bool("delivered").unwrap_or(true),
            }),
            None => self.fb(|f| f.notification_send(req)),
        }
    }

    fn notification_cancel(&self, id: &str) -> OsCapabilityResult<bool> {
        if id.trim().is_empty() {
            return Err(OsCapabilityError::InvalidInput);
        }
        match self.call_raw(
            "notifications",
            "cancel",
            &format!("{{\"id\":{}}}", j_str(id)),
        )? {
            Some(d) => Ok(d.bool("cancelled").unwrap_or(false)),
            None => self.fb(|f| f.notification_cancel(id)),
        }
    }

    fn notification_request_push_token(&self) -> OsCapabilityResult<PushTokenResponse> {
        match self.call_raw("notifications", "request_push_token", "{}")? {
            Some(d) => Ok(PushTokenResponse {
                token: d
                    .str("token")
                    .ok_or_else(|| OsCapabilityError::Internal("missing token".into()))?
                    .into(),
                provider: d.str("provider").unwrap_or("native").into(),
            }),
            None => self.fb(|f| f.notification_request_push_token()),
        }
    }

    fn share(&self, req: &ShareRequest) -> OsCapabilityResult<ShareResult> {
        if req.is_empty() {
            return Err(OsCapabilityError::InvalidInput);
        }
        let p = format!(
            "{{\"title\":{},\"text\":{},\"url\":{},\"file_paths\":{}}}",
            j_opt(req.title.as_deref()),
            j_opt(req.text.as_deref()),
            j_opt(req.url.as_deref()),
            j_arr(&req.file_paths)
        );
        match self.call_raw("share_picker", "share", &p)? {
            Some(d) => Ok(ShareResult {
                completed: d.bool("completed").unwrap_or(false),
                target_activity: d.str("target_activity").map(str::to_string),
            }),
            None => self.fb(|f| f.share(req)),
        }
    }

    fn pick_files(&self, req: &FilePickerRequest) -> OsCapabilityResult<Vec<PickedItem>> {
        let p = format!(
            "{{\"title\":{},\"multiple\":{},\"directory\":{},\"filters\":{},\"default_directory\":{}}}",
            j_opt(req.title.as_deref()),
            req.multiple,
            req.directory,
            j_filters(&req.filters),
            j_opt(req.default_directory.as_deref())
        );
        match self.call_raw("share_picker", "pick_files", &p)? {
            Some(d) => parse_picked_items(&d),
            None => self.fb(|f| f.pick_files(req)),
        }
    }

    fn pick_media(&self, req: &MediaPickerRequest) -> OsCapabilityResult<Vec<PickedItem>> {
        let kind = match req.kind {
            MediaKind::Image => "image",
            MediaKind::Video => "video",
            MediaKind::Any => "any",
        };
        let max_items = req
            .max_items
            .map_or_else(|| "null".into(), |m| m.to_string());
        let p = format!(
            "{{\"title\":{},\"kind\":{},\"multiple\":{},\"max_items\":{max_items}}}",
            j_opt(req.title.as_deref()),
            j_str(kind),
            req.multiple
        );
        match self.call_raw("share_picker", "pick_media", &p)? {
            Some(d) => parse_picked_items(&d),
            None => self.fb(|f| f.pick_media(req)),
        }
    }

    fn save_file(&self, req: &SaveFileRequest) -> OsCapabilityResult<Option<PickedItem>> {
        let p = format!(
            "{{\"title\":{},\"suggested_name\":{},\"filters\":{},\"default_directory\":{}}}",
            j_opt(req.title.as_deref()),
            j_opt(req.suggested_name.as_deref()),
            j_filters(&req.filters),
            j_opt(req.default_directory.as_deref())
        );
        match self.call_raw("share_picker", "save_file", &p)? {
            Some(d) => d.obj("item").map(parse_picked_item).transpose(),
            None => self.fb(|f| f.save_file(req)),
        }
    }

    fn deeplink_initial_links(&self) -> OsCapabilityResult<Vec<DeepLinkRecord>> {
        match self.call_raw("deep_links", "consume_pending", "{}")? {
            Some(d) => Ok(parse_deep_links(&d)),
            None => self.fb(|f| f.deeplink_initial_links()),
        }
    }

    fn deeplink_open_url(&self, url: &str) -> OsCapabilityResult<bool> {
        if url.trim().is_empty() || !url.contains(':') {
            return Err(OsCapabilityError::InvalidInput);
        }
        match self.call_raw(
            "deep_links",
            "open_url",
            &format!("{{\"url\":{}}}", j_str(url)),
        )? {
            Some(d) => Ok(d.bool("opened").unwrap_or(false)),
            None => self.fb(|f| f.deeplink_open_url(url)),
        }
    }

    fn deeplink_register_scheme(&self, req: &SchemeRegistrationRequest) -> OsCapabilityResult<()> {
        if req.scheme.trim().is_empty() || req.display_name.trim().is_empty() {
            return Err(OsCapabilityError::InvalidInput);
        }
        let p = format!(
            "{{\"scheme\":{},\"display_name\":{},\"bundle_id\":{}}}",
            j_str(&req.scheme),
            j_str(&req.display_name),
            j_opt(req.bundle_id.as_deref())
        );
        match self.call_raw("deep_links", "register_scheme", &p)? {
            Some(_) => Ok(()),
            None => self.fb(|f| f.deeplink_register_scheme(req)),
        }
    }

    fn clipboard_read(
        &self,
        format: ClipboardFormat,
    ) -> OsCapabilityResult<Option<ClipboardPayload>> {
        let (op, wire) = match format {
            ClipboardFormat::Text => ("read_text", "text"),
            ClipboardFormat::Html => ("read", "html"),
            ClipboardFormat::ImageRgba => ("read", "image_rgba"),
            ClipboardFormat::Files => ("read", "files"),
        };
        match self.call_raw("clipboard", op, &format!("{{\"format\":{}}}", j_str(wire)))? {
            Some(d) => parse_clipboard(format, &d),
            None => self.fb(|f| f.clipboard_read(format)),
        }
    }

    fn clipboard_write(&self, payload: &ClipboardPayload) -> OsCapabilityResult<()> {
        let (op, p) = match payload {
            ClipboardPayload::Text { text } => (
                "write_text",
                format!("{{\"format\":\"text\",\"text\":{}}}", j_str(text)),
            ),
            ClipboardPayload::Html { html, alt_text } => (
                "write",
                format!(
                    "{{\"format\":\"html\",\"html\":{},\"alt_text\":{}}}",
                    j_str(html),
                    j_opt(alt_text.as_deref())
                ),
            ),
            ClipboardPayload::Image(img) if !img.is_valid() => {
                return Err(OsCapabilityError::InvalidInput);
            }
            ClipboardPayload::Image(img) => (
                "write",
                format!(
                    "{{\"format\":\"image_rgba\",\"width\":{},\"height\":{},\"rgba_base64\":{}}}",
                    img.width,
                    img.height,
                    j_str(&b64_encode(&img.rgba))
                ),
            ),
            ClipboardPayload::Files { paths } => (
                "write",
                format!("{{\"format\":\"files\",\"paths\":{}}}", j_arr(paths)),
            ),
        };
        match self.call_raw("clipboard", op, &p)? {
            Some(_) => Ok(()),
            None => self.fb(|f| f.clipboard_write(payload)),
        }
    }

    fn device_state_snapshot(&self) -> OsCapabilityResult<DeviceStateSnapshot> {
        match self.call_raw("device_state", "sample", "{}")? {
            Some(d) => Ok(parse_device_state(&d)),
            None => self.fb(|f| f.device_state_snapshot()),
        }
    }
}
