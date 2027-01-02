use std::sync::Arc;

use ironside_core::agent::{
    ActionError, Actor, ActorKind, ActorSelector, ApprovalDecision, ApprovalStatus, DispatchOutcome,
};
use ironside_core::os_capabilities::{
    BiometricAuthRequest, BiometricAuthResult, BiometricKind, CAP_BIOMETRICS_AUTHENTICATE,
    CAP_CLIPBOARD_READ, CAP_DEVICE_OBSERVE, CAP_PERMISSION_REQUEST, CAP_SECURE_STORAGE_READ,
    CAP_SECURE_STORAGE_WRITE, CAP_SHARE, ClipboardFormat, ClipboardImagePayload, ClipboardPayload,
    DeviceStateSnapshot, MemoryOsCapabilities, NetworkConnectivity, OsCapabilityHost, OsPermission,
    PermissionRequest, PowerSource, SecureStorageEntry, SecureStorageKey, ShareRequest,
    ThermalState,
};
use ironside_kernel::{
    OsCapabilityAuditVerdict, OsCapabilityGateway, os_capability_agent_governed_policy,
    require_approval_for_high_sensitivity_os,
};
use serde_json::json;

#[test]
fn high_sensitivity_capabilities_park_for_approval_and_execute_only_when_approved() {
    let host = Arc::new(MemoryOsCapabilities::new());
    host.secure_storage_set(&SecureStorageEntry::from_utf8(
        "com.ironside.vault",
        "api_key",
        "secret-9988",
    ))
    .expect("seed secret");
    let baseline_calls = host.invocation_count();

    let mut gateway =
        OsCapabilityGateway::new(Arc::clone(&host), os_capability_agent_governed_policy())
            .expect("mount governed gateway");

    let agent = Actor::agent("copilot");
    let human = Actor::human("alice");

    // 1. Read-only device observation is directly allowed for Agent under governed policy.
    host.set_device_state(DeviceStateSnapshot {
        network: NetworkConnectivity::Cellular,
        network_metered: true,
        battery_level_percent: Some(12),
        charging: false,
        power_source: PowerSource::Battery,
        low_power_mode: true,
        thermal_state: ThermalState::Serious,
    });
    let DispatchOutcome::Applied(device_out) = gateway
        .device_state(agent.clone())
        .expect("observe allowed")
    else {
        panic!("expected direct application for os.device.observe");
    };
    assert_eq!(device_out.output["low_power_mode"], json!(true));
    assert_eq!(device_out.output["thermal_state"], json!("serious"));
    assert_eq!(host.invocation_count(), baseline_calls + 1);

    // 2. High-sensitivity secure_storage.read must park for Approval without touching host.
    let DispatchOutcome::PendingApproval(pending) = gateway
        .secure_storage_get(
            agent.clone(),
            &SecureStorageKey::new("com.ironside.vault", "api_key"),
        )
        .expect("parks for approval")
    else {
        panic!("expected PendingApproval for os.secure_storage.read");
    };
    assert_eq!(pending.request.action, CAP_SECURE_STORAGE_READ);
    assert_eq!(gateway.pending_approvals().len(), 1);
    assert_eq!(
        host.invocation_count(),
        baseline_calls + 1,
        "host must not be invoked while approval is pending"
    );

    // 3. Agent self-approval is strictly forbidden by AgentKernel.
    let self_approve = gateway.decide_approval(
        pending.id,
        agent.clone(),
        ApprovalDecision::Approve {
            reason: Some("self-approve attempt".into()),
        },
    );
    assert!(matches!(
        self_approve,
        Err(ActionError::PermissionDenied { .. })
    ));
    assert_eq!(host.invocation_count(), baseline_calls + 1);

    // 4. Human approves -> underlying host executes and returns credential.
    let resolution = gateway
        .decide_approval(
            pending.id,
            human.clone(),
            ApprovalDecision::Approve {
                reason: Some("verified task scope".into()),
            },
        )
        .expect("human approval succeeds");
    assert_eq!(resolution.approval.status, ApprovalStatus::Approved);
    let outcome = resolution.outcome.expect("applied outcome");
    assert_eq!(outcome.output["found"], json!(true));
    assert_eq!(outcome.output["secret_utf8"], json!("secret-9988"));
    assert_eq!(host.invocation_count(), baseline_calls + 2);

    // 5. Verify deterministic ActionLog audit trail contains Actor, capability, target, and verdicts.
    let audits = gateway.audit_records().expect("audit records");
    assert_eq!(audits.len(), 3);
    assert_eq!(audits[0].capability, CAP_DEVICE_OBSERVE);
    assert_eq!(
        audits[0].target.as_ref().map(|k| k.as_str()),
        Some("os_capabilities/device_state")
    );
    assert_eq!(audits[0].verdict, OsCapabilityAuditVerdict::Applied);
    assert_eq!(audits[1].capability, CAP_SECURE_STORAGE_READ);
    assert_eq!(
        audits[1].target.as_ref().map(|k| k.as_str()),
        Some("os_capabilities/secure_storage")
    );
    assert_eq!(audits[1].verdict, OsCapabilityAuditVerdict::PendingApproval);
    assert_eq!(audits[1].approval_id, Some(pending.id));
    assert_eq!(audits[2].capability, CAP_SECURE_STORAGE_READ);
    assert_eq!(
        audits[2].target.as_ref().map(|k| k.as_str()),
        Some("os_capabilities/secure_storage")
    );
    assert_eq!(audits[2].verdict, OsCapabilityAuditVerdict::Approved);
    assert_eq!(audits[2].decided_by.as_ref(), Some(&human));
}

