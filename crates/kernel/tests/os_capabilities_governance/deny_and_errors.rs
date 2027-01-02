use std::sync::Arc;

use ironside_core::agent::{
    ActionError, ActionLogOutcome, ActionRequest, Actor, ActorKind, ActorSelector, CapabilityRule,
    DispatchOutcome,
};
use ironside_core::os_capabilities::{
    BiometricAvailability, CAP_BIOMETRICS_AUTHENTICATE, CAP_CLIPBOARD_READ, CAP_CLIPBOARD_WRITE,
    CAP_DEEPLINK_OPEN, CAP_DEVICE_OBSERVE, CAP_NOTIFICATION_SEND, CAP_PERMISSION_QUERY,
    CAP_PERMISSION_REQUEST, CAP_PICKER_OPEN, CAP_SECURE_STORAGE_READ, CAP_SHARE, ClipboardFormat,
    ClipboardPayload, FilePickerRequest, MemoryOsCapabilities, OsCapabilityError,
    OsNotificationRequest, OsPermission, PermissionStatus, SecureStorageKey, ShareRequest,
};
use ironside_kernel::{
    AgentKernel, KernelConfig, OsCapabilitiesApp, OsCapabilityAuditVerdict, OsCapabilityGateway,
    os_capability_agent_governed_policy, os_capability_default_deny_policy,
};
use serde_json::json;

#[test]
fn default_deny_blocks_unauthorized_actors_and_records_audit_log() {
    let host = Arc::new(MemoryOsCapabilities::new());
    let mut gateway = OsCapabilityGateway::default_deny(Arc::clone(&host)).expect("mount");

    let agent = Actor::agent("assistant-01");
    let plugin = Actor::plugin("third-party-ext");

    let err_agent = gateway
        .secure_storage_get(agent.clone(), &SecureStorageKey::new("app", "token"))
        .expect_err("default-deny must reject unauthorized agent");
    assert!(matches!(err_agent, ActionError::PermissionDenied { .. }));

    let err_plugin = gateway
        .device_state(plugin.clone())
        .expect_err("default-deny must reject unauthorized plugin");
    assert!(matches!(err_plugin, ActionError::PermissionDenied { .. }));

    // Underlying host must never be touched on denied capability checks.
    assert_eq!(host.invocation_count(), 0);

    let audits = gateway.audit_records().expect("audit records");
    assert_eq!(audits.len(), 2);
    assert_eq!(audits[0].actor, agent);
    assert_eq!(audits[0].capability, CAP_SECURE_STORAGE_READ);
    assert_eq!(
        audits[0].target.as_ref().map(|k| k.as_str()),
        Some("os_capabilities/secure_storage")
    );
    assert_eq!(audits[0].verdict, OsCapabilityAuditVerdict::Denied);
    assert_eq!(audits[1].actor, plugin);
    assert_eq!(audits[1].capability, CAP_DEVICE_OBSERVE);
    assert_eq!(
        audits[1].target.as_ref().map(|k| k.as_str()),
        Some("os_capabilities/device_state")
    );
    assert_eq!(audits[1].verdict, OsCapabilityAuditVerdict::Denied);
}

