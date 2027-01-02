//! `KernelApp` adapter exposing all eight native OS capability domains through `AgentKernel`.

use std::collections::BTreeMap;

use ironside_core::agent::{ActionDescriptor, ActionError, ActionRequest};
use ironside_core::os_capabilities::{
    CAP_BIOMETRICS_AUTHENTICATE, CAP_CLIPBOARD_READ, CAP_CLIPBOARD_WRITE, CAP_DEEPLINK_OPEN,
    CAP_DEVICE_OBSERVE, CAP_NOTIFICATION_SEND, CAP_PERMISSION_QUERY, CAP_PERMISSION_REQUEST,
    CAP_PICKER_OPEN, CAP_SECURE_STORAGE_READ, CAP_SECURE_STORAGE_WRITE, CAP_SHARE, ClipboardFormat,
    ClipboardPayload, DeviceStateSnapshot, OsCapabilityHost, OsPermission, PermissionRequest,
    PermissionStatus,
};
use ironside_core::semantic::{
    ActionBinding, SemanticKey, SemanticNodeDraft, SemanticRole, SemanticTree, SemanticTreeBuilder,
    SemanticTreeError,
};
use serde_json::Value;

use crate::app::{KernelApp, KernelAppMetadata};

use super::dispatch::{
    invalid_params, parse_field, parse_secret_bytes, parse_storage_key, parse_value,
};
use super::policy::default_os_capability_descriptors;

/// Sans-I/O `KernelApp` bridging [`OsCapabilityHost`] into `AgentKernel`'s single-writer
/// capability, approval, and action-log pipeline.
///
/// Sensitive credential material is never projected into the semantic tree.
pub struct OsCapabilitiesApp<H: OsCapabilityHost> {
    pub(super) host: H,
    pub(super) executed_counts: BTreeMap<String, u64>,
    pub(super) last_permissions: BTreeMap<OsPermission, PermissionStatus>,
    pub(super) last_device_state: Option<DeviceStateSnapshot>,
}

impl<H: OsCapabilityHost> OsCapabilitiesApp<H> {
    pub fn new(host: H) -> Self {
        Self {
            host,
            executed_counts: BTreeMap::new(),
            last_permissions: BTreeMap::new(),
            last_device_state: None,
        }
    }

    pub fn host(&self) -> &H {
        &self.host
    }

    pub(super) fn record_execution(&mut self, action: &str) {
        *self.executed_counts.entry(action.to_string()).or_insert(0) += 1;
    }
}

impl<H: OsCapabilityHost> KernelApp for OsCapabilitiesApp<H> {
    fn metadata(&self) -> KernelAppMetadata {
        KernelAppMetadata::new(
            "ironside.os_capabilities",
            "Ironside OS Capabilities Gateway",
            "0.6.0",
        )
    }

    fn actions(&self) -> Vec<ActionDescriptor> {
        default_os_capability_descriptors()
    }

    fn validate_params(&self, request: &ActionRequest) -> Result<(), ActionError> {
        match request.action.as_str() {
            CAP_SECURE_STORAGE_READ => {
                let _ = parse_storage_key(&request.params)?;
                let op = request
                    .params
                    .get("op")
                    .and_then(Value::as_str)
                    .unwrap_or("get");
                if !matches!(op, "get" | "has") {
                    return Err(invalid_params(format!("invalid op `{op}`")));
                }
                Ok(())
            }
            CAP_SECURE_STORAGE_WRITE => {
                let _ = parse_storage_key(&request.params)?;
                let op = request
                    .params
                    .get("op")
                    .and_then(Value::as_str)
                    .unwrap_or("set");
                match op {
                    "set" => {
                        let _ = parse_secret_bytes(&request.params)?;
                        Ok(())
                    }
                    "delete" => Ok(()),
                    other => Err(invalid_params(format!("invalid op `{other}`"))),
                }
            }
            CAP_PERMISSION_QUERY => {
                let _: OsPermission = parse_field(&request.params, "permission")?;
                Ok(())
            }
            CAP_PERMISSION_REQUEST => {
                let _: PermissionRequest = parse_value(&request.params)?;
                Ok(())
            }
            CAP_BIOMETRICS_AUTHENTICATE => {
                let op = request
                    .params
                    .get("op")
                    .and_then(Value::as_str)
                    .unwrap_or("authenticate");
                match op {
                    "availability" => Ok(()),
                    "authenticate" => {
                        if request
                            .params
                            .get("reason")
                            .and_then(Value::as_str)
                            .is_some_and(|s| !s.trim().is_empty())
                        {
                            Ok(())
                        } else {
                            Err(invalid_params(
                                "biometrics authenticate requires non-empty `reason`",
                            ))
                        }
                    }
                    other => Err(invalid_params(format!("invalid op `{other}`"))),
                }
            }
            CAP_CLIPBOARD_READ => {
                let _: ClipboardFormat = parse_field(&request.params, "format")?;
                Ok(())
            }
            CAP_CLIPBOARD_WRITE => {
                let _: ClipboardPayload = parse_field(&request.params, "payload")?;
                Ok(())
            }
            CAP_NOTIFICATION_SEND
            | CAP_SHARE
            | CAP_PICKER_OPEN
            | CAP_DEEPLINK_OPEN
            | CAP_DEVICE_OBSERVE => Ok(()),
            other => Err(ActionError::UnknownAction {
                action: other.to_string(),
            }),
        }
    }

