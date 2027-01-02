use std::sync::Arc;

use ironside_core::agent::{Actor, ApprovalDecision, ApprovalStatus, DispatchOutcome};
use ironside_core::os_capabilities::{
    BiometricAvailability, BiometricKind, CAP_CLIPBOARD_READ, CAP_DEEPLINK_OPEN,
    CAP_DEVICE_OBSERVE, CAP_SECURE_STORAGE_READ, CAP_SHARE, ClipboardFormat, ClipboardImagePayload,
    ClipboardPayload, DeepLinkRecord, DeviceStateSnapshot, MemoryOsCapabilities,
    NetworkConnectivity, OsCapabilityError, OsCapabilityHost, OsPermission, PermissionStatus,
    PickedItem, PowerSource, SecureStorageEntry, SecureStorageKey, ShareRequest, ThermalState,
};
use ironside_kernel::OsCapabilityAuditVerdict;
use serde_json::json;

use super::workflow::{WorkflowOutcome, WorkspaceOsWorkflow};

#[test]
fn zero_platform_branch_workflow_drives_all_eight_capabilities_end_to_end() {
    let host = Arc::new(MemoryOsCapabilities::new());
    host.set_pick_files_outcome(Ok(vec![PickedItem {
        path_or_uri: "/workspace/spec.md".into(),
        display_name: Some("spec.md".into()),
        mime_type: Some("text/markdown".into()),
        size_bytes: Some(1024),
    }]));
    host.set_pick_media_outcome(Ok(vec![PickedItem {
        path_or_uri: "/workspace/preview.png".into(),
        display_name: Some("preview.png".into()),
        mime_type: Some("image/png".into()),
        size_bytes: Some(8192),
    }]));
    host.set_save_file_outcome(Ok(Some(PickedItem {
        path_or_uri: "/workspace/workspace.json".into(),
        display_name: Some("workspace.json".into()),
        mime_type: Some("application/json".into()),
        size_bytes: None,
    })));
    host.set_initial_links(vec![DeepLinkRecord {
        url: "ironside://workspace/doc?id=42".into(),
        scheme: "ironside".into(),
        is_universal: false,
    }]);
    host.set_device_state(DeviceStateSnapshot {
        network: NetworkConnectivity::Wifi,
        network_metered: false,
        battery_level_percent: Some(87),
        charging: true,
        power_source: PowerSource::Ac,
        low_power_mode: false,
        thermal_state: ThermalState::Nominal,
    });

    let mut workflow = WorkspaceOsWorkflow::new(Arc::clone(&host));
    let human = Actor::human("desktop-user");
    let report = workflow.run_all_eight_domains(&human);

    assert!(report.secure_storage_roundtrip.is_applied());
    if let WorkflowOutcome::Applied(val) = report.secure_storage_roundtrip {
        assert_eq!(val["found"], json!(true));
        assert_eq!(val["secret_utf8"], json!("tok_live_987654"));
    }
    assert!(report.permission_query.is_applied());
    assert!(report.permission_request.is_applied());
    assert!(report.biometrics_availability.is_applied());
    assert!(report.biometrics_auth.is_applied());
    assert!(report.notification_send.is_applied());
    assert!(report.notification_cancel.is_applied());
    assert!(report.notification_push_token.is_applied());
    assert!(report.share.is_applied());
    assert!(report.pick_files.is_applied());
    assert!(report.pick_media.is_applied());
    assert!(report.save_file.is_applied());
    assert!(report.deeplink_register.is_applied());
    assert!(report.deeplink_initial.is_applied());
    assert!(report.deeplink_open.is_applied());
    assert_eq!(
        report.clipboard_text,
        WorkflowOutcome::Applied(json!({ "kind": "text", "text": "Ironside unified clipboard" }))
    );
    assert_eq!(
        report.clipboard_html,
        WorkflowOutcome::Applied(json!({
            "kind": "html",
            "html": "<strong>Ironside</strong>",
            "alt_text": "Ironside"
        }))
    );
    assert_eq!(
        report.clipboard_image,
        WorkflowOutcome::Applied(json!({
            "kind": "image",
            "width": 2,
            "height": 1,
            "rgba": [255, 0, 0, 255, 0, 255, 0, 255]
        }))
    );
    assert_eq!(
        report.clipboard_files,
        WorkflowOutcome::Applied(json!({
            "kind": "files",
            "paths": ["/tmp/a.txt", "/tmp/b.png"]
        }))
    );
    assert_eq!(
        report.device_state,
        WorkflowOutcome::Applied(json!({
            "network": "wifi",
            "network_metered": false,
            "battery_level_percent": 87,
            "charging": true,
            "power_source": "ac",
            "low_power_mode": false,
            "thermal_state": "nominal"
        }))
    );

    // Semantic tree projects root + all 8 OS capability domains without leaking secrets.
    let tree = workflow.gateway.kernel().semantic_tree();
    assert_eq!(tree.len(), 9);
    let audits = workflow.gateway.audit_records().expect("audit records");
    assert!(audits.len() >= 25);
    assert!(
        audits
            .iter()
            .all(|entry| entry.verdict == OsCapabilityAuditVerdict::Applied)
    );
}