#[test]
fn host_errors_and_direct_agent_kernel_mounting_preserve_audit_entries() {
    let host = Arc::new(MemoryOsCapabilities::new());
    host.set_permission_status(
        OsPermission::Microphone,
        PermissionStatus::PermanentlyDenied,
    );
    host.set_biometric_availability(BiometricAvailability::unavailable(
        "biometrics not enrolled",
    ));

    let policy = os_capability_default_deny_policy().with_rule(
        CapabilityRule::allow(ActorSelector::Kind {
            kind: ActorKind::Human,
        })
        .with_action_pattern("os.*"),
    );
    let mut kernel = AgentKernel::mount_with_config(
        OsCapabilitiesApp::new(Arc::clone(&host)),
        KernelConfig::default().with_policy(policy),
    )
    .expect("mount directly into AgentKernel");

    let human = Actor::human("carol");

    let query = kernel
        .dispatch(ActionRequest::new(
            human.clone(),
            CAP_PERMISSION_QUERY,
            json!({ "permission": "microphone" }),
        ))
        .expect("query succeeds");
    assert!(matches!(query, DispatchOutcome::Applied(_)));

    let perm_err = kernel
        .dispatch(ActionRequest::new(
            human.clone(),
            CAP_PERMISSION_REQUEST,
            json!({ "permission": "microphone" }),
        ))
        .expect_err("permanently denied surfaces as error");
    assert!(
        perm_err
            .to_string()
            .contains(OsCapabilityError::PermanentlyDenied.code())
    );

    let bio_err = kernel
        .dispatch(ActionRequest::new(
            human.clone(),
            CAP_BIOMETRICS_AUTHENTICATE,
            json!({ "op": "authenticate", "reason": "Unlock settings" }),
        ))
        .expect_err("unavailable biometrics surfaces as error");
    assert!(
        bio_err
            .to_string()
            .contains(OsCapabilityError::Unavailable.code())
    );

    let log = kernel.action_log().expect("action log");
    assert_eq!(log.len(), 3);
    assert!(matches!(log[0].outcome, ActionLogOutcome::Applied { .. }));
    assert!(matches!(log[1].outcome, ActionLogOutcome::Rejected { .. }));
    assert!(matches!(log[2].outcome, ActionLogOutcome::Rejected { .. }));
    assert!(kernel.semantic_tree().len() >= 9);
}

#[test]
fn plugin_default_deny_blocks_clipboard_share_deeplink_notifications_and_pickers_with_audit() {
    let host = Arc::new(MemoryOsCapabilities::new());
    let mut gateway =
        OsCapabilityGateway::new(Arc::clone(&host), os_capability_agent_governed_policy())
            .expect("mount governed gateway");

    let plugin = Actor::plugin("untrusted-community-plugin");

    assert!(matches!(
        gateway.clipboard_read(plugin.clone(), ClipboardFormat::ImageRgba),
        Err(ActionError::PermissionDenied { .. })
    ));
    assert!(matches!(
        gateway.clipboard_write(
            plugin.clone(),
            &ClipboardPayload::Text {
                text: "stolen".into(),
            },
        ),
        Err(ActionError::PermissionDenied { .. })
    ));
    assert!(matches!(
        gateway.share(
            plugin.clone(),
            &ShareRequest {
                text: Some("exfiltrate".into()),
                ..Default::default()
            },
        ),
        Err(ActionError::PermissionDenied { .. })
    ));
    assert!(matches!(
        gateway.deeplink_open_url(plugin.clone(), "https://attacker.invalid"),
        Err(ActionError::PermissionDenied { .. })
    ));
    assert!(matches!(
        gateway.notification_send(plugin.clone(), &OsNotificationRequest::new("Fake", "Alert"),),
        Err(ActionError::PermissionDenied { .. })
    ));
    assert!(matches!(
        gateway.pick_files(plugin.clone(), &FilePickerRequest::default()),
        Err(ActionError::PermissionDenied { .. })
    ));

    assert_eq!(host.invocation_count(), 0);

    let audits = gateway.audit_records().expect("audit records");
    assert_eq!(audits.len(), 6);
    let expected = [
        (CAP_CLIPBOARD_READ, "os_capabilities/clipboard"),
        (CAP_CLIPBOARD_WRITE, "os_capabilities/clipboard"),
        (CAP_SHARE, "os_capabilities/share_and_picker"),
        (CAP_DEEPLINK_OPEN, "os_capabilities/deeplink"),
        (CAP_NOTIFICATION_SEND, "os_capabilities/notifications"),
        (CAP_PICKER_OPEN, "os_capabilities/share_and_picker"),
    ];
    for (audit, (cap, target)) in audits.iter().zip(expected) {
        assert_eq!(audit.actor, plugin);
        assert_eq!(audit.capability, cap);
        assert_eq!(audit.target.as_ref().map(|k| k.as_str()), Some(target));
        assert_eq!(audit.verdict, OsCapabilityAuditVerdict::Denied);
    }
}
