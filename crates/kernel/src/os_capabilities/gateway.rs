//! High-level governed OS capability gateway backed by [`AgentKernel`].

use ironside_core::agent::{
    ActionError, ActionLogEntry, ActionRequest, Actor, ApprovalDecision, ApprovalId,
    ApprovalRecord, CapabilityPolicy, DispatchOutcome,
};
use ironside_core::os_capabilities::{
    BiometricAuthRequest, CAP_BIOMETRICS_AUTHENTICATE, CAP_CLIPBOARD_READ, CAP_CLIPBOARD_WRITE,
    CAP_DEEPLINK_OPEN, CAP_DEVICE_OBSERVE, CAP_NOTIFICATION_SEND, CAP_PERMISSION_QUERY,
    CAP_PERMISSION_REQUEST, CAP_PICKER_OPEN, CAP_SECURE_STORAGE_READ, CAP_SECURE_STORAGE_WRITE,
    CAP_SHARE, ClipboardFormat, ClipboardPayload, FilePickerRequest, MediaPickerRequest,
    OsCapabilityHost, OsNotificationRequest, OsPermission, PermissionRequest, SaveFileRequest,
    SchemeRegistrationRequest, SecureStorageEntry, SecureStorageKey, ShareRequest,
};
use serde::Serialize;
use serde_json::{Value, json};

use crate::config::KernelConfig;
use crate::pipeline::{AgentKernel, ApprovalResolution};
use crate::store::{InMemoryKernelStore, KernelMountError, KernelStore, StoreError};

use super::app::OsCapabilitiesApp;
use super::audit::{OsCapabilityAuditEntry, domain_semantic_key};
use super::policy::os_capability_default_deny_policy;

/// High-level governed OS capability gateway backed by [`AgentKernel`].
pub struct OsCapabilityGateway<H: OsCapabilityHost, St: KernelStore = InMemoryKernelStore> {
    kernel: AgentKernel<OsCapabilitiesApp<H>, St>,
}

impl<H: OsCapabilityHost> OsCapabilityGateway<H, InMemoryKernelStore> {
    /// Mounts `host` behind `AgentKernel` with a strict Default-Deny [`CapabilityPolicy`].
    pub fn default_deny(host: H) -> Result<Self, KernelMountError> {
        Self::new(host, os_capability_default_deny_policy())
    }

    /// Mounts `host` behind `AgentKernel` with the supplied [`CapabilityPolicy`].
    pub fn new(host: H, policy: CapabilityPolicy) -> Result<Self, KernelMountError> {
        let config = KernelConfig::default()
            .with_policy(policy)
            .with_human_attached(true);
        Self::with_config(host, config)
    }

    /// Mounts `host` behind `AgentKernel` with an explicit [`KernelConfig`].
    pub fn with_config(host: H, config: KernelConfig) -> Result<Self, KernelMountError> {
        let kernel = AgentKernel::mount_with_config(OsCapabilitiesApp::new(host), config)?;
        Ok(Self { kernel })
    }
}

impl<H: OsCapabilityHost, St: KernelStore> OsCapabilityGateway<H, St> {
    /// Mounts `host` onto a custom durable [`KernelStore`].
    pub fn with_store(host: H, config: KernelConfig, store: St) -> Result<Self, KernelMountError> {
        let kernel = AgentKernel::mount_with_store(OsCapabilitiesApp::new(host), config, store)?;
        Ok(Self { kernel })
    }

    pub fn kernel(&self) -> &AgentKernel<OsCapabilitiesApp<H>, St> {
        &self.kernel
    }

    pub fn kernel_mut(&mut self) -> &mut AgentKernel<OsCapabilitiesApp<H>, St> {
        &mut self.kernel
    }

    pub fn host(&self) -> &H {
        self.kernel.app().host()
    }

    /// Dispatches a raw `os.*` [`ActionRequest`] through the full `AgentKernel` pipeline.
    pub fn dispatch(&mut self, request: ActionRequest) -> Result<DispatchOutcome, ActionError> {
        self.kernel.dispatch(request)
    }

    fn dispatch_targeted(
        &mut self,
        actor: Actor,
        capability: &str,
        params: Value,
    ) -> Result<DispatchOutcome, ActionError> {
        let mut request = ActionRequest::new(actor, capability, params);
        if let Some(target) = domain_semantic_key(capability) {
            request = request.with_target(target);
        }
        self.dispatch(request)
    }

    /// Approves, rejects, or cancels a pending OS capability approval record.
    pub fn decide_approval(
        &mut self,
        id: ApprovalId,
        decided_by: Actor,
        decision: ApprovalDecision,
    ) -> Result<ApprovalResolution, ActionError> {
        self.kernel.decide_approval(id, decided_by, decision)
    }

    pub fn pending_approvals(&self) -> Vec<&ApprovalRecord> {
        self.kernel.pending_approvals()
    }

    pub fn action_log(&self) -> Result<Vec<ActionLogEntry>, StoreError> {
        self.kernel.action_log()
    }

    /// Returns deterministic audit records for all `os.*` capability decisions persisted in
    /// `ActionLog`.
    pub fn audit_records(&self) -> Result<Vec<OsCapabilityAuditEntry>, StoreError> {
        let entries = self.kernel.action_log()?;
        Ok(entries
            .iter()
            .filter_map(OsCapabilityAuditEntry::from_action_log)
            .collect())
    }

