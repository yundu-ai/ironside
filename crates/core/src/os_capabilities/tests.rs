use crate::agent::ActionRisk;

use super::*;

#[test]
fn capability_constants_and_risk_tiers_cover_all_eight_domains() {
    assert_eq!(ALL_OS_CAPABILITIES.len(), 12);
    for &cap in ALL_OS_CAPABILITIES {
        assert!(
            cap.starts_with("os."),
            "unexpected capability prefix: {cap}"
        );
        assert!(
            default_capability_risk(cap).is_some(),
            "missing default risk for {cap}"
        );
        assert!(
            capability_domain(cap).is_some(),
            "missing domain mapping for {cap}"
        );
    }

    assert_eq!(
        default_capability_risk(CAP_DEVICE_OBSERVE),
        Some(ActionRisk::Read)
    );
    assert_eq!(
        default_capability_risk(CAP_PERMISSION_QUERY),
        Some(ActionRisk::Read)
    );
    assert_eq!(
        default_capability_risk(CAP_SECURE_STORAGE_WRITE),
        Some(ActionRisk::Destructive)
    );
    assert_eq!(
        default_capability_risk(CAP_SECURE_STORAGE_READ),
        Some(ActionRisk::External)
    );
    assert!(is_high_sensitivity_capability(CAP_SECURE_STORAGE_READ));
    assert!(is_high_sensitivity_capability(CAP_SECURE_STORAGE_WRITE));
    assert!(is_high_sensitivity_capability(CAP_PERMISSION_REQUEST));
    assert!(is_high_sensitivity_capability(CAP_BIOMETRICS_AUTHENTICATE));
    assert!(is_high_sensitivity_capability(CAP_SHARE));
    assert!(is_high_sensitivity_capability(CAP_CLIPBOARD_READ));
    assert!(!is_high_sensitivity_capability(CAP_DEVICE_OBSERVE));
    assert!(!is_high_sensitivity_capability(CAP_PERMISSION_QUERY));
    assert_eq!(default_capability_risk("unknown.cap"), None);
}

#[test]
fn error_variants_round_trip_json_and_expose_stable_codes() {
    let errors = [
        (OsCapabilityError::Denied, "denied"),
        (OsCapabilityError::Restricted, "restricted"),
        (OsCapabilityError::PermanentlyDenied, "permanently_denied"),
        (OsCapabilityError::Cancelled, "cancelled"),
        (OsCapabilityError::Unavailable, "unavailable"),
        (OsCapabilityError::Unsupported, "unsupported"),
        (OsCapabilityError::InvalidInput, "invalid_input"),
        (OsCapabilityError::Internal("boom".into()), "internal"),
    ];
    for (err, expected_code) in errors {
        assert_eq!(err.code(), expected_code);
        assert!(!err.to_string().is_empty());
        let json = serde_json::to_string(&err).expect("serialize error");
        let parsed: OsCapabilityError = serde_json::from_str(&json).expect("deserialize error");
        assert_eq!(parsed, err);
    }
}

#[test]
fn secure_storage_entry_redacts_secret_in_debug_output() {
    let entry = SecureStorageEntry::from_utf8("ironside.app", "api-token", "super-secret-value");
    let debug = format!("{entry:?}");
    assert!(!debug.contains("super-secret-value"));
    assert!(debug.contains("redacted"));
}

#[test]
fn memory_secure_storage_and_error_injection_paths() {
    let mem = MemoryOsCapabilities::new();
    let key = SecureStorageKey::new("com.ironside.demo", "refresh_token");

    assert!(!mem.secure_storage_has(&key).unwrap());
    assert_eq!(mem.secure_storage_get(&key).unwrap(), None);

    mem.secure_storage_set(&SecureStorageEntry::from_utf8(
        "com.ironside.demo",
        "refresh_token",
        "tok-1234",
    ))
    .unwrap();
    assert!(mem.secure_storage_has(&key).unwrap());
    assert_eq!(
        mem.secure_storage_get(&key).unwrap(),
        Some(b"tok-1234".to_vec())
    );
    assert!(mem.secure_storage_delete(&key).unwrap());
    assert!(!mem.secure_storage_delete(&key).unwrap());

    assert_eq!(
        mem.secure_storage_get(&SecureStorageKey::new("", "acct")),
        Err(OsCapabilityError::InvalidInput)
    );

    mem.set_secure_storage_error(Some(OsCapabilityError::Denied));
    assert_eq!(mem.secure_storage_get(&key), Err(OsCapabilityError::Denied));
    mem.set_secure_storage_error(None);
    assert_eq!(mem.secure_storage_get(&key).unwrap(), None);
}

