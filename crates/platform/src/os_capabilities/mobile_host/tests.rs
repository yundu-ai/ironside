use std::sync::{Arc, Mutex};

use ironside_core::os_capabilities::{
    BiometricAuthRequest, BiometricAuthResult, BiometricAvailability, BiometricKind,
    ClipboardFormat, ClipboardImagePayload, ClipboardPayload, DeepLinkRecord, DeviceStateSnapshot,
    FileFilterSpec, FilePickerRequest, MediaKind, MediaPickerRequest, MemoryOsCapabilities,
    NetworkConnectivity, OsCapabilityError, OsCapabilityHost, OsNotificationAction,
    OsNotificationReceipt, OsNotificationRequest, OsPermission, PermissionRequest,
    PermissionStatus, PickedItem, PowerSource, PushTokenResponse, SaveFileRequest,
    SchemeRegistrationRequest, SecureStorageEntry, SecureStorageKey, ShareRequest, ShareResult,
    ThermalState,
};

use super::CallbackOsCapabilityHost;

fn assert_send_sync<T: Send + Sync>() {}

#[test]
fn callback_host_is_send_sync_and_returns_unsupported_without_callback() {
    assert_send_sync::<CallbackOsCapabilityHost>();
    let host = CallbackOsCapabilityHost::new();
    assert!(!host.has_callback());

    let key = SecureStorageKey::new("app.vault", "alice");
    let entry = SecureStorageEntry::from_utf8("app.vault", "alice", "s3cr3t");

    assert_eq!(
        host.secure_storage_get(&key),
        Err(OsCapabilityError::Unsupported)
    );
    assert_eq!(
        host.secure_storage_set(&entry),
        Err(OsCapabilityError::Unsupported)
    );
    assert_eq!(
        host.secure_storage_delete(&key),
        Err(OsCapabilityError::Unsupported)
    );
    assert_eq!(
        host.permission_query(OsPermission::Camera),
        Err(OsCapabilityError::Unsupported)
    );
    assert_eq!(
        host.permission_request(&PermissionRequest::new(OsPermission::Notifications)),
        Err(OsCapabilityError::Unsupported)
    );
    assert_eq!(
        host.biometrics_availability(),
        Err(OsCapabilityError::Unsupported)
    );
    assert_eq!(
        host.biometrics_authenticate(&BiometricAuthRequest::new("Unlock vault")),
        Err(OsCapabilityError::Unsupported)
    );
    assert_eq!(
        host.notification_send(&OsNotificationRequest::new("Hi", "Body")),
        Err(OsCapabilityError::Unsupported)
    );
    assert_eq!(
        host.notification_cancel("n-1"),
        Err(OsCapabilityError::Unsupported)
    );
    assert_eq!(
        host.notification_request_push_token(),
        Err(OsCapabilityError::Unsupported)
    );
    assert_eq!(
        host.share(&ShareRequest {
            text: Some("hello".into()),
            ..Default::default()
        }),
        Err(OsCapabilityError::Unsupported)
    );
    assert_eq!(
        host.pick_files(&FilePickerRequest::default()),
        Err(OsCapabilityError::Unsupported)
    );
    assert_eq!(
        host.pick_media(&MediaPickerRequest::default()),
        Err(OsCapabilityError::Unsupported)
    );
    assert_eq!(
        host.save_file(&SaveFileRequest::default()),
        Err(OsCapabilityError::Unsupported)
    );
    assert_eq!(
        host.deeplink_initial_links(),
        Err(OsCapabilityError::Unsupported)
    );
    assert_eq!(
        host.deeplink_open_url("https://example.com"),
        Err(OsCapabilityError::Unsupported)
    );
    assert_eq!(
        host.deeplink_register_scheme(&SchemeRegistrationRequest {
            scheme: "ironside".into(),
            display_name: "Ironside".into(),
            bundle_id: None,
        }),
        Err(OsCapabilityError::Unsupported)
    );
    assert_eq!(
        host.clipboard_read(ClipboardFormat::Text),
        Err(OsCapabilityError::Unsupported)
    );
    assert_eq!(
        host.clipboard_write(&ClipboardPayload::Text { text: "x".into() }),
        Err(OsCapabilityError::Unsupported)
    );
    assert_eq!(
        host.device_state_snapshot(),
        Err(OsCapabilityError::Unsupported)
    );
}