    // -----------------------------------------------------------------------
    // Typed convenience methods (all routed through `AgentKernel::dispatch`)
    // -----------------------------------------------------------------------

    pub fn secure_storage_get(
        &mut self,
        actor: Actor,
        key: &SecureStorageKey,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(
            actor,
            CAP_SECURE_STORAGE_READ,
            json!({ "op": "get", "service": key.service, "account": key.account }),
        )
    }

    pub fn secure_storage_has(
        &mut self,
        actor: Actor,
        key: &SecureStorageKey,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(
            actor,
            CAP_SECURE_STORAGE_READ,
            json!({ "op": "has", "service": key.service, "account": key.account }),
        )
    }

    pub fn secure_storage_set(
        &mut self,
        actor: Actor,
        entry: &SecureStorageEntry,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(
            actor,
            CAP_SECURE_STORAGE_WRITE,
            json!({
                "op": "set",
                "service": entry.service,
                "account": entry.account,
                "secret": entry.secret,
            }),
        )
    }

    pub fn secure_storage_delete(
        &mut self,
        actor: Actor,
        key: &SecureStorageKey,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(
            actor,
            CAP_SECURE_STORAGE_WRITE,
            json!({ "op": "delete", "service": key.service, "account": key.account }),
        )
    }

    pub fn permission_query(
        &mut self,
        actor: Actor,
        permission: OsPermission,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(
            actor,
            CAP_PERMISSION_QUERY,
            json!({ "permission": permission }),
        )
    }

    pub fn permission_request(
        &mut self,
        actor: Actor,
        request: &PermissionRequest,
    ) -> Result<DispatchOutcome, ActionError> {
        let params = serialize_params(request)?;
        self.dispatch_targeted(actor, CAP_PERMISSION_REQUEST, params)
    }

    pub fn biometrics_availability(
        &mut self,
        actor: Actor,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(
            actor,
            CAP_BIOMETRICS_AUTHENTICATE,
            json!({ "op": "availability" }),
        )
    }

    pub fn biometrics_authenticate(
        &mut self,
        actor: Actor,
        request: &BiometricAuthRequest,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(
            actor,
            CAP_BIOMETRICS_AUTHENTICATE,
            json!({
                "op": "authenticate",
                "reason": request.reason,
                "allow_device_credential_fallback": request.allow_device_credential_fallback,
                "cancel_label": request.cancel_label,
            }),
        )
    }

    pub fn notification_send(
        &mut self,
        actor: Actor,
        request: &OsNotificationRequest,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(
            actor,
            CAP_NOTIFICATION_SEND,
            json!({ "op": "send", "request": serialize_params(request)? }),
        )
    }

    pub fn notification_cancel(
        &mut self,
        actor: Actor,
        id: &str,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(
            actor,
            CAP_NOTIFICATION_SEND,
            json!({ "op": "cancel", "id": id }),
        )
    }

    pub fn notification_request_push_token(
        &mut self,
        actor: Actor,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(
            actor,
            CAP_NOTIFICATION_SEND,
            json!({ "op": "request_push_token" }),
        )
    }

    pub fn share(
        &mut self,
        actor: Actor,
        request: &ShareRequest,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(actor, CAP_SHARE, serialize_params(request)?)
    }

    pub fn pick_files(
        &mut self,
        actor: Actor,
        request: &FilePickerRequest,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(
            actor,
            CAP_PICKER_OPEN,
            json!({ "op": "pick_files", "request": serialize_params(request)? }),
        )
    }

    pub fn pick_media(
        &mut self,
        actor: Actor,
        request: &MediaPickerRequest,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(
            actor,
            CAP_PICKER_OPEN,
            json!({ "op": "pick_media", "request": serialize_params(request)? }),
        )
    }

    pub fn save_file(
        &mut self,
        actor: Actor,
        request: &SaveFileRequest,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(
            actor,
            CAP_PICKER_OPEN,
            json!({ "op": "save_file", "request": serialize_params(request)? }),
        )
    }

    pub fn deeplink_initial_links(&mut self, actor: Actor) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(actor, CAP_DEEPLINK_OPEN, json!({ "op": "initial_links" }))
    }

    pub fn deeplink_open_url(
        &mut self,
        actor: Actor,
        url: &str,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(
            actor,
            CAP_DEEPLINK_OPEN,
            json!({ "op": "open_url", "url": url }),
        )
    }

    pub fn deeplink_register_scheme(
        &mut self,
        actor: Actor,
        request: &SchemeRegistrationRequest,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(
            actor,
            CAP_DEEPLINK_OPEN,
            json!({ "op": "register_scheme", "request": serialize_params(request)? }),
        )
    }

    pub fn clipboard_read(
        &mut self,
        actor: Actor,
        format: ClipboardFormat,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(actor, CAP_CLIPBOARD_READ, json!({ "format": format }))
    }

    pub fn clipboard_write(
        &mut self,
        actor: Actor,
        payload: &ClipboardPayload,
    ) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(
            actor,
            CAP_CLIPBOARD_WRITE,
            json!({ "payload": serialize_params(payload)? }),
        )
    }

    pub fn device_state(&mut self, actor: Actor) -> Result<DispatchOutcome, ActionError> {
        self.dispatch_targeted(actor, CAP_DEVICE_OBSERVE, json!({}))
    }
}

fn serialize_params<T: Serialize>(value: &T) -> Result<Value, ActionError> {
    serde_json::to_value(value).map_err(|err| ActionError::InvalidParams {
        reason: err.to_string(),
    })
}