#[test]
fn zero_platform_branch_workflow_governs_agent_high_sensitivity_calls_with_approvals() {
    let host = Arc::new(MemoryOsCapabilities::new());
    host.secure_storage_set(&SecureStorageEntry::from_utf8("vault", "api", "s3cr3t"))
        .expect("seed secret");
    host.clipboard_write(&ClipboardPayload::Image(ClipboardImagePayload {
        width: 1,
        height: 1,
        rgba: vec![1, 2, 3, 255],
    }))
    .expect("seed image");

    let mut workflow = WorkspaceOsWorkflow::new(Arc::clone(&host));
    let agent = Actor::agent("copilot");
    let human = Actor::human("reviewer");

    // Read-only device observation executes directly for Agent.
    let device = WorkflowOutcome::from_dispatch(workflow.gateway.device_state(agent.clone()));
    assert!(device.is_applied());

    // High-sensitivity calls park for Approval and execute only after human approval.
    let DispatchOutcome::PendingApproval(sec_rec) = workflow
        .gateway
        .secure_storage_get(agent.clone(), &SecureStorageKey::new("vault", "api"))
        .expect("parks")
    else {
        panic!("expected PendingApproval");
    };
    let sec_res = workflow
        .gateway
        .decide_approval(
            sec_rec.id,
            human.clone(),
            ApprovalDecision::Approve { reason: None },
        )
        .expect("approve secure storage");
    assert_eq!(sec_res.approval.status, ApprovalStatus::Approved);

    let DispatchOutcome::PendingApproval(clip_rec) = workflow
        .gateway
        .clipboard_read(agent.clone(), ClipboardFormat::ImageRgba)
        .expect("parks")
    else {
        panic!("expected PendingApproval");
    };
    let clip_res = workflow
        .gateway
        .decide_approval(
            clip_rec.id,
            human.clone(),
            ApprovalDecision::Approve { reason: None },
        )
        .expect("approve clipboard image read");
    assert_eq!(clip_res.approval.status, ApprovalStatus::Approved);

    let DispatchOutcome::PendingApproval(share_rec) = workflow
        .gateway
        .share(
            agent.clone(),
            &ShareRequest {
                text: Some("Export summary".into()),
                ..Default::default()
            },
        )
        .expect("parks")
    else {
        panic!("expected PendingApproval");
    };
    let share_res = workflow
        .gateway
        .decide_approval(
            share_rec.id,
            human.clone(),
            ApprovalDecision::Approve { reason: None },
        )
        .expect("approve share");
    assert_eq!(share_res.approval.status, ApprovalStatus::Approved);

    let DispatchOutcome::PendingApproval(link_rec) = workflow
        .gateway
        .deeplink_open_url(agent.clone(), "https://ironside.dev/approval-test")
        .expect("parks")
    else {
        panic!("expected PendingApproval");
    };
    let rej = workflow
        .gateway
        .decide_approval(
            link_rec.id,
            human.clone(),
            ApprovalDecision::Reject {
                reason: "disallowed external navigation".into(),
            },
        )
        .expect("reject");
    assert_eq!(rej.approval.status, ApprovalStatus::Rejected);
    assert!(host.opened_urls().is_empty());

    let audits = workflow.gateway.audit_records().expect("audits");
    let caps: Vec<&str> = audits.iter().map(|a| a.capability.as_str()).collect();
    assert!(caps.contains(&CAP_DEVICE_OBSERVE));
    assert!(caps.contains(&CAP_SECURE_STORAGE_READ));
    assert!(caps.contains(&CAP_CLIPBOARD_READ));
    assert!(caps.contains(&CAP_SHARE));
    assert!(caps.contains(&CAP_DEEPLINK_OPEN));
}