#[test]
fn callback_host_returns_unsupported_when_callback_returns_none_and_uses_explicit_fallback() {
    let none_host = CallbackOsCapabilityHost::with_callback(|_| None);
    assert!(none_host.has_callback());
    assert_eq!(
        none_host.device_state_snapshot(),
        Err(OsCapabilityError::Unsupported)
    );

    let mem = Arc::new(MemoryOsCapabilities::new());
    let fallback_host = CallbackOsCapabilityHost::with_fallback(mem);
    let key = SecureStorageKey::new("test.svc", "acct");
    fallback_host
        .secure_storage_set(&SecureStorageEntry::from_utf8("test.svc", "acct", "tok"))
        .expect("explicit fallback set");
    assert_eq!(
        fallback_host
            .secure_storage_get(&key)
            .expect("explicit fallback get"),
        Some(b"tok".to_vec())
    );
}

#[test]
fn callback_host_roundtrips_all_eight_domains() {
    let seen = Arc::new(Mutex::new(Vec::<String>::new()));
    let seen_cb = Arc::clone(&seen);

    let host = CallbackOsCapabilityHost::with_callback(move |req| {
        seen_cb.lock().unwrap().push(req.to_string());
        if req.contains("\"domain\":\"secure_storage\"") {
            if req.contains("\"op\":\"set\"") {
                assert!(req.contains("\"secret_base64\":\"dG9rZW4tNDI=\""));
                return Some(r#"{"ok":true,"data":{}}"#.into());
            }
            if req.contains("\"op\":\"get\"") {
                return Some(
                    r#"{"ok":true,"data":{"found":true,"secret_base64":"dG9rZW4tNDI="}}"#.into(),
                );
            }
            if req.contains("\"op\":\"delete\"") {
                return Some(r#"{"ok":true,"data":{"deleted":true}}"#.into());
            }
        }
        if req.contains("\"domain\":\"permissions\"") {
            if req.contains("\"op\":\"check\"") {
                return Some(r#"{"ok":true,"data":{"status":"limited"}}"#.into());
            }
            if req.contains("\"op\":\"request\"") {
                return Some(r#"{"ok":true,"data":{"status":"granted"}}"#.into());
            }
        }
        if req.contains("\"domain\":\"biometrics\"") {
            if req.contains("\"op\":\"availability\"") {
                return Some(
                    r#"{"ok":true,"data":{"available":true,"enrolled":true,"kind":"face","fallback_available":true,"reason":null}}"#
                        .into(),
                );
            }
            if req.contains("\"op\":\"authenticate\"") {
                return Some(
                    r#"{"ok":true,"data":{"authenticated":true,"used_kind":"face"}}"#.into(),
                );
            }
        }
        if req.contains("\"domain\":\"notifications\"") {
            if req.contains("\"op\":\"post\"") {
                return Some(r#"{"ok":true,"data":{"id":"notif-7","delivered":true}}"#.into());
            }
            if req.contains("\"op\":\"cancel\"") {
                return Some(r#"{"ok":true,"data":{"cancelled":true}}"#.into());
            }
            if req.contains("\"op\":\"request_push_token\"") {
                return Some(
                    r#"{"ok":true,"data":{"token":"apns-hex-99","provider":"apns"}}"#.into(),
                );
            }
        }
        if req.contains("\"domain\":\"share_picker\"") {
            if req.contains("\"op\":\"share\"") {
                return Some(
                    r#"{"ok":true,"data":{"completed":true,"target_activity":"com.apple.UIKit.activity.CopyToPasteboard"}}"#
                        .into(),
                );
            }
            if req.contains("\"op\":\"pick_files\"") || req.contains("\"op\":\"pick_media\"") {
                return Some(
                    r#"{"ok":true,"data":{"items":[{"path_or_uri":"file:///tmp/a.pdf","display_name":"a.pdf","mime_type":"application/pdf","size_bytes":128}]}}"#
                        .into(),
                );
            }
            if req.contains("\"op\":\"save_file\"") {
                return Some(
                    r#"{"ok":true,"data":{"item":{"path_or_uri":"file:///tmp/out.txt","display_name":"out.txt"}}}"#
                        .into(),
                );
            }
        }
        if req.contains("\"domain\":\"deep_links\"") {
            if req.contains("\"op\":\"consume_pending\"") {
                return Some(
                    r#"{"ok":true,"data":{"links":[{"url":"ironside://item/42","scheme":"ironside","is_universal":false}]}}"#
                        .into(),
                );
            }
            if req.contains("\"op\":\"open_url\"") {
                return Some(r#"{"ok":true,"data":{"opened":true}}"#.into());
            }
            if req.contains("\"op\":\"register_scheme\"") {
                return Some(r#"{"ok":true,"data":{}}"#.into());
            }
        }
        if req.contains("\"domain\":\"clipboard\"") {
            if req.contains("\"op\":\"write_text\"") || req.contains("\"op\":\"write\"") {
                return Some(r#"{"ok":true,"data":{}}"#.into());
            }
            if req.contains("\"op\":\"read_text\"") {
                return Some(r#"{"ok":true,"data":{"found":true,"text":"hello\nworld"}}"#.into());
            }
            if req.contains("\"format\":\"image_rgba\"") {
                return Some(
                    r#"{"ok":true,"data":{"found":true,"width":1,"height":1,"rgba_base64":"//8AAQ=="}}"#
                        .into(),
                );
            }
        }
        if req.contains("\"domain\":\"device_state\"") {
            return Some(
                r#"{"ok":true,"data":{"network":"wifi","network_metered":false,"battery_level_percent":84,"charging":true,"power_source":"ac","low_power_mode":false,"thermal_state":"fair"}}"#
                    .into(),
            );
        }
        None
    });

    // 1. SecureStorage
    let key = SecureStorageKey::new("ai.yundu.ironside", "token");
    host.secure_storage_set(&SecureStorageEntry::from_utf8(
        "ai.yundu.ironside",
        "token",
        "token-42",
    ))
    .unwrap();
    assert_eq!(
        host.secure_storage_get(&key).unwrap(),
        Some(b"token-42".to_vec())
    );
    assert!(host.secure_storage_has(&key).unwrap());
    assert!(host.secure_storage_delete(&key).unwrap());

    // 2. Permissions
    assert_eq!(
        host.permission_query(OsPermission::Photos).unwrap(),
        PermissionStatus::Limited
    );
    assert_eq!(
        host.permission_request(
            &PermissionRequest::new(OsPermission::Camera).with_rationale("Scan QR")
        )
        .unwrap(),
        PermissionStatus::Granted
    );

    // 3. Biometrics
    assert_eq!(
        host.biometrics_availability().unwrap(),
        BiometricAvailability {
            available: true,
            enrolled: true,
            kind: BiometricKind::Face,
            fallback_available: true,
            reason: None,
        }
    );
    assert_eq!(
        host.biometrics_authenticate(
            &BiometricAuthRequest::new("Approve action").with_device_credential_fallback(true)
        )
        .unwrap(),
        BiometricAuthResult {
            authenticated: true,
            used_kind: BiometricKind::Face,
        }
    );

    // 4. Notifications
    let mut notif = OsNotificationRequest::new("Alert", "Approval needed");
    notif.badge = Some(3);
    notif.actions.push(OsNotificationAction {
        id: "approve".into(),
        label: "Approve".into(),
    });
    assert_eq!(
        host.notification_send(&notif).unwrap(),
        OsNotificationReceipt {
            id: "notif-7".into(),
            delivered: true,
        }
    );
    assert!(host.notification_cancel("notif-7").unwrap());
    assert_eq!(
        host.notification_request_push_token().unwrap(),
        PushTokenResponse {
            token: "apns-hex-99".into(),
            provider: "apns".into(),
        }
    );

    // 5. ShareAndPicker
    assert_eq!(
        host.share(&ShareRequest {
            title: Some("Report".into()),
            text: Some("Ready".into()),
            url: Some("https://ironside.dev".into()),
            file_paths: vec![],
        })
        .unwrap(),
        ShareResult {
            completed: true,
            target_activity: Some("com.apple.UIKit.activity.CopyToPasteboard".into()),
        }
    );
    let picked = host
        .pick_files(&FilePickerRequest {
            multiple: true,
            filters: vec![FileFilterSpec {
                label: "PDF".into(),
                extensions: vec!["pdf".into()],
            }],
            ..Default::default()
        })
        .unwrap();
    assert_eq!(
        picked,
        vec![PickedItem {
            path_or_uri: "file:///tmp/a.pdf".into(),
            display_name: Some("a.pdf".into()),
            mime_type: Some("application/pdf".into()),
            size_bytes: Some(128),
        }]
    );
    assert_eq!(
        host.pick_media(&MediaPickerRequest {
            kind: MediaKind::Image,
            multiple: false,
            max_items: Some(1),
            ..Default::default()
        })
        .unwrap()
        .len(),
        1
    );
    assert_eq!(
        host.save_file(&SaveFileRequest {
            suggested_name: Some("out.txt".into()),
            ..Default::default()
        })
        .unwrap()
        .unwrap()
        .path_or_uri,
        "file:///tmp/out.txt"
    );

    // 6. DeepLink
    assert_eq!(
        host.deeplink_initial_links().unwrap(),
        vec![DeepLinkRecord {
            url: "ironside://item/42".into(),
            scheme: "ironside".into(),
            is_universal: false,
        }]
    );
    assert!(host.deeplink_open_url("https://ironside.dev").unwrap());
    host.deeplink_register_scheme(&SchemeRegistrationRequest {
        scheme: "ironside".into(),
        display_name: "Ironside".into(),
        bundle_id: Some("ai.yundu.ironside".into()),
    })
    .unwrap();

    // 7. Clipboard
    host.clipboard_write(&ClipboardPayload::Text {
        text: "hello\nworld".into(),
    })
    .unwrap();
    assert_eq!(
        host.clipboard_read(ClipboardFormat::Text).unwrap(),
        Some(ClipboardPayload::Text {
            text: "hello\nworld".into(),
        })
    );
    let img = ClipboardImagePayload {
        width: 1,
        height: 1,
        rgba: vec![255, 255, 0, 1],
    };
    host.clipboard_write(&ClipboardPayload::Image(img.clone()))
        .unwrap();
    assert_eq!(
        host.clipboard_read(ClipboardFormat::ImageRgba).unwrap(),
        Some(ClipboardPayload::Image(img))
    );

    // 8. DeviceState
    assert_eq!(
        host.device_state_snapshot().unwrap(),
        DeviceStateSnapshot {
            network: NetworkConnectivity::Wifi,
            network_metered: false,
            battery_level_percent: Some(84),
            charging: true,
            power_source: PowerSource::Ac,
            low_power_mode: false,
            thermal_state: ThermalState::Fair,
        }
    );
    assert!(seen.lock().unwrap().len() >= 19);
}

#[test]
fn callback_host_normalizes_all_error_codes_and_validates_inputs() {
    let cases = [
        ("denied", OsCapabilityError::Denied),
        ("restricted", OsCapabilityError::Restricted),
        ("permanently_denied", OsCapabilityError::PermanentlyDenied),
        ("cancelled", OsCapabilityError::Cancelled),
        ("canceled", OsCapabilityError::Cancelled),
        ("unavailable", OsCapabilityError::Unavailable),
        ("unsupported", OsCapabilityError::Unsupported),
        ("invalid_input", OsCapabilityError::InvalidInput),
    ];
    for (wire, expected) in cases {
        let host = CallbackOsCapabilityHost::with_callback(move |_| {
            Some(format!(r#"{{"ok":false,"code":"{wire}","error":"msg"}}"#))
        });
        assert_eq!(host.biometrics_availability(), Err(expected));
    }

    let internal_host = CallbackOsCapabilityHost::with_callback(|_| {
        Some(r#"{"ok":false,"code":"internal","error":"keychain locked"}"#.into())
    });
    assert_eq!(
        internal_host.biometrics_availability(),
        Err(OsCapabilityError::Internal("keychain locked".into()))
    );

    let host = CallbackOsCapabilityHost::new();
    host.set_callback(|_| Some(r#"{"ok":true,"data":{"opened":true}}"#.into()));
    assert!(host.deeplink_open_url("https://ironside.dev").unwrap());
    assert_eq!(
        host.deeplink_open_url("not-a-url"),
        Err(OsCapabilityError::InvalidInput)
    );
    host.clear_callback();
    assert!(!host.has_callback());
    assert_eq!(
        host.deeplink_open_url("https://ironside.dev"),
        Err(OsCapabilityError::Unsupported)
    );
}
