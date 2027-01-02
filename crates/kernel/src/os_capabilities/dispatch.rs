//! Action execution handlers and parameter parsers for [`OsCapabilitiesApp`].

use ironside_core::agent::ActionError;
use ironside_core::os_capabilities::{
    BiometricAuthRequest, ClipboardFormat, ClipboardPayload, FilePickerRequest, MediaPickerRequest,
    OsCapabilityError, OsCapabilityHost, OsNotificationRequest, OsPermission, PermissionRequest,
    SaveFileRequest, SchemeRegistrationRequest, SecureStorageEntry, SecureStorageKey, ShareRequest,
};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use super::app::OsCapabilitiesApp;

impl<H: OsCapabilityHost> OsCapabilitiesApp<H> {
    pub(super) fn execute_secure_storage_read(
        &mut self,
        params: &Value,
    ) -> Result<Value, ActionError> {
        let op = params.get("op").and_then(Value::as_str).unwrap_or("get");
        let key = parse_storage_key(params)?;
        match op {
            "get" => {
                let bytes = self
                    .host
                    .secure_storage_get(&key)
                    .map_err(map_capability_error)?;
                let utf8 = bytes
                    .as_ref()
                    .and_then(|raw| std::str::from_utf8(raw).ok().map(str::to_string));
                Ok(json!({
                    "found": bytes.is_some(),
                    "secret": bytes,
                    "secret_utf8": utf8,
                }))
            }
            "has" => {
                let exists = self
                    .host
                    .secure_storage_has(&key)
                    .map_err(map_capability_error)?;
                Ok(json!({ "exists": exists }))
            }
            other => Err(invalid_params(format!(
                "unsupported secure_storage.read op `{other}`"
            ))),
        }
    }

    pub(super) fn execute_secure_storage_write(
        &mut self,
        params: &Value,
    ) -> Result<Value, ActionError> {
        let op = params.get("op").and_then(Value::as_str).unwrap_or("set");
        let key = parse_storage_key(params)?;
        match op {
            "set" => {
                let secret = parse_secret_bytes(params)?;
                let entry = SecureStorageEntry::new(key.service, key.account, secret);
                self.host
                    .secure_storage_set(&entry)
                    .map_err(map_capability_error)?;
                Ok(json!({ "stored": true }))
            }
            "delete" => {
                let deleted = self
                    .host
                    .secure_storage_delete(&key)
                    .map_err(map_capability_error)?;
                Ok(json!({ "deleted": deleted }))
            }
            other => Err(invalid_params(format!(
                "unsupported secure_storage.write op `{other}`"
            ))),
        }
    }

    pub(super) fn execute_permission_query(
        &mut self,
        params: &Value,
    ) -> Result<Value, ActionError> {
        let permission: OsPermission = parse_field(params, "permission")?;
        let status = self
            .host
            .permission_query(permission)
            .map_err(map_capability_error)?;
        self.last_permissions.insert(permission, status);
        serde_json::to_value(json!({ "permission": permission, "status": status })).map_err(|e| {
            ActionError::ExecutionFailed {
                reason: e.to_string(),
            }
        })
    }

    pub(super) fn execute_permission_request(
        &mut self,
        params: &Value,
    ) -> Result<Value, ActionError> {
        let req: PermissionRequest = parse_value(params)?;
        let status = self
            .host
            .permission_request(&req)
            .map_err(map_capability_error)?;
        self.last_permissions.insert(req.permission, status);
        Ok(json!({ "permission": req.permission, "status": status }))
    }

