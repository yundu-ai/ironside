use ironside_core::agent::{ActionError, Actor, DispatchOutcome};
use ironside_core::os_capabilities::{
    BiometricAuthRequest, ClipboardImagePayload, ClipboardPayload, FilePickerRequest, MediaKind,
    MediaPickerRequest, OsCapabilityHost, OsNotificationAction, OsNotificationRequest,
    OsPermission, PermissionRequest, SaveFileRequest, SchemeRegistrationRequest,
    SecureStorageEntry, SecureStorageKey, ShareRequest,
};
use ironside_kernel::{OsCapabilityGateway, os_capability_agent_governed_policy};
use serde_json::Value;

/// Structured, platform-agnostic outcome produced by business code consuming governed OS calls.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WorkflowOutcome {
    Applied(Value),
    PendingApproval,
    Denied(String),
    Unavailable(String),
    Unsupported(String),
    InvalidInput(String),
    OtherError(String),
}

impl WorkflowOutcome {
    pub(crate) fn from_dispatch(result: Result<DispatchOutcome, ActionError>) -> Self {
        match result {
            Ok(DispatchOutcome::Applied(out)) => Self::Applied(out.output),
            Ok(DispatchOutcome::PendingApproval(_)) => Self::PendingApproval,
            Err(ActionError::PermissionDenied { reason, .. }) => Self::Denied(reason),
            Err(ActionError::InvalidParams { reason }) => Self::InvalidInput(reason),
            Err(ActionError::ExecutionFailed { reason }) => {
                if reason.contains("[denied]") || reason.contains("[permanently_denied]") {
                    Self::Denied(reason)
                } else if reason.contains("[unavailable]") {
                    Self::Unavailable(reason)
                } else if reason.contains("[unsupported]") {
                    Self::Unsupported(reason)
                } else {
                    Self::OtherError(reason)
                }
            }
            Err(other) => Self::OtherError(other.to_string()),
        }
    }

    pub(crate) fn is_applied(&self) -> bool {
        matches!(self, Self::Applied(_))
    }

    pub(crate) fn is_structured_error_or_applied(&self) -> bool {
        matches!(
            self,
            Self::Applied(_)
                | Self::Denied(_)
                | Self::Unavailable(_)
                | Self::Unsupported(_)
                | Self::InvalidInput(_)
        )
    }
}

/// Summary report returned by executing all 8 OS capability domains via zero-platform-branch
/// business logic.
#[derive(Debug)]
pub(crate) struct AllEightCapabilitiesReport {
    pub(crate) secure_storage_roundtrip: WorkflowOutcome,
    pub(crate) permission_query: WorkflowOutcome,
    pub(crate) permission_request: WorkflowOutcome,
    pub(crate) biometrics_availability: WorkflowOutcome,
    pub(crate) biometrics_auth: WorkflowOutcome,
    pub(crate) notification_send: WorkflowOutcome,
    pub(crate) notification_cancel: WorkflowOutcome,
    pub(crate) notification_push_token: WorkflowOutcome,
    pub(crate) share: WorkflowOutcome,
    pub(crate) pick_files: WorkflowOutcome,
    pub(crate) pick_media: WorkflowOutcome,
    pub(crate) save_file: WorkflowOutcome,
    pub(crate) deeplink_register: WorkflowOutcome,
    pub(crate) deeplink_initial: WorkflowOutcome,
    pub(crate) deeplink_open: WorkflowOutcome,
    pub(crate) clipboard_text: WorkflowOutcome,
    pub(crate) clipboard_html: WorkflowOutcome,
    pub(crate) clipboard_image: WorkflowOutcome,
    pub(crate) clipboard_files: WorkflowOutcome,
    pub(crate) device_state: WorkflowOutcome,
}

/// Zero-platform-branch business service consuming all 8 native OS capabilities strictly through
/// [`OsCapabilityGateway`] and the unified [`OsCapabilityHost`] protocol.
pub(crate) struct WorkspaceOsWorkflow<H: OsCapabilityHost> {
    pub(crate) gateway: OsCapabilityGateway<H>,
}

impl<H: OsCapabilityHost> WorkspaceOsWorkflow<H> {
    pub(crate) fn new(host: H) -> Self {
        let gateway = OsCapabilityGateway::new(host, os_capability_agent_governed_policy())
            .expect("mount governed OS capability gateway");
        Self { gateway }
    }