    fn execute(&mut self, request: &ActionRequest) -> Result<Value, ActionError> {
        let output = match request.action.as_str() {
            CAP_SECURE_STORAGE_READ => self.execute_secure_storage_read(&request.params)?,
            CAP_SECURE_STORAGE_WRITE => self.execute_secure_storage_write(&request.params)?,
            CAP_PERMISSION_QUERY => self.execute_permission_query(&request.params)?,
            CAP_PERMISSION_REQUEST => self.execute_permission_request(&request.params)?,
            CAP_BIOMETRICS_AUTHENTICATE => self.execute_biometrics(&request.params)?,
            CAP_NOTIFICATION_SEND => self.execute_notification(&request.params)?,
            CAP_SHARE => self.execute_share(&request.params)?,
            CAP_PICKER_OPEN => self.execute_picker(&request.params)?,
            CAP_DEEPLINK_OPEN => self.execute_deeplink(&request.params)?,
            CAP_CLIPBOARD_READ => self.execute_clipboard_read(&request.params)?,
            CAP_CLIPBOARD_WRITE => self.execute_clipboard_write(&request.params)?,
            CAP_DEVICE_OBSERVE => self.execute_device_observe()?,
            other => {
                return Err(ActionError::UnknownAction {
                    action: other.to_string(),
                });
            }
        };
        self.record_execution(&request.action);
        Ok(output)
    }

    fn project_semantic_tree(&self) -> Result<SemanticTree, SemanticTreeError> {
        let mut builder = SemanticTreeBuilder::new();
        let total_calls: u64 = self.executed_counts.values().sum();
        let root = builder.set_root(
            SemanticNodeDraft::new(SemanticKey::new("os_capabilities")?, SemanticRole::Document)
                .with_label("OS Capabilities Gateway")
                .with_value(format!("executions={total_calls}")),
        )?;

        let domains: [(&str, &str, &[&str]); 8] = [
            (
                "os_capabilities/secure_storage",
                "Secure Storage",
                &[CAP_SECURE_STORAGE_READ, CAP_SECURE_STORAGE_WRITE],
            ),
            (
                "os_capabilities/permissions",
                "Permissions",
                &[CAP_PERMISSION_QUERY, CAP_PERMISSION_REQUEST],
            ),
            (
                "os_capabilities/biometrics",
                "Biometrics",
                &[CAP_BIOMETRICS_AUTHENTICATE],
            ),
            (
                "os_capabilities/notifications",
                "Notifications",
                &[CAP_NOTIFICATION_SEND],
            ),
            (
                "os_capabilities/share_and_picker",
                "Share & Picker",
                &[CAP_SHARE, CAP_PICKER_OPEN],
            ),
            (
                "os_capabilities/deeplink",
                "Deep Link",
                &[CAP_DEEPLINK_OPEN],
            ),
            (
                "os_capabilities/clipboard",
                "Clipboard",
                &[CAP_CLIPBOARD_READ, CAP_CLIPBOARD_WRITE],
            ),
            (
                "os_capabilities/device_state",
                "Device State",
                &[CAP_DEVICE_OBSERVE],
            ),
        ];

        for (key_str, label, actions) in domains {
            let count: u64 = actions
                .iter()
                .map(|name| self.executed_counts.get(*name).copied().unwrap_or(0))
                .sum();
            let value = if key_str == "os_capabilities/device_state" {
                match &self.last_device_state {
                    Some(snap) => format!(
                        "calls={count},network={:?},low_power={},thermal={:?}",
                        snap.network, snap.low_power_mode, snap.thermal_state
                    ),
                    None => format!("calls={count}"),
                }
            } else if key_str == "os_capabilities/permissions" {
                format!(
                    "calls={count},cached_permissions={}",
                    self.last_permissions.len()
                )
            } else {
                format!("calls={count}")
            };

            let mut draft =
                SemanticNodeDraft::new(SemanticKey::new(key_str)?, SemanticRole::Status)
                    .with_label(label)
                    .with_value(value);
            for &act in actions {
                draft = draft.with_action(ActionBinding::new(act));
            }
            builder.add_child(root, draft)?;
        }

        builder.build()
    }
}
