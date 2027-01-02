//! Active conformance tests exercising shipped Ironside notification APIs.

use std::sync::{Arc, Mutex, OnceLock};

use ironside_core::agent::{ActionError, ActionRisk, Actor, ApprovalDecision, DispatchOutcome};
use ironside_core::os_capabilities::{
    CAP_NOTIFICATION_SEND, MemoryOsCapabilities, OsCapabilityDomain, OsCapabilityError,
    OsCapabilityHost, OsNotificationAction, OsNotificationRequest, OsPermission, PermissionRequest,
    PermissionStatus, PushTokenResponse, capability_domain, default_capability_risk,
    is_high_sensitivity_capability,
};
use ironside_kernel::os_capabilities::{
    OsCapabilityGateway, domain_semantic_key, os_capability_agent_governed_policy,
    os_capability_default_deny_policy,
};
use ironside_platform::desktop_services::notify::{
    NotificationAction, NotificationActivationEvent, NotificationCloseEvent,
    NotificationCloseReason, NotificationSpec, build_linux_notify_send_args, build_macos_osascript,
    build_windows_toast_xml, clear_notification_activation_handler,
    clear_notification_close_handler, dispatch_notification_activation,
    dispatch_notification_close, encode_linux_notify_body, escape_applescript_string,
    escape_windows_toast_text, resolve_macos_notification_identifier,
    send_desktop_notification_with_id, set_notification_activation_handler,
    set_notification_close_handler,
};

fn notify_handler_lock() -> &'static Mutex<()> {
    static LOCK: OnceLock<Mutex<()>> = OnceLock::new();
    LOCK.get_or_init(|| Mutex::new(()))
}

#[test]
fn os_capabilities_notification_metadata_and_permission_state_machine() {
    assert_eq!(
        capability_domain(CAP_NOTIFICATION_SEND),
        Some(OsCapabilityDomain::Notifications)
    );
    assert_eq!(
        default_capability_risk(CAP_NOTIFICATION_SEND),
        Some(ActionRisk::Write)
    );
    assert!(!is_high_sensitivity_capability(CAP_NOTIFICATION_SEND));
    assert!(domain_semantic_key(CAP_NOTIFICATION_SEND).is_some());

    let host = MemoryOsCapabilities::new();
    let perm = OsPermission::Notifications;
    assert_eq!(
        host.permission_query(perm).unwrap(),
        PermissionStatus::NotDetermined
    );
    assert_eq!(
        host.permission_request(&PermissionRequest::new(perm))
            .unwrap(),
        PermissionStatus::Granted
    );

    for (status, expected) in [
        (PermissionStatus::Limited, Ok(PermissionStatus::Limited)),
        (PermissionStatus::Denied, Err(OsCapabilityError::Denied)),
        (
            PermissionStatus::Restricted,
            Err(OsCapabilityError::Restricted),
        ),
        (
            PermissionStatus::PermanentlyDenied,
            Err(OsCapabilityError::PermanentlyDenied),
        ),
        (
            PermissionStatus::Unsupported,
            Err(OsCapabilityError::Unsupported),
        ),
    ] {
        host.set_permission_status(perm, status);
        assert_eq!(
            host.permission_request(&PermissionRequest::new(perm)),
            expected
        );
    }
}

