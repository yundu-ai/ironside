use std::sync::{Arc, Mutex};

use ironside_core::os_capabilities::{
    OsCapabilityError, OsNotificationAction, OsNotificationRequest,
};

use crate::desktop_services::notify::{
    NotificationActivationEvent, NotificationCloseEvent, NotificationCloseReason,
    clear_notification_activation_handler, clear_notification_close_handler,
    dispatch_notification_activation, set_notification_activation_handler,
    set_notification_close_handler,
};

use super::linux::encode_close_notification_body;
use super::registry::{NotificationRegistry, global_registry};
use super::{
    build_notification_spec, cancel_with_backend, map_notification_error, notification_cancel,
    notification_request_push_token, notification_send, parse_numeric_notification_id,
    send_with_backend,
};

#[test]
fn notification_validation_and_error_mapping_are_structured() {
    assert_eq!(
        notification_send(&OsNotificationRequest::new("  ", "")),
        Err(OsCapabilityError::InvalidInput)
    );
    let mut bad_action = OsNotificationRequest::new("Build", "Done");
    bad_action.actions.push(OsNotificationAction {
        id: "".into(),
        label: "Open".into(),
    });
    assert_eq!(
        notification_send(&bad_action),
        Err(OsCapabilityError::InvalidInput)
    );
    assert_eq!(
        notification_cancel("   "),
        Err(OsCapabilityError::InvalidInput)
    );
    assert_eq!(
        notification_request_push_token(),
        Err(OsCapabilityError::Unsupported)
    );

    assert_eq!(parse_numeric_notification_id("42"), Some(42));
    assert_eq!(
        parse_numeric_notification_id("ironside-notify-99"),
        Some(99)
    );
    assert_eq!(parse_numeric_notification_id("0"), None);
    assert_eq!(parse_numeric_notification_id("custom-id"), None);

    assert_eq!(
        map_notification_error(
            "native macOS UNUserNotificationCenter requires a bundled .app with CFBundleIdentifier"
        ),
        OsCapabilityError::Unavailable
    );
    assert_eq!(
        map_notification_error("macOS desktop notifications are denied by system authorization"),
        OsCapabilityError::Denied
    );
    assert_eq!(
        map_notification_error("DBUS_SESSION_BUS_ADDRESS is not set"),
        OsCapabilityError::Unavailable
    );
    assert_eq!(
        map_notification_error("desktop notifications are unsupported on wasm"),
        OsCapabilityError::Unsupported
    );

    assert_eq!(encode_close_notification_body(7), 7u32.to_le_bytes());
}

#[test]
fn extended_notification_options_forward_to_spec_and_preserve_defaults() {
    let default_req = OsNotificationRequest::new("Legacy", "Payload");
    assert!(default_req.sound);
    assert!(!default_req.silent);
    assert!(default_req.effective_sound());
    assert!(!default_req.require_interaction);
    assert_eq!(default_req.tag, None);
    assert_eq!(default_req.icon, None);
    assert_eq!(default_req.badge, None);

    let mut req = OsNotificationRequest::new("Release Ready", "Version 1.0")
        .with_id("rel-100")
        .with_badge(3)
        .with_tag("release-channel")
        .with_icon("software-update-available")
        .with_silent(true)
        .with_require_interaction(true);
    req.subtitle = Some("Production".into());
    req.actions.push(OsNotificationAction {
        id: "install".into(),
        label: "Install".into(),
    });
    assert!(!req.effective_sound());

    let spec = build_notification_spec(&req);
    assert_eq!(spec.title, "Release Ready");
    assert_eq!(spec.body, "Version 1.0");
    assert_eq!(spec.subtitle.as_deref(), Some("Production"));
    assert_eq!(spec.badge, Some(3));
    assert!(spec.sound);
    assert!(spec.silent);
    assert!(!spec.effective_sound());
    assert_eq!(spec.tag.as_deref(), Some("release-channel"));
    assert_eq!(spec.icon.as_deref(), Some("software-update-available"));
    assert!(spec.require_interaction);
    assert_eq!(spec.custom_id.as_deref(), Some("rel-100"));
    assert_eq!(spec.actions.len(), 1);
    assert_eq!(spec.actions[0].id, "install");
}

