use std::sync::Arc;

use ironside_core::agent::{ActionError, Actor, ApprovalDecision, ApprovalStatus, DispatchOutcome};
use ironside_core::os_capabilities::{
    CAP_CLIPBOARD_READ, CAP_DEEPLINK_OPEN, CAP_SHARE, ClipboardFormat, ClipboardImagePayload,
    ClipboardPayload, DeepLinkRecord, FilePickerRequest, MediaPickerRequest, MemoryOsCapabilities,
    OsCapabilityHost, OsNotificationRequest, PickedItem, SaveFileRequest,
    SchemeRegistrationRequest, ShareRequest,
};
use ironside_kernel::{
    OsCapabilityAuditVerdict, OsCapabilityGateway, os_capability_agent_governed_policy,
};
use serde_json::json;

#[test]
fn high_sensitivity_clipboard_image_share_and_deeplink_require_approval_and_record_audit_log() {
    let host = Arc::new(MemoryOsCapabilities::new());
    host.clipboard_write(&ClipboardPayload::Image(ClipboardImagePayload {
        width: 2,
        height: 2,
        rgba: vec![
            255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255, 255, 255, 255, 255,
        ],
    }))
    .expect("seed screenshot in clipboard");
    let baseline_calls = host.invocation_count();

    let mut gateway =
        OsCapabilityGateway::new(Arc::clone(&host), os_capability_agent_governed_policy())
            .expect("mount governed gateway");

    let agent = Actor::agent("desktop-assistant");
    let human = Actor::human("alice");

    // 1. High-sensitivity clipboard image read parks for approval without touching host.
    let DispatchOutcome::PendingApproval(clip_pending) = gateway
        .clipboard_read(agent.clone(), ClipboardFormat::ImageRgba)
        .expect("clipboard image read parks")
    else {
        panic!("expected PendingApproval for os.clipboard.read");
    };
    assert_eq!(gateway.pending_approvals().len(), 1);
    assert_eq!(
        host.invocation_count(),
        baseline_calls,
        "OS host must not be invoked while clipboard approval is pending"
    );

    // Agent self-approval is rejected by AgentKernel.
    assert!(matches!(
        gateway.decide_approval(
            clip_pending.id,
            agent.clone(),
            ApprovalDecision::Approve { reason: None },
        ),
        Err(ActionError::PermissionDenied { .. })
    ));

    // Human approves clipboard image read -> executes and returns 2x2 RGBA image.
    let clip_res = gateway
        .decide_approval(
            clip_pending.id,
            human.clone(),
            ApprovalDecision::Approve {
                reason: Some("approved screenshot paste".into()),
            },
        )
        .expect("approve clipboard image read");
    assert_eq!(clip_res.approval.status, ApprovalStatus::Approved);
    let clip_out = clip_res.outcome.expect("clipboard outcome").output;
    assert_eq!(clip_out["kind"], json!("image"));
    assert_eq!(clip_out["width"], json!(2));
    assert_eq!(clip_out["height"], json!(2));
    assert_eq!(host.invocation_count(), baseline_calls + 1);

    // 2. High-sensitivity system share parks for approval and executes only when approved.
    let DispatchOutcome::PendingApproval(share_pending) = gateway
        .share(
            agent.clone(),
            &ShareRequest {
                title: Some("Quarterly Report".into()),
                text: Some("See attached metrics".into()),
                url: Some("https://ironside.dev/reports/q4".into()),
                file_paths: vec!["/tmp/q4.pdf".into()],
            },
        )
        .expect("system share parks")
    else {
        panic!("expected PendingApproval for os.share");
    };
    assert_eq!(host.invocation_count(), baseline_calls + 1);

    let share_res = gateway
        .decide_approval(
            share_pending.id,
            human.clone(),
            ApprovalDecision::Approve {
                reason: Some("approved report share".into()),
            },
        )
        .expect("approve system share");
    assert_eq!(share_res.approval.status, ApprovalStatus::Approved);
    assert_eq!(
        share_res.outcome.expect("share outcome").output["completed"],
        json!(true)
    );
    assert_eq!(host.shared_requests().len(), 1);
    assert_eq!(host.invocation_count(), baseline_calls + 2);

    // 3. High-sensitivity external deep link parks for approval; rejecting it blocks execution.
    let DispatchOutcome::PendingApproval(link_pending) = gateway
        .deeplink_open_url(agent.clone(), "https://external.example/oauth/callback")
        .expect("external deeplink open parks")
    else {
        panic!("expected PendingApproval for os.deeplink.open");
    };

    let link_res = gateway
        .decide_approval(
            link_pending.id,
            human.clone(),
            ApprovalDecision::Reject {
                reason: "blocked untrusted external OAuth redirect".into(),
            },
        )
        .expect("reject external deep link");
    assert_eq!(link_res.approval.status, ApprovalStatus::Rejected);
    assert!(link_res.outcome.is_none());
    assert!(
        host.opened_urls().is_empty(),
        "rejected deeplink open must never reach OS host"
    );
    assert_eq!(host.invocation_count(), baseline_calls + 2);

    // 4. Verify complete ActionLog + projected OsCapabilityAuditEntry trail.
    let raw_log = gateway.action_log().expect("raw action log");
    assert_eq!(raw_log.len(), 6);

    let audits = gateway.audit_records().expect("audit records");
    assert_eq!(audits.len(), 6);

    assert_eq!(audits[0].actor, agent);
    assert_eq!(audits[0].capability, CAP_CLIPBOARD_READ);
    assert_eq!(
        audits[0].target.as_ref().map(|k| k.as_str()),
        Some("os_capabilities/clipboard")
    );
    assert_eq!(audits[0].verdict, OsCapabilityAuditVerdict::PendingApproval);
    assert_eq!(audits[0].approval_id, Some(clip_pending.id));

    assert_eq!(audits[1].capability, CAP_CLIPBOARD_READ);
    assert_eq!(audits[1].verdict, OsCapabilityAuditVerdict::Approved);
    assert_eq!(audits[1].decided_by.as_ref(), Some(&human));

    assert_eq!(audits[2].capability, CAP_SHARE);
    assert_eq!(
        audits[2].target.as_ref().map(|k| k.as_str()),
        Some("os_capabilities/share_and_picker")
    );
    assert_eq!(audits[2].verdict, OsCapabilityAuditVerdict::PendingApproval);
    assert_eq!(audits[2].approval_id, Some(share_pending.id));

    assert_eq!(audits[3].capability, CAP_SHARE);
    assert_eq!(audits[3].verdict, OsCapabilityAuditVerdict::Approved);
    assert_eq!(audits[3].decided_by.as_ref(), Some(&human));

    assert_eq!(audits[4].capability, CAP_DEEPLINK_OPEN);
    assert_eq!(
        audits[4].target.as_ref().map(|k| k.as_str()),
        Some("os_capabilities/deeplink")
    );
    assert_eq!(audits[4].verdict, OsCapabilityAuditVerdict::PendingApproval);
    assert_eq!(audits[4].approval_id, Some(link_pending.id));

    assert_eq!(audits[5].capability, CAP_DEEPLINK_OPEN);
    assert_eq!(
        audits[5].verdict,
        OsCapabilityAuditVerdict::ApprovalRejected
    );
    assert_eq!(audits[5].decided_by.as_ref(), Some(&human));
}