#[test]
fn memory_host_notification_send_cancel_validation_and_push_token() {
    let host = MemoryOsCapabilities::new();

    // Whitespace-only title AND body MUST be rejected with InvalidInput.
    assert_eq!(
        host.notification_send(&OsNotificationRequest::new("   ", "\t")),
        Err(OsCapabilityError::InvalidInput)
    );
    // Title-only or body-only are accepted.
    let r1 = host
        .notification_send(&OsNotificationRequest::new("Title only", ""))
        .unwrap();
    assert!(r1.delivered);
    assert_eq!(r1.id, "mem-notif-1");

    let r2 = host
        .notification_send(&OsNotificationRequest::new("", "Body only"))
        .unwrap();
    assert!(r2.delivered);
    assert_eq!(r2.id, "mem-notif-2");

    // Custom ID, sound=false, and interactive actions are preserved.
    let mut custom = OsNotificationRequest::new("Deploy", "Release v1.0 ready");
    custom.id = Some("release-tag-1".to_string());
    custom.sound = false;
    custom.actions.push(OsNotificationAction {
        id: "open".to_string(),
        label: "Open".to_string(),
    });
    let r3 = host.notification_send(&custom).unwrap();
    assert_eq!(r3.id, "release-tag-1");
    assert_eq!(host.sent_notifications().len(), 3);

    // Cancel validation: blank ID -> InvalidInput; existing -> true; unknown -> false.
    assert_eq!(
        host.notification_cancel("   "),
        Err(OsCapabilityError::InvalidInput)
    );
    assert!(host.notification_cancel("release-tag-1").unwrap());
    assert!(!host.notification_cancel("nonexistent-id").unwrap());
    assert_eq!(host.cancelled_notifications(), vec!["release-tag-1"]);

    // Forced error injection blocks both send and cancel.
    host.set_notification_error(Some(OsCapabilityError::Denied));
    assert_eq!(
        host.notification_send(&OsNotificationRequest::new("Blocked", "body")),
        Err(OsCapabilityError::Denied)
    );
    assert_eq!(
        host.notification_cancel("mem-notif-1"),
        Err(OsCapabilityError::Denied)
    );
    host.set_notification_error(None);

    // Push token default and scripted error.
    let token = host.notification_request_push_token().unwrap();
    assert!(!token.token.is_empty());
    host.set_push_token(Ok(PushTokenResponse {
        token: "apns-deadbeef".into(),
        provider: "apns".into(),
    }));
    assert_eq!(
        host.notification_request_push_token().unwrap().provider,
        "apns"
    );
    host.set_push_token(Err(OsCapabilityError::Unavailable));
    assert_eq!(
        host.notification_request_push_token(),
        Err(OsCapabilityError::Unavailable)
    );
}

#[test]
fn kernel_gateway_notification_default_deny_and_approval_flow() {
    let mut deny_gw = OsCapabilityGateway::new(
        MemoryOsCapabilities::new(),
        os_capability_default_deny_policy(),
    )
    .expect("mount default-deny gateway");
    assert!(matches!(
        deny_gw.notification_send(
            Actor::agent("bot"),
            &OsNotificationRequest::new("Alert", "Denied"),
        ),
        Err(ActionError::PermissionDenied { .. })
    ));

    let mut gw = OsCapabilityGateway::new(
        MemoryOsCapabilities::new(),
        os_capability_agent_governed_policy(),
    )
    .expect("mount governed gateway");

    // Human sends directly.
    let sent = gw
        .notification_send(
            Actor::human("alice"),
            &OsNotificationRequest::new("Build", "Green"),
        )
        .expect("human send");
    assert!(matches!(sent, DispatchOutcome::Applied { .. }));
    assert_eq!(gw.host().sent_notifications().len(), 1);

    // Agent send requires explicit approval.
    let queued = gw
        .notification_send(
            Actor::agent("ci-agent"),
            &OsNotificationRequest::new("CI", "Deploy?"),
        )
        .expect("agent queued");
    let approval_id = match queued {
        DispatchOutcome::PendingApproval(approval) => approval.id,
        other => panic!("expected PendingApproval, got {other:?}"),
    };
    assert_eq!(gw.host().sent_notifications().len(), 1);

    gw.decide_approval(
        approval_id,
        Actor::human("alice"),
        ApprovalDecision::Approve { reason: None },
    )
    .expect("approve notification");
    assert_eq!(gw.host().sent_notifications().len(), 2);

    // Human cancels the delivered notification and requests push token.
    let cancel = gw
        .notification_cancel(Actor::human("alice"), "mem-notif-1")
        .expect("human cancel");
    assert!(matches!(cancel, DispatchOutcome::Applied { .. }));
    let push = gw
        .notification_request_push_token(Actor::human("alice"))
        .expect("human push token");
    assert!(matches!(push, DispatchOutcome::Applied { .. }));
}