#[test]
fn registry_maps_custom_id_and_tag_dedup_across_send_replace_and_cancel() {
    let mut reg = NotificationRegistry::default();
    assert_eq!(reg.resolve_replaces_id(Some("job-1"), Some("sync")), 0);

    reg.register(101, Some("job-1"), Some("sync"));
    assert_eq!(reg.resolve_replaces_id(None, Some("sync")), 101);
    assert_eq!(reg.resolve_replaces_id(Some("job-1"), None), 101);

    // Replacing by tag supersedes old OS ID and old custom ID mapping.
    reg.register(102, Some("job-2"), Some("sync"));
    assert_eq!(reg.resolve_target("job-1").os_id, None);
    assert_eq!(reg.resolve_target("sync").os_id, Some(102));
    let target = reg.resolve_target("job-2");
    assert_eq!(target.os_id, Some(102));
    assert!(target.aliases.contains(&"job-2".to_string()));
    assert!(target.aliases.contains(&"sync".to_string()));
    assert!(target.aliases.contains(&"ironside-notify-102".to_string()));

    assert_eq!(reg.remove_by_key("job-2"), Some(102));
    assert_eq!(reg.resolve_target("sync").os_id, None);
    assert_eq!(reg.resolve_target("job-2").os_id, None);
}

#[test]
fn send_and_cancel_with_backend_resolve_custom_ids_dedup_tags_and_dispatch_callbacks() {
    let _guard = crate::desktop_services::notify::callback_test_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    global_registry().write().unwrap().clear();

    let closed = Arc::new(Mutex::new(Vec::new()));
    let closed_sink = Arc::clone(&closed);
    set_notification_close_handler(move |ev| {
        closed_sink.lock().unwrap().push(ev);
    });

    let activated = Arc::new(Mutex::new(Vec::new()));
    let activated_sink = Arc::clone(&activated);
    set_notification_activation_handler(move |ev| {
        activated_sink.lock().unwrap().push(ev);
    });

    // 1. Send with custom ID + tag.
    let req1 = OsNotificationRequest::new("Sync", "Uploading")
        .with_id("sync-op-1")
        .with_tag("sync-progress");
    let mut seen_replaces = Vec::new();
    let receipt1 = send_with_backend(&req1, |spec, replaces_id| {
        assert_eq!(spec.custom_id.as_deref(), Some("sync-op-1"));
        assert_eq!(spec.tag.as_deref(), Some("sync-progress"));
        seen_replaces.push(replaces_id);
        Ok(501)
    })
    .unwrap();
    assert_eq!(receipt1.id, "sync-op-1");
    assert!(receipt1.delivered);
    assert_eq!(seen_replaces, vec![0]);

    // 2. Send second notification with the same tag -> must receive replaces_id = 501.
    let req2 = OsNotificationRequest::new("Sync", "Completed")
        .with_id("sync-op-2")
        .with_tag("sync-progress");
    let receipt2 = send_with_backend(&req2, |_spec, replaces_id| {
        seen_replaces.push(replaces_id);
        Ok(502)
    })
    .unwrap();
    assert_eq!(receipt2.id, "sync-op-2");
    assert_eq!(seen_replaces, vec![0, 501]);

    // 3. Dispatch activation event for the live notification.
    let act_ev = NotificationActivationEvent {
        notification_id: 502,
        action_id: Some("view".into()),
    };
    assert!(dispatch_notification_activation(act_ev.clone()));
    assert_eq!(*activated.lock().unwrap(), vec![act_ev]);

    // 4. Cancel by custom ID resolves to real OS ID 502 and dispatches Close(Cancelled).
    let mut cancelled_os_ids = Vec::new();
    let did_cancel = cancel_with_backend("sync-op-2", |_raw, os_id, aliases| {
        assert!(aliases.contains(&"sync-op-2".to_string()));
        assert!(aliases.contains(&"sync-progress".to_string()));
        cancelled_os_ids.push(os_id);
        Ok(os_id.is_some())
    })
    .unwrap();
    assert!(did_cancel);
    assert_eq!(cancelled_os_ids, vec![Some(502)]);
    assert_eq!(
        *closed.lock().unwrap(),
        vec![NotificationCloseEvent {
            notification_id: 502,
            reason: NotificationCloseReason::Cancelled,
        }]
    );

    // 5. Cancelling again returns false and does not dispatch another close event.
    let second_cancel = cancel_with_backend("sync-op-2", |_raw, os_id, _aliases| {
        assert_eq!(os_id, None);
        Ok(false)
    })
    .unwrap();
    assert!(!second_cancel);
    assert_eq!(closed.lock().unwrap().len(), 1);

    clear_notification_activation_handler();
    clear_notification_close_handler();
    global_registry().write().unwrap().clear();
}