    pub(crate) fn run_all_eight_domains(&mut self, actor: &Actor) -> AllEightCapabilitiesReport {
        // 1. SecureStorage
        let key = SecureStorageKey::new("com.ironside.workspace", "sync_token");
        let entry = SecureStorageEntry::from_utf8(
            "com.ironside.workspace",
            "sync_token",
            "tok_live_987654",
        );
        let secure_storage_roundtrip = match WorkflowOutcome::from_dispatch(
            self.gateway.secure_storage_set(actor.clone(), &entry),
        ) {
            WorkflowOutcome::Applied(_) => {
                let got = WorkflowOutcome::from_dispatch(
                    self.gateway.secure_storage_get(actor.clone(), &key),
                );
                let _ = self.gateway.secure_storage_delete(actor.clone(), &key);
                got
            }
            other => other,
        };

        // 2. Permissions
        let permission_query = WorkflowOutcome::from_dispatch(
            self.gateway
                .permission_query(actor.clone(), OsPermission::Camera),
        );
        let permission_request = WorkflowOutcome::from_dispatch(self.gateway.permission_request(
            actor.clone(),
            &PermissionRequest::new(OsPermission::Camera).with_rationale("Capture document scans"),
        ));

        // 3. Biometrics
        let biometrics_availability =
            WorkflowOutcome::from_dispatch(self.gateway.biometrics_availability(actor.clone()));
        let biometrics_auth = WorkflowOutcome::from_dispatch(
            self.gateway.biometrics_authenticate(
                actor.clone(),
                &BiometricAuthRequest::new("Confirm workspace secret export")
                    .with_device_credential_fallback(true),
            ),
        );

        // 4. Notifications
        let mut notif_req =
            OsNotificationRequest::new("Workspace Sync", "All documents synchronized");
        notif_req.subtitle = Some("Ironside Desktop".into());
        notif_req.actions.push(OsNotificationAction {
            id: "open".into(),
            label: "Open Workspace".into(),
        });
        let notification_send = WorkflowOutcome::from_dispatch(
            self.gateway.notification_send(actor.clone(), &notif_req),
        );
        let cancel_id = match &notification_send {
            WorkflowOutcome::Applied(val) => val["id"].as_str().unwrap_or("1").to_string(),
            _ => "1".to_string(),
        };
        let notification_cancel = WorkflowOutcome::from_dispatch(
            self.gateway.notification_cancel(actor.clone(), &cancel_id),
        );
        let notification_push_token = WorkflowOutcome::from_dispatch(
            self.gateway.notification_request_push_token(actor.clone()),
        );

        // 5. Share & Pickers
        let share = WorkflowOutcome::from_dispatch(self.gateway.share(
            actor.clone(),
            &ShareRequest {
                title: Some("Ironside Architecture Brief".into()),
                text: Some("Six-platform native parity summary".into()),
                url: Some("https://ironside.dev/docs/os-capabilities".into()),
                file_paths: vec!["/tmp/brief.pdf".into()],
            },
        ));
        let pick_files = WorkflowOutcome::from_dispatch(self.gateway.pick_files(
            actor.clone(),
            &FilePickerRequest {
                title: Some("Attach project files".into()),
                multiple: true,
                directory: false,
                filters: vec![],
                default_directory: None,
            },
        ));
        let pick_media = WorkflowOutcome::from_dispatch(self.gateway.pick_media(
            actor.clone(),
            &MediaPickerRequest {
                title: Some("Insert image".into()),
                kind: MediaKind::Image,
                multiple: true,
                max_items: Some(4),
            },
        ));
        let save_file = WorkflowOutcome::from_dispatch(self.gateway.save_file(
            actor.clone(),
            &SaveFileRequest {
                title: Some("Export workspace snapshot".into()),
                suggested_name: Some("workspace.json".into()),
                filters: vec![],
                default_directory: None,
            },
        ));

        // 6. DeepLink
        let deeplink_register =
            WorkflowOutcome::from_dispatch(self.gateway.deeplink_register_scheme(
                actor.clone(),
                &SchemeRegistrationRequest {
                    scheme: "ironside".into(),
                    display_name: "Ironside".into(),
                    bundle_id: Some("ai.yundu.ironside".into()),
                },
            ));
        let deeplink_initial =
            WorkflowOutcome::from_dispatch(self.gateway.deeplink_initial_links(actor.clone()));
        let deeplink_open = WorkflowOutcome::from_dispatch(
            self.gateway
                .deeplink_open_url(actor.clone(), "https://ironside.dev/welcome"),
        );

        // 7. Multimodal Clipboard (Text / HTML / RGBA8 Image / Files)
        let clipboard_text = self.write_then_read_clipboard(
            actor,
            &ClipboardPayload::Text {
                text: "Ironside unified clipboard".into(),
            },
        );
        let clipboard_html = self.write_then_read_clipboard(
            actor,
            &ClipboardPayload::Html {
                html: "<strong>Ironside</strong>".into(),
                alt_text: Some("Ironside".into()),
            },
        );
        let clipboard_image = self.write_then_read_clipboard(
            actor,
            &ClipboardPayload::Image(ClipboardImagePayload {
                width: 2,
                height: 1,
                rgba: vec![255, 0, 0, 255, 0, 255, 0, 255],
            }),
        );
        let clipboard_files = self.write_then_read_clipboard(
            actor,
            &ClipboardPayload::Files {
                paths: vec!["/tmp/a.txt".into(), "/tmp/b.png".into()],
            },
        );

        // 8. DeviceState
        let device_state = WorkflowOutcome::from_dispatch(self.gateway.device_state(actor.clone()));

        AllEightCapabilitiesReport {
            secure_storage_roundtrip,
            permission_query,
            permission_request,
            biometrics_availability,
            biometrics_auth,
            notification_send,
            notification_cancel,
            notification_push_token,
            share,
            pick_files,
            pick_media,
            save_file,
            deeplink_register,
            deeplink_initial,
            deeplink_open,
            clipboard_text,
            clipboard_html,
            clipboard_image,
            clipboard_files,
            device_state,
        }
    }

    fn write_then_read_clipboard(
        &mut self,
        actor: &Actor,
        payload: &ClipboardPayload,
    ) -> WorkflowOutcome {
        match WorkflowOutcome::from_dispatch(self.gateway.clipboard_write(actor.clone(), payload)) {
            WorkflowOutcome::Applied(_) => WorkflowOutcome::from_dispatch(
                self.gateway.clipboard_read(actor.clone(), payload.format()),
            ),
            other => other,
        }
    }
}