    pub(super) fn execute_biometrics(&mut self, params: &Value) -> Result<Value, ActionError> {
        let op = params
            .get("op")
            .and_then(Value::as_str)
            .unwrap_or("authenticate");
        match op {
            "availability" => {
                let avail = self
                    .host
                    .biometrics_availability()
                    .map_err(map_capability_error)?;
                to_json(avail)
            }
            "authenticate" => {
                let reason = params
                    .get("reason")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| {
                        invalid_params("biometric `reason` must be a non-empty string")
                    })?;
                let allow_fallback = params
                    .get("allow_device_credential_fallback")
                    .and_then(Value::as_bool)
                    .unwrap_or(false);
                let cancel_label = params
                    .get("cancel_label")
                    .and_then(Value::as_str)
                    .map(str::to_string);
                let req = BiometricAuthRequest {
                    reason: reason.to_string(),
                    allow_device_credential_fallback: allow_fallback,
                    cancel_label,
                };
                let res = self
                    .host
                    .biometrics_authenticate(&req)
                    .map_err(map_capability_error)?;
                to_json(res)
            }
            other => Err(invalid_params(format!(
                "unsupported biometrics op `{other}`"
            ))),
        }
    }

    pub(super) fn execute_notification(&mut self, params: &Value) -> Result<Value, ActionError> {
        let op = params.get("op").and_then(Value::as_str).unwrap_or("send");
        match op {
            "send" => {
                let req: OsNotificationRequest = parse_field(params, "request")?;
                let receipt = self
                    .host
                    .notification_send(&req)
                    .map_err(map_capability_error)?;
                to_json(receipt)
            }
            "cancel" => {
                let id = params
                    .get("id")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| invalid_params("notification cancel requires non-empty `id`"))?;
                let cancelled = self
                    .host
                    .notification_cancel(id)
                    .map_err(map_capability_error)?;
                Ok(json!({ "cancelled": cancelled }))
            }
            "request_push_token" => {
                let token = self
                    .host
                    .notification_request_push_token()
                    .map_err(map_capability_error)?;
                to_json(token)
            }
            other => Err(invalid_params(format!(
                "unsupported notification op `{other}`"
            ))),
        }
    }

    pub(super) fn execute_share(&mut self, params: &Value) -> Result<Value, ActionError> {
        let req: ShareRequest = parse_value(params)?;
        let res = self.host.share(&req).map_err(map_capability_error)?;
        to_json(res)
    }

    pub(super) fn execute_picker(&mut self, params: &Value) -> Result<Value, ActionError> {
        let op = params
            .get("op")
            .and_then(Value::as_str)
            .unwrap_or("pick_files");
        let req_val = params.get("request").cloned().unwrap_or_else(|| json!({}));
        match op {
            "pick_files" => {
                let req: FilePickerRequest = parse_value(&req_val)?;
                let items = self.host.pick_files(&req).map_err(map_capability_error)?;
                to_json(items)
            }
            "pick_media" => {
                let req: MediaPickerRequest = parse_value(&req_val)?;
                let items = self.host.pick_media(&req).map_err(map_capability_error)?;
                to_json(items)
            }
            "save_file" => {
                let req: SaveFileRequest = parse_value(&req_val)?;
                let item = self.host.save_file(&req).map_err(map_capability_error)?;
                to_json(item)
            }
            other => Err(invalid_params(format!("unsupported picker op `{other}`"))),
        }
    }

    pub(super) fn execute_deeplink(&mut self, params: &Value) -> Result<Value, ActionError> {
        let op = params
            .get("op")
            .and_then(Value::as_str)
            .unwrap_or("open_url");
        match op {
            "open_url" => {
                let url = params
                    .get("url")
                    .and_then(Value::as_str)
                    .filter(|s| !s.trim().is_empty())
                    .ok_or_else(|| invalid_params("deeplink open_url requires non-empty `url`"))?;
                let opened = self
                    .host
                    .deeplink_open_url(url)
                    .map_err(map_capability_error)?;
                Ok(json!({ "opened": opened }))
            }
            "initial_links" => {
                let links = self
                    .host
                    .deeplink_initial_links()
                    .map_err(map_capability_error)?;
                to_json(links)
            }
            "register_scheme" => {
                let req: SchemeRegistrationRequest = parse_field(params, "request")?;
                self.host
                    .deeplink_register_scheme(&req)
                    .map_err(map_capability_error)?;
                Ok(json!({ "registered": true }))
            }
            other => Err(invalid_params(format!("unsupported deeplink op `{other}`"))),
        }
    }

    pub(super) fn execute_clipboard_read(&mut self, params: &Value) -> Result<Value, ActionError> {
        let format: ClipboardFormat = parse_field(params, "format")?;
        let payload = self
            .host
            .clipboard_read(format)
            .map_err(map_capability_error)?;
        to_json(payload)
    }

    pub(super) fn execute_clipboard_write(&mut self, params: &Value) -> Result<Value, ActionError> {
        let payload: ClipboardPayload = parse_field(params, "payload")?;
        self.host
            .clipboard_write(&payload)
            .map_err(map_capability_error)?;
        Ok(json!({ "written": true }))
    }

    pub(super) fn execute_device_observe(&mut self) -> Result<Value, ActionError> {
        let snapshot = self
            .host
            .device_state_snapshot()
            .map_err(map_capability_error)?;
        self.last_device_state = Some(snapshot.clone());
        to_json(snapshot)
    }
}

pub(super) fn parse_storage_key(params: &Value) -> Result<SecureStorageKey, ActionError> {
    let service = params
        .get("service")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid_params("missing string field `service`"))?;
    let account = params
        .get("account")
        .and_then(Value::as_str)
        .ok_or_else(|| invalid_params("missing string field `account`"))?;
    let key = SecureStorageKey::new(service, account);
    if !key.is_valid() {
        return Err(invalid_params(
            "`service` and `account` must be non-empty without control characters",
        ));
    }
    Ok(key)
}

pub(super) fn parse_secret_bytes(params: &Value) -> Result<Vec<u8>, ActionError> {
    if let Some(utf8) = params.get("secret_utf8").and_then(Value::as_str) {
        return Ok(utf8.as_bytes().to_vec());
    }
    if let Some(raw) = params.get("secret") {
        return parse_value(raw);
    }
    Err(invalid_params(
        "secure_storage.write `set` requires `secret` byte array or `secret_utf8` string",
    ))
}

pub(super) fn parse_field<T: DeserializeOwned>(
    params: &Value,
    field: &str,
) -> Result<T, ActionError> {
    let raw = params
        .get(field)
        .ok_or_else(|| invalid_params(format!("missing required field `{field}`")))?;
    parse_value(raw)
}

pub(super) fn parse_value<T: DeserializeOwned>(raw: &Value) -> Result<T, ActionError> {
    serde_json::from_value(raw.clone()).map_err(|err| invalid_params(err.to_string()))
}

pub(super) fn to_json<T: serde::Serialize>(value: T) -> Result<Value, ActionError> {
    serde_json::to_value(value).map_err(|err| ActionError::ExecutionFailed {
        reason: err.to_string(),
    })
}

pub(super) fn invalid_params(reason: impl Into<String>) -> ActionError {
    ActionError::InvalidParams {
        reason: reason.into(),
    }
}

pub(super) fn map_capability_error(err: OsCapabilityError) -> ActionError {
    match err {
        OsCapabilityError::InvalidInput => ActionError::InvalidParams {
            reason: err.to_string(),
        },
        other => ActionError::ExecutionFailed {
            reason: format!("[{}] {other}", other.code()),
        },
    }
}