#[test]
fn rejected_approval_never_invokes_underlying_os_host() {
    let host = Arc::new(MemoryOsCapabilities::new());
    let mut gateway =
        OsCapabilityGateway::new(Arc::clone(&host), os_capability_agent_governed_policy())
            .expect("mount governed gateway");

    let agent = Actor::agent("autonomous-bot");
    let human = Actor::human("reviewer");

    let DispatchOutcome::PendingApproval(pending_write) = gateway
        .secure_storage_set(
            agent.clone(),
            &SecureStorageEntry::from_utf8("corp.sso", "session", "overwrite-secret"),
        )
        .expect("parks for approval")
    else {
        panic!("expected PendingApproval for os.secure_storage.write");
    };
    assert_eq!(host.invocation_count(), 0);

    let resolution = gateway
        .decide_approval(
            pending_write.id,
            human.clone(),
            ApprovalDecision::Reject {
                reason: "agent must not overwrite SSO session".into(),
            },
        )
        .expect("reject succeeds");
    assert_eq!(resolution.approval.status, ApprovalStatus::Rejected);
    assert!(resolution.outcome.is_none());

    // Host was never touched and credential was not stored.
    assert_eq!(host.invocation_count(), 0);
    assert!(
        !host
            .secure_storage_has(&SecureStorageKey::new("corp.sso", "session"))
            .unwrap()
    );

    let audits = gateway.audit_records().expect("audit records");
    assert_eq!(audits.len(), 2);
    assert_eq!(audits[0].verdict, OsCapabilityAuditVerdict::PendingApproval);
    assert_eq!(audits[1].capability, CAP_SECURE_STORAGE_WRITE);
    assert_eq!(
        audits[1].verdict,
        OsCapabilityAuditVerdict::ApprovalRejected
    );
    assert_eq!(audits[1].decided_by.as_ref(), Some(&human));
}

#[test]
fn high_sensitivity_policy_gates_permissions_biometrics_share_and_clipboard_image_read() {
    let host = Arc::new(MemoryOsCapabilities::new());
    host.clipboard_write(&ClipboardPayload::Image(ClipboardImagePayload {
        width: 1,
        height: 1,
        rgba: vec![10, 20, 30, 255],
    }))
    .expect("seed clipboard image");
    host.push_biometric_auth_result(Ok(BiometricAuthResult {
        authenticated: true,
        used_kind: BiometricKind::Fingerprint,
    }));

    // Even Human can be explicitly gated for high-sensitivity OS calls via policy rule.
    let policy = os_capability_agent_governed_policy().with_rule(
        require_approval_for_high_sensitivity_os(ActorSelector::Kind {
            kind: ActorKind::Human,
        }),
    );
    let mut gateway = OsCapabilityGateway::new(Arc::clone(&host), policy).expect("mount");

    let human = Actor::human("bob");
    let system = Actor::system("policy-approver");

    let high_sens_calls = [
        (
            CAP_PERMISSION_REQUEST,
            gateway
                .permission_request(
                    human.clone(),
                    &PermissionRequest::new(OsPermission::Camera).with_rationale("scan QR"),
                )
                .expect("permission request parks"),
        ),
        (
            CAP_BIOMETRICS_AUTHENTICATE,
            gateway
                .biometrics_authenticate(human.clone(), &BiometricAuthRequest::new("Confirm sign"))
                .expect("biometrics parks"),
        ),
        (
            CAP_SHARE,
            gateway
                .share(
                    human.clone(),
                    &ShareRequest {
                        text: Some("Confidential".into()),
                        ..Default::default()
                    },
                )
                .expect("share parks"),
        ),
        (
            CAP_CLIPBOARD_READ,
            gateway
                .clipboard_read(human.clone(), ClipboardFormat::ImageRgba)
                .expect("clipboard image read parks"),
        ),
    ];

    for (expected_cap, outcome) in high_sens_calls {
        let DispatchOutcome::PendingApproval(rec) = outcome else {
            panic!("expected PendingApproval for {expected_cap}");
        };
        assert_eq!(rec.request.action, expected_cap);
    }

    // Approve clipboard image read and verify actual payload returned.
    let clipboard_id = gateway
        .pending_approvals()
        .into_iter()
        .find(|rec| rec.request.action == CAP_CLIPBOARD_READ)
        .expect("clipboard approval pending")
        .id;
    let approved = gateway
        .decide_approval(
            clipboard_id,
            system,
            ApprovalDecision::Approve {
                reason: Some("user explicitly pasted screenshot".into()),
            },
        )
        .expect("approve clipboard read");
    let payload = approved.outcome.expect("outcome").output;
    assert_eq!(payload["kind"], json!("image"));
    assert_eq!(payload["width"], json!(1));
}
