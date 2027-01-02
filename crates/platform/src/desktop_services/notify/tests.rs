use std::sync::{Arc, Mutex};

use super::super::dbus::encode_freedesktop_notify_body;
use super::{
    NotificationCloseEvent, NotificationCloseReason, NotificationSpec, build_windows_toast_xml,
    clear_notification_close_handler, dispatch_notification_close, encode_linux_notify_body,
    resolve_macos_notification_identifier, set_notification_close_handler,
};

#[test]
fn notification_spec_defaults_and_effective_sound_respect_silent_flag() {
    let default_spec = NotificationSpec::new("Build", "Done");
    assert!(default_spec.sound);
    assert!(!default_spec.silent);
    assert!(default_spec.effective_sound());
    assert_eq!(default_spec.badge, None);
    assert_eq!(default_spec.tag, None);
    assert_eq!(default_spec.icon, None);
    assert!(!default_spec.require_interaction);
    assert_eq!(default_spec.custom_id, None);

    let silent_spec = NotificationSpec::new("Build", "Done")
        .with_sound(true)
        .with_silent(true);
    assert!(!silent_spec.effective_sound());

    let muted_spec = NotificationSpec::new("Build", "Done").with_sound(false);
    assert!(!muted_spec.effective_sound());
}

#[test]
fn macos_identifier_resolution_prefers_tag_then_custom_id_then_fallback() {
    let both = NotificationSpec::new("T", "B")
        .with_custom_id("custom-1")
        .with_tag("tag-1");
    assert_eq!(resolve_macos_notification_identifier(&both, 9), "tag-1");

    let custom_only = NotificationSpec::new("T", "B").with_custom_id("custom-1");
    assert_eq!(
        resolve_macos_notification_identifier(&custom_only, 9),
        "custom-1"
    );

    let fallback = NotificationSpec::new("T", "B");
    assert_eq!(
        resolve_macos_notification_identifier(&fallback, 9),
        "ironside-notify-9"
    );
}

#[test]
fn linux_dbus_notify_encoder_matches_baseline_and_encodes_extended_options() {
    // Baseline spec with default options must match `encode_freedesktop_notify_body` byte-for-byte.
    let baseline = NotificationSpec::new("Title", "Body").with_action("open", "Open");
    let encoded_baseline = encode_linux_notify_body(&baseline, 0);
    let reference =
        encode_freedesktop_notify_body("Ironside", 0, "", "Title", "Body", &["open", "Open"], -1);
    assert_eq!(encoded_baseline, reference);

    // Extended options: replaces_id, icon, silent -> suppress-sound, require_interaction ->
    // resident + expire_timeout=0, tag -> x-canonical-private-synchronous, badge -> x-ironside-badge.
    let extended = NotificationSpec::new("Alert", "Approval required")
        .with_icon("dialog-warning")
        .with_silent(true)
        .with_require_interaction(true)
        .with_tag("approval-group")
        .with_badge(5);
    let bytes = encode_linux_notify_body(&extended, 42);

    // Verify `replaces_id` = 42 immediately after `"Ironside"` string (4-byte len + 8 bytes + NUL = 13 -> aligned to 16).
    let replaces_id = u32::from_le_bytes(bytes[16..20].try_into().unwrap());
    assert_eq!(replaces_id, 42);

    // Verify `app_icon` follows `replaces_id` at offset 20.
    let icon_len = u32::from_le_bytes(bytes[20..24].try_into().unwrap()) as usize;
    assert_eq!(&bytes[24..24 + icon_len], b"dialog-warning");

    // Verify hint keys appear in the D-Bus hints dict.
    assert!(
        bytes
            .windows(b"suppress-sound".len())
            .any(|w| w == b"suppress-sound")
    );
    assert!(bytes.windows(b"resident".len()).any(|w| w == b"resident"));
    assert!(
        bytes
            .windows(b"x-canonical-private-synchronous".len())
            .any(|w| w == b"x-canonical-private-synchronous")
    );
    assert!(
        bytes
            .windows(b"approval-group".len())
            .any(|w| w == b"approval-group")
    );
    assert!(
        bytes
            .windows(b"x-ironside-badge".len())
            .any(|w| w == b"x-ironside-badge")
    );

    // Verify trailing `expire_timeout` is `0` when `require_interaction == true`.
    let expire_timeout = i32::from_le_bytes(bytes[bytes.len() - 4..].try_into().unwrap());
    assert_eq!(expire_timeout, 0);
}

#[test]
fn windows_toast_xml_encodes_icon_silent_require_interaction_and_launch_tag() {
    let loud = NotificationSpec::new("Sync", "Done");
    let loud_xml = build_windows_toast_xml(&loud);
    assert!(!loud_xml.contains("scenario=\"reminder\""));
    assert!(!loud_xml.contains("<audio silent=\"true\"/>"));
    assert!(!loud_xml.contains("appLogoOverride"));

    let rich = NotificationSpec::new("Approval", "Deploy v2")
        .with_icon("file:///C:/icons/app.png")
        .with_tag("deploy-v2")
        .with_silent(true)
        .with_require_interaction(true);
    let xml = build_windows_toast_xml(&rich);
    assert!(xml.contains("scenario=\"reminder\""));
    assert!(xml.contains("launch=\"deploy-v2\""));
    assert!(
        xml.contains("<image placement=\"appLogoOverride\" src=\"file:///C:/icons/app.png\"/>")
    );
    assert!(xml.contains("<audio silent=\"true\"/>"));
}

#[test]
fn notification_close_callback_registers_dispatches_and_clears() {
    let _guard = super::callback_test_lock()
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let captured = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&captured);
    set_notification_close_handler(move |ev| {
        sink.lock().unwrap().push(ev);
    });

    let ev = NotificationCloseEvent {
        notification_id: 77,
        reason: NotificationCloseReason::Dismissed,
    };
    assert!(dispatch_notification_close(ev.clone()));
    clear_notification_close_handler();
    assert!(!dispatch_notification_close(ev.clone()));
    assert_eq!(*captured.lock().unwrap(), vec![ev]);
}