#[test]
fn memory_permissions_cover_denied_restricted_permanently_denied_and_cancelled() {
    let mem = MemoryOsCapabilities::new();
    assert_eq!(
        mem.permission_query(OsPermission::Camera).unwrap(),
        PermissionStatus::NotDetermined
    );
    assert_eq!(
        mem.permission_request(&PermissionRequest::new(OsPermission::Camera))
            .unwrap(),
        PermissionStatus::Granted
    );
    assert!(
        mem.permission_query(OsPermission::Camera)
            .unwrap()
            .is_usable()
    );

    mem.set_permission_status(OsPermission::Photos, PermissionStatus::Denied);
    assert_eq!(
        mem.permission_request(&PermissionRequest::new(OsPermission::Photos)),
        Err(OsCapabilityError::Denied)
    );

    mem.set_permission_status(
        OsPermission::Microphone,
        PermissionStatus::PermanentlyDenied,
    );
    assert_eq!(
        mem.permission_request(&PermissionRequest::new(OsPermission::Microphone)),
        Err(OsCapabilityError::PermanentlyDenied)
    );

    mem.set_permission_status(OsPermission::LocationAlways, PermissionStatus::Restricted);
    assert_eq!(
        mem.permission_request(&PermissionRequest::new(OsPermission::LocationAlways)),
        Err(OsCapabilityError::Restricted)
    );

    mem.set_permission_request_outcome(OsPermission::Contacts, Err(OsCapabilityError::Cancelled));
    assert_eq!(
        mem.permission_request(
            &PermissionRequest::new(OsPermission::Contacts).with_rationale("invite teammates")
        ),
        Err(OsCapabilityError::Cancelled)
    );
}

#[test]
fn memory_biometrics_scripted_unavailable_cancelled_and_success() {
    let mem = MemoryOsCapabilities::new();
    assert!(mem.biometrics_availability().unwrap().available);

    mem.push_biometric_auth_result(Err(OsCapabilityError::Denied));
    mem.push_biometric_auth_result(Err(OsCapabilityError::Cancelled));
    mem.push_biometric_auth_result(Ok(BiometricAuthResult {
        authenticated: true,
        used_kind: BiometricKind::Face,
    }));

    assert_eq!(
        mem.biometrics_authenticate(&BiometricAuthRequest::new("Unlock vault")),
        Err(OsCapabilityError::Denied)
    );
    assert_eq!(
        mem.biometrics_authenticate(&BiometricAuthRequest::new("Unlock vault")),
        Err(OsCapabilityError::Cancelled)
    );
    assert_eq!(
        mem.biometrics_authenticate(&BiometricAuthRequest::new("Unlock vault"))
            .unwrap(),
        BiometricAuthResult {
            authenticated: true,
            used_kind: BiometricKind::Face,
        }
    );

    mem.set_biometric_availability(BiometricAvailability::unavailable("no Touch ID hardware"));
    assert_eq!(
        mem.biometrics_authenticate(&BiometricAuthRequest::new("Unlock vault")),
        Err(OsCapabilityError::Unavailable)
    );
    assert_eq!(
        mem.biometrics_authenticate(&BiometricAuthRequest::new("   ")),
        Err(OsCapabilityError::InvalidInput)
    );
}