#[test]
fn desktop_notification_spec_identifier_resolution_and_cross_platform_codecs() {
    // effective_sound() truth table: sound && !silent.
    assert!(
        NotificationSpec::new("T", "B")
            .with_sound(true)
            .with_silent(false)
            .effective_sound()
    );
    assert!(
        !NotificationSpec::new("T", "B")
            .with_sound(true)
            .with_silent(true)
            .effective_sound()
    );
    assert!(
        !NotificationSpec::new("T", "B")
            .with_sound(false)
            .with_silent(false)
            .effective_sound()
    );
    assert!(
        !NotificationSpec::new("T", "B")
            .with_sound(false)
            .with_silent(true)
            .effective_sound()
    );

    // Empty title AND empty body rejected before touching OS APIs.
    assert!(send_desktop_notification_with_id(&NotificationSpec::new("  ", "\n")).is_err());

    // macOS identifier precedence: non-empty tag > non-empty custom_id > fallback.
    let with_tag = NotificationSpec::new("T", "B")
        .with_tag("  chat-room-1 ")
        .with_custom_id("custom-99");
    assert_eq!(
        resolve_macos_notification_identifier(&with_tag, 7),
        "chat-room-1"
    );

    let with_custom = NotificationSpec::new("T", "B")
        .with_tag("   ")
        .with_custom_id("custom-99");
    assert_eq!(
        resolve_macos_notification_identifier(&with_custom, 7),
        "custom-99"
    );

    let fallback = NotificationSpec::new("T", "B");
    assert_eq!(
        resolve_macos_notification_identifier(&fallback, 7),
        "ironside-notify-7"
    );

    // Cross-platform payload escaping and encoding.
    assert_eq!(escape_applescript_string("a\"b\\c\nd\x00"), r#"a\"b\\c\nd"#);
    let spec = NotificationSpec::new("Build <OK> & Ready", "Artifact \"v1\"")
        .with_subtitle("CI")
        .with_badge(3)
        .with_tag("ci-tag")
        .with_icon("dialog-information")
        .with_require_interaction(true)
        .with_action("open", "Open Report");
    assert_eq!(
        spec.actions,
        vec![NotificationAction::new("open", "Open Report")]
    );

    let osa = build_macos_osascript(&spec);
    assert!(osa.contains("subtitle \"CI\""));

    let linux_args = build_linux_notify_send_args(&spec);
    assert_eq!(linux_args[0], "--");
    assert_eq!(linux_args[1], "Build <OK> & Ready");
    assert!(linux_args[2].contains("CI\nArtifact"));

    let dbus_body = encode_linux_notify_body(&spec, 42);
    assert!(!dbus_body.is_empty());

    assert_eq!(
        escape_windows_toast_text("<a&b>\"'"),
        "&lt;a&amp;b&gt;&quot;&apos;"
    );
    let toast_xml = build_windows_toast_xml(&spec);
    assert!(toast_xml.contains("&lt;OK&gt; &amp; Ready"));
    assert!(toast_xml.contains("scenario=\"reminder\""));
}

#[test]
fn desktop_notification_activation_and_close_handler_dispatch() {
    let _guard = notify_handler_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    clear_notification_activation_handler();
    clear_notification_close_handler();

    assert!(!dispatch_notification_activation(
        NotificationActivationEvent {
            notification_id: 1,
            action_id: None,
        }
    ));
    assert!(!dispatch_notification_close(NotificationCloseEvent {
        notification_id: 1,
        reason: NotificationCloseReason::Dismissed,
    }));

    let activations = Arc::new(Mutex::new(Vec::new()));
    let act_sink = Arc::clone(&activations);
    set_notification_activation_handler(move |ev| {
        act_sink.lock().unwrap().push(ev);
    });

    let closes = Arc::new(Mutex::new(Vec::new()));
    let close_sink = Arc::clone(&closes);
    set_notification_close_handler(move |ev| {
        close_sink.lock().unwrap().push(ev);
    });

    assert!(dispatch_notification_activation(
        NotificationActivationEvent {
            notification_id: 10,
            action_id: Some("approve".into()),
        }
    ));
    for reason in [
        NotificationCloseReason::Dismissed,
        NotificationCloseReason::Expired,
        NotificationCloseReason::Cancelled,
        NotificationCloseReason::ActionInvoked,
        NotificationCloseReason::Unknown,
    ] {
        assert!(dispatch_notification_close(NotificationCloseEvent {
            notification_id: 10,
            reason,
        }));
    }

    assert_eq!(activations.lock().unwrap().len(), 1);
    assert_eq!(
        activations.lock().unwrap()[0].action_id.as_deref(),
        Some("approve")
    );
    assert_eq!(closes.lock().unwrap().len(), 5);

    clear_notification_activation_handler();
    clear_notification_close_handler();
}