#[test]
fn desktop_notifications_pickers_multimodal_clipboard_and_deeplinks_governed_cleanly() {
    let host = Arc::new(MemoryOsCapabilities::new());
    host.set_pick_files_outcome(Ok(vec![PickedItem {
        path_or_uri: "/tmp/design.fig".into(),
        display_name: Some("design.fig".into()),
        mime_type: Some("application/octet-stream".into()),
        size_bytes: Some(2048),
    }]));
    host.set_pick_media_outcome(Ok(vec![PickedItem {
        path_or_uri: "/tmp/hero.png".into(),
        display_name: Some("hero.png".into()),
        mime_type: Some("image/png".into()),
        size_bytes: Some(4096),
    }]));
    host.set_save_file_outcome(Ok(Some(PickedItem {
        path_or_uri: "/tmp/export.json".into(),
        display_name: Some("export.json".into()),
        mime_type: Some("application/json".into()),
        size_bytes: None,
    })));
    host.set_initial_links(vec![DeepLinkRecord {
        url: "ironside://workspace/item?id=7".into(),
        scheme: "ironside".into(),
        is_universal: false,
    }]);

    let mut gateway =
        OsCapabilityGateway::new(Arc::clone(&host), os_capability_agent_governed_policy())
            .expect("mount governed gateway");
    let human = Actor::human("carol");
    let agent = Actor::agent("build-bot");

    // Human can directly drive Write-tier notifications, pickers, multimodal clipboard, and schemes.
    let DispatchOutcome::Applied(notif) = gateway
        .notification_send(
            human.clone(),
            &OsNotificationRequest::new("Build Ready", "All targets compiled"),
        )
        .expect("human notification send")
    else {
        panic!("expected direct application for human notification");
    };
    let notif_id = notif.output["id"].as_str().expect("id").to_string();
    assert!(matches!(
        gateway
            .notification_cancel(human.clone(), &notif_id)
            .expect("cancel"),
        DispatchOutcome::Applied(_)
    ));
    assert!(matches!(
        gateway
            .pick_files(human.clone(), &FilePickerRequest::default())
            .expect("pick files"),
        DispatchOutcome::Applied(_)
    ));
    assert!(matches!(
        gateway
            .pick_media(human.clone(), &MediaPickerRequest::default())
            .expect("pick media"),
        DispatchOutcome::Applied(_)
    ));
    assert!(matches!(
        gateway
            .save_file(human.clone(), &SaveFileRequest::default())
            .expect("save file"),
        DispatchOutcome::Applied(_)
    ));
    assert!(matches!(
        gateway
            .deeplink_register_scheme(
                human.clone(),
                &SchemeRegistrationRequest {
                    scheme: "ironside".into(),
                    display_name: "Ironside".into(),
                    bundle_id: Some("ai.yundu.ironside".into()),
                },
            )
            .expect("register scheme"),
        DispatchOutcome::Applied(_)
    ));
    assert!(matches!(
        gateway
            .deeplink_initial_links(human.clone())
            .expect("initial links"),
        DispatchOutcome::Applied(_)
    ));

    // Agent write-tier notification parks for approval under governed policy.
    let DispatchOutcome::PendingApproval(agent_notif) = gateway
        .notification_send(
            agent,
            &OsNotificationRequest::new("Agent Status", "Summary ready"),
        )
        .expect("agent notification parks")
    else {
        panic!("expected PendingApproval for agent os.notification.send");
    };
    let resolved = gateway
        .decide_approval(
            agent_notif.id,
            human,
            ApprovalDecision::Approve {
                reason: Some("allow status toast".into()),
            },
        )
        .expect("approve agent notification");
    assert_eq!(resolved.approval.status, ApprovalStatus::Approved);
    assert_eq!(host.sent_notifications().len(), 2);
    assert_eq!(host.cancelled_notifications(), vec![notif_id]);
    assert_eq!(host.registered_schemes().len(), 1);
}
