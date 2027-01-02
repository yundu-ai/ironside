use std::sync::Arc;

use ironside_core::agent::Actor;
use ironside_core::os_capabilities::{
    BiometricAuthRequest, CAP_CLIPBOARD_READ, ClipboardFormat, ClipboardImagePayload,
    ClipboardPayload, DeviceStateSnapshot, FilePickerRequest, OsNotificationRequest, OsPermission,
    SchemeRegistrationRequest, SecureStorageKey, ShareRequest,
};
use ironside_kernel::OsCapabilityAuditVerdict;
use ironside_platform::DesktopOsCapabilityHost;
use serde_json::json;

use super::workflow::{WorkflowOutcome, WorkspaceOsWorkflow};

#[test]
fn zero_platform_branch_workflow_runs_against_live_desktop_os_capability_host() {
    let desktop_host = Arc::new(DesktopOsCapabilityHost::new());

    // Simulate runtime OS-delivered deep link entering the unified inbound queue.
    let enqueued = desktop_host
        .enqueue_inbound_deep_link("ironside://workspace/live-e2e?tab=overview")
        .expect("enqueue allowed inbound deep link");
    assert_eq!(enqueued.scheme, "ironside");
    assert!(!enqueued.is_universal);

    let mut workflow = WorkspaceOsWorkflow::new(Arc::clone(&desktop_host));
    let human = Actor::human("desktop-operator");
    let plugin = Actor::plugin("denied-plugin");

    // 1. SecureStorage: invalid input rejected cleanly without mutating user keychain/vault.
    let bad_sec = WorkflowOutcome::from_dispatch(
        workflow
            .gateway
            .secure_storage_get(human.clone(), &SecureStorageKey::new("", "acct")),
    );
    assert!(matches!(bad_sec, WorkflowOutcome::InvalidInput(_)));

    // 2. Permissions: live non-prompting query across OS permissions.
    for perm in [
        OsPermission::Files,
        OsPermission::Camera,
        OsPermission::Notifications,
    ] {
        let out =
            WorkflowOutcome::from_dispatch(workflow.gateway.permission_query(human.clone(), perm));
        assert!(
            out.is_applied(),
            "permission_query({perm:?}) failed: {out:?}"
        );
    }

    // 3. Biometrics: live non-interactive availability probe + invalid-input auth validation.
    let bio_avail =
        WorkflowOutcome::from_dispatch(workflow.gateway.biometrics_availability(human.clone()));
    assert!(bio_avail.is_applied());
    let bio_bad = WorkflowOutcome::from_dispatch(
        workflow
            .gateway
            .biometrics_authenticate(human.clone(), &BiometricAuthRequest::new("   ")),
    );
    assert!(matches!(bio_bad, WorkflowOutcome::InvalidInput(_)));

    // 4. Notifications: live push token + non-blocking cancel/validation without panicking.
    let push_tok = WorkflowOutcome::from_dispatch(
        workflow
            .gateway
            .notification_request_push_token(human.clone()),
    );
    assert!(matches!(push_tok, WorkflowOutcome::Unsupported(_)));
    let bad_notif = WorkflowOutcome::from_dispatch(
        workflow
            .gateway
            .notification_send(human.clone(), &OsNotificationRequest::new("", "")),
    );
    assert!(matches!(bad_notif, WorkflowOutcome::InvalidInput(_)));
    let cancel_out = WorkflowOutcome::from_dispatch(
        workflow
            .gateway
            .notification_cancel(human.clone(), "999999"),
    );
    assert!(cancel_out.is_structured_error_or_applied());

    // 5. Share & Pickers: empty share rejected cleanly; non-empty share gracefully degrades to
    // Unavailable when headless (no active desktop GUI window).
    let empty_share = WorkflowOutcome::from_dispatch(
        workflow
            .gateway
            .share(human.clone(), &ShareRequest::default()),
    );
    assert!(matches!(empty_share, WorkflowOutcome::InvalidInput(_)));
    let headless_share = WorkflowOutcome::from_dispatch(workflow.gateway.share(
        human.clone(),
        &ShareRequest {
            text: Some("Headless share probe".into()),
            ..Default::default()
        },
    ));
    assert!(headless_share.is_structured_error_or_applied());
    let bad_picker = WorkflowOutcome::from_dispatch(workflow.gateway.pick_files(
        human.clone(),
        &FilePickerRequest {
            default_directory: Some("   ".into()),
            ..Default::default()
        },
    ));
    assert!(matches!(bad_picker, WorkflowOutcome::InvalidInput(_)));

    // 6. DeepLink: scheme registration, inbound queue consumption, and unsafe URL denial.
    let reg = WorkflowOutcome::from_dispatch(workflow.gateway.deeplink_register_scheme(
        human.clone(),
        &SchemeRegistrationRequest {
            scheme: "ironside".into(),
            display_name: "Ironside".into(),
            bundle_id: Some("ai.yundu.ironside".into()),
        },
    ));
    assert!(reg.is_structured_error_or_applied());
    let initial =
        WorkflowOutcome::from_dispatch(workflow.gateway.deeplink_initial_links(human.clone()));
    let WorkflowOutcome::Applied(links_json) = initial else {
        panic!("expected initial deep links to apply, got {initial:?}");
    };
    let links = links_json.as_array().expect("links array");
    assert!(
        links
            .iter()
            .any(|v| v["url"] == json!("ironside://workspace/live-e2e?tab=overview")),
        "queued inbound deep link must be delivered via unified deeplink_initial_links"
    );
    let unsafe_url = WorkflowOutcome::from_dispatch(
        workflow
            .gateway
            .deeplink_open_url(human.clone(), "javascript:alert(1)"),
    );
    assert!(matches!(unsafe_url, WorkflowOutcome::Denied(_)));

    // 7. Multimodal Clipboard: non-destructive read across all 4 formats + invalid image guard.
    for fmt in [
        ClipboardFormat::Text,
        ClipboardFormat::Html,
        ClipboardFormat::ImageRgba,
        ClipboardFormat::Files,
    ] {
        let read_out =
            WorkflowOutcome::from_dispatch(workflow.gateway.clipboard_read(human.clone(), fmt));
        assert!(
            read_out.is_structured_error_or_applied(),
            "clipboard_read({fmt:?}) returned unexpected outcome: {read_out:?}"
        );
    }
    let bad_img = WorkflowOutcome::from_dispatch(workflow.gateway.clipboard_write(
        human.clone(),
        &ClipboardPayload::Image(ClipboardImagePayload {
            width: 4,
            height: 4,
            rgba: vec![0; 4], // invalid RGBA byte count
        }),
    ));
    assert!(matches!(bad_img, WorkflowOutcome::InvalidInput(_)));

    // 8. DeviceState: live host network, battery/power, low-power, thermal + watcher probe.
    let dev = WorkflowOutcome::from_dispatch(workflow.gateway.device_state(human.clone()));
    let WorkflowOutcome::Applied(dev_json) = dev else {
        panic!("live device_state should succeed, got {dev:?}");
    };
    let snap: DeviceStateSnapshot =
        serde_json::from_value(dev_json).expect("valid DeviceStateSnapshot JSON");
    assert!(snap.battery_level_percent.is_none_or(|pct| pct <= 100));
    let mut watcher = desktop_host.device_state_watcher();
    assert!(watcher.poll_changed().is_ok());

    // Governance gate still blocks unauthorized plugin on live DesktopOsCapabilityHost.
    let blocked = WorkflowOutcome::from_dispatch(
        workflow
            .gateway
            .clipboard_read(plugin, ClipboardFormat::ImageRgba),
    );
    assert!(matches!(blocked, WorkflowOutcome::Denied(_)));
    let audits = workflow.gateway.audit_records().expect("audit records");
    assert!(audits.iter().any(
        |a| a.capability == CAP_CLIPBOARD_READ && a.verdict == OsCapabilityAuditVerdict::Denied
    ));
}