#[test]
fn memory_notifications_share_picker_deeplink_clipboard_and_device_state() {
    let mem = MemoryOsCapabilities::new();

    // Notifications
    let receipt = mem
        .notification_send(&OsNotificationRequest::new("Build", "Completed"))
        .unwrap();
    assert!(receipt.delivered);
    assert!(mem.notification_cancel(&receipt.id).unwrap());
    assert!(!mem.notification_cancel("missing").unwrap());
    assert_eq!(
        mem.notification_request_push_token().unwrap().provider,
        "memory"
    );

    // Share & Picker
    let share_res = mem
        .share(&ShareRequest {
            title: Some("Report".into()),
            text: Some("Q4 Summary".into()),
            ..Default::default()
        })
        .unwrap();
    assert!(share_res.completed);
    mem.set_pick_files_outcome(Err(OsCapabilityError::Cancelled));
    assert_eq!(
        mem.pick_files(&FilePickerRequest::default()),
        Err(OsCapabilityError::Cancelled)
    );
    mem.set_pick_media_outcome(Ok(vec![PickedItem {
        path_or_uri: "file:///tmp/photo.png".into(),
        display_name: Some("photo.png".into()),
        mime_type: Some("image/png".into()),
        size_bytes: Some(4096),
    }]));
    assert_eq!(
        mem.pick_media(&MediaPickerRequest {
            kind: MediaKind::Image,
            ..Default::default()
        })
        .unwrap()
        .len(),
        1
    );

    // DeepLink
    mem.set_initial_links(vec![DeepLinkRecord {
        url: "ironside://open/doc/42".into(),
        scheme: "ironside".into(),
        is_universal: false,
    }]);
    assert_eq!(mem.deeplink_initial_links().unwrap().len(), 1);
    assert!(mem.deeplink_open_url("https://ironside.dev/docs").unwrap());
    mem.deeplink_register_scheme(&SchemeRegistrationRequest {
        scheme: "ironside".into(),
        display_name: "Ironside".into(),
        bundle_id: Some("ai.yundu.ironside".into()),
    })
    .unwrap();
    assert_eq!(mem.registered_schemes().len(), 1);

    // Multimodal Clipboard
    mem.clipboard_write(&ClipboardPayload::Text {
        text: "hello".into(),
    })
    .unwrap();
    mem.clipboard_write(&ClipboardPayload::Html {
        html: "<b>hello</b>".into(),
        alt_text: Some("hello".into()),
    })
    .unwrap();
    mem.clipboard_write(&ClipboardPayload::Image(ClipboardImagePayload {
        width: 1,
        height: 1,
        rgba: vec![255, 0, 0, 255],
    }))
    .unwrap();
    mem.clipboard_write(&ClipboardPayload::Files {
        paths: vec!["/tmp/a.txt".into()],
    })
    .unwrap();
    assert!(matches!(
        mem.clipboard_read(ClipboardFormat::Text).unwrap(),
        Some(ClipboardPayload::Text { .. })
    ));
    assert!(matches!(
        mem.clipboard_read(ClipboardFormat::ImageRgba).unwrap(),
        Some(ClipboardPayload::Image(_))
    ));
    assert_eq!(
        mem.clipboard_write(&ClipboardPayload::Image(ClipboardImagePayload {
            width: 2,
            height: 2,
            rgba: vec![0; 4],
        })),
        Err(OsCapabilityError::InvalidInput)
    );

    // DeviceState: nominal vs low battery vs thermal throttling
    assert!(!DeviceStateSnapshot::default().should_throttle());
    let low_battery = DeviceStateSnapshot {
        battery_level_percent: Some(12),
        charging: false,
        power_source: PowerSource::Battery,
        ..DeviceStateSnapshot::default()
    };
    assert!(low_battery.should_throttle());
    let thermal_only = DeviceStateSnapshot {
        thermal_state: ThermalState::Serious,
        ..DeviceStateSnapshot::default()
    };
    assert!(thermal_only.should_throttle());

    let stressed = DeviceStateSnapshot {
        network: NetworkConnectivity::Cellular,
        network_metered: true,
        battery_level_percent: Some(9),
        charging: false,
        power_source: PowerSource::Battery,
        low_power_mode: true,
        thermal_state: ThermalState::Serious,
    };
    mem.set_device_state(stressed.clone());
    let snap = mem.device_state_snapshot().unwrap();
    assert_eq!(snap, stressed);
    assert!(snap.should_throttle());
}