#[test]
fn zero_platform_branch_workflow_handles_denied_and_unavailable_without_panicking() {
    let host = Arc::new(MemoryOsCapabilities::new());
    host.set_secure_storage_error(Some(OsCapabilityError::Denied));
    host.set_permission_status(OsPermission::Camera, PermissionStatus::PermanentlyDenied);
    host.set_biometric_availability(BiometricAvailability {
        available: false,
        enrolled: false,
        kind: BiometricKind::None,
        fallback_available: false,
        reason: Some("no biometric hardware".into()),
    });
    host.set_notification_error(Some(OsCapabilityError::Unavailable));
    host.set_push_token(Err(OsCapabilityError::Unsupported));
    host.set_share_outcome(Err(OsCapabilityError::Unavailable));
    host.set_pick_files_outcome(Err(OsCapabilityError::Unavailable));
    host.set_pick_media_outcome(Err(OsCapabilityError::Unsupported));
    host.set_save_file_outcome(Err(OsCapabilityError::Unavailable));
    host.set_open_url_outcome(Err(OsCapabilityError::Denied));
    host.set_clipboard_error(Some(OsCapabilityError::Unavailable));
    host.set_device_state_error(Some(OsCapabilityError::Unavailable));

    let mut workflow = WorkspaceOsWorkflow::new(Arc::clone(&host));

    // 1. Human invoking degraded/denied OS capabilities receives structured errors with zero panics.
    let human = Actor::human("alice");
    let report = workflow.run_all_eight_domains(&human);
    assert!(matches!(
        report.secure_storage_roundtrip,
        WorkflowOutcome::Denied(_)
    ));
    assert!(matches!(
        report.permission_request,
        WorkflowOutcome::Denied(_)
    ));
    assert!(matches!(
        report.biometrics_auth,
        WorkflowOutcome::Unavailable(_)
    ));
    assert!(matches!(
        report.notification_send,
        WorkflowOutcome::Unavailable(_)
    ));
    assert!(matches!(
        report.notification_push_token,
        WorkflowOutcome::Unsupported(_)
    ));
    assert!(matches!(report.share, WorkflowOutcome::Unavailable(_)));
    assert!(matches!(report.pick_files, WorkflowOutcome::Unavailable(_)));
    assert!(matches!(report.pick_media, WorkflowOutcome::Unsupported(_)));
    assert!(matches!(report.save_file, WorkflowOutcome::Unavailable(_)));
    assert!(matches!(report.deeplink_open, WorkflowOutcome::Denied(_)));
    assert!(matches!(
        report.clipboard_text,
        WorkflowOutcome::Unavailable(_)
    ));
    assert!(matches!(
        report.clipboard_image,
        WorkflowOutcome::Unavailable(_)
    ));
    assert!(matches!(
        report.device_state,
        WorkflowOutcome::Unavailable(_)
    ));

    // 2. Unauthorized Plugin receives structured Capability PermissionDenied across all domains.
    let plugin = Actor::plugin("sandboxed-ext");
    let plugin_report = workflow.run_all_eight_domains(&plugin);
    assert!(matches!(
        plugin_report.secure_storage_roundtrip,
        WorkflowOutcome::Denied(_)
    ));
    assert!(matches!(plugin_report.share, WorkflowOutcome::Denied(_)));
    assert!(matches!(
        plugin_report.deeplink_open,
        WorkflowOutcome::Denied(_)
    ));
    assert!(matches!(
        plugin_report.clipboard_image,
        WorkflowOutcome::Denied(_)
    ));
    assert!(matches!(
        plugin_report.device_state,
        WorkflowOutcome::Denied(_)
    ));
}
