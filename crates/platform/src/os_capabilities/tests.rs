use ironside_core::os_capabilities::{
    BiometricAuthRequest, BiometricAuthResult, BiometricKind, ClipboardImagePayload,
    ClipboardPayload, OsCapabilityError, OsCapabilityHost, OsNotificationRequest, OsPermission,
    PermissionStatus, SchemeRegistrationRequest, SecureStorageEntry, SecureStorageKey,
    ShareRequest,
};

use super::DesktopOsCapabilityHost;
use super::biometrics::{
    linux as bio_linux, map_macos_biometry_type, map_macos_la_error, map_polkit_check_result,
    map_windows_hello_availability, map_windows_hello_verification_result,
};
use super::permissions::{
    linux as perm_linux, map_apple_av_auth_status, map_apple_location_auth_status,
    map_apple_notification_auth_status, map_apple_photos_auth_status, map_windows_consent_value,
    map_xdg_portal_permission_values, windows_consent_subkey,
};
use super::security::{
    format_windows_credential_target, linux as sec_linux, map_macos_sec_status,
    map_windows_security_error,
};

#[test]
fn desktop_host_rejects_invalid_secure_storage_and_biometric_inputs() {
    let host = DesktopOsCapabilityHost::new();
    let bad_key = SecureStorageKey::new("", "acct");
    assert_eq!(
        host.secure_storage_get(&bad_key),
        Err(OsCapabilityError::InvalidInput)
    );
    assert_eq!(
        host.secure_storage_delete(&SecureStorageKey::new("svc", "bad\nacct")),
        Err(OsCapabilityError::InvalidInput)
    );
    assert_eq!(
        host.secure_storage_set(&SecureStorageEntry::from_utf8("svc", "", "secret")),
        Err(OsCapabilityError::InvalidInput)
    );
    assert_eq!(
        host.biometrics_authenticate(&BiometricAuthRequest::new("   ")),
        Err(OsCapabilityError::InvalidInput)
    );
}

#[test]
fn platform_security_and_biometric_mappers_are_deterministic() {
    assert_eq!(map_macos_sec_status(-128), OsCapabilityError::Cancelled);
    assert_eq!(map_macos_sec_status(-25293), OsCapabilityError::Denied);
    assert_eq!(map_macos_sec_status(-25291), OsCapabilityError::Unavailable);
    assert_eq!(map_macos_sec_status(-50), OsCapabilityError::InvalidInput);

    assert_eq!(map_windows_security_error(5), OsCapabilityError::Denied);
    assert_eq!(
        map_windows_security_error(1223),
        OsCapabilityError::Cancelled
    );
    assert_eq!(
        map_windows_security_error(1312),
        OsCapabilityError::Unavailable
    );
    assert_eq!(
        format_windows_credential_target(&SecureStorageKey::new("app.auth", "alice")),
        "ironside:app.auth/alice"
    );

    assert_eq!(map_macos_la_error(-1), OsCapabilityError::Denied);
    assert_eq!(map_macos_la_error(-2), OsCapabilityError::Cancelled);
    assert_eq!(map_macos_la_error(-6), OsCapabilityError::Unavailable);
    assert_eq!(map_macos_la_error(-8), OsCapabilityError::Restricted);
    assert_eq!(map_macos_biometry_type(1), BiometricKind::Fingerprint);
    assert_eq!(map_macos_biometry_type(2), BiometricKind::Face);
    assert_eq!(map_macos_biometry_type(4), BiometricKind::Iris);
    assert_eq!(map_macos_biometry_type(0), BiometricKind::None);

    let win_ok = map_windows_hello_availability(0);
    assert!(win_ok.available && win_ok.enrolled && win_ok.fallback_available);
    assert!(!map_windows_hello_availability(1).available);
    assert!(!map_windows_hello_availability(2).enrolled);
    assert!(!map_windows_hello_availability(3).available);
    assert!(map_windows_hello_availability(4).enrolled);

    assert_eq!(
        map_windows_hello_verification_result(0),
        Ok(BiometricAuthResult {
            authenticated: true,
            used_kind: BiometricKind::Multiple,
        })
    );
    assert_eq!(
        map_windows_hello_verification_result(2),
        Err(OsCapabilityError::Unavailable)
    );
    assert_eq!(
        map_windows_hello_verification_result(3),
        Err(OsCapabilityError::Restricted)
    );
    assert_eq!(
        map_windows_hello_verification_result(5),
        Err(OsCapabilityError::Denied)
    );
    assert_eq!(
        map_windows_hello_verification_result(6),
        Err(OsCapabilityError::Cancelled)
    );

    assert_eq!(
        map_polkit_check_result(true, false, false, BiometricKind::DeviceCredential),
        Ok(BiometricAuthResult {
            authenticated: true,
            used_kind: BiometricKind::DeviceCredential,
        })
    );
    assert_eq!(
        map_polkit_check_result(false, false, true, BiometricKind::DeviceCredential),
        Err(OsCapabilityError::Cancelled)
    );
    assert_eq!(
        map_polkit_check_result(false, true, false, BiometricKind::DeviceCredential),
        Err(OsCapabilityError::Unavailable)
    );
    assert_eq!(
        map_polkit_check_result(false, false, false, BiometricKind::DeviceCredential),
        Err(OsCapabilityError::Denied)
    );
}

#[test]
fn platform_permission_mappers_cover_macos_windows_and_linux_portal() {
    assert_eq!(map_apple_av_auth_status(0), PermissionStatus::NotDetermined);
    assert_eq!(map_apple_av_auth_status(1), PermissionStatus::Restricted);
    assert_eq!(map_apple_av_auth_status(2), PermissionStatus::Denied);
    assert_eq!(map_apple_av_auth_status(3), PermissionStatus::Granted);

    assert_eq!(map_apple_photos_auth_status(4), PermissionStatus::Limited);
    assert_eq!(
        map_apple_location_auth_status(4, false),
        PermissionStatus::Granted
    );
    assert_eq!(
        map_apple_location_auth_status(4, true),
        PermissionStatus::Limited
    );
    assert_eq!(
        map_apple_notification_auth_status(1),
        PermissionStatus::Denied
    );
    assert_eq!(
        map_apple_notification_auth_status(2),
        PermissionStatus::Granted
    );
    assert_eq!(
        map_apple_notification_auth_status(3),
        PermissionStatus::Limited
    );

    assert_eq!(
        map_windows_consent_value("Allow"),
        PermissionStatus::Granted
    );
    assert_eq!(map_windows_consent_value("Deny"), PermissionStatus::Denied);
    assert_eq!(
        map_windows_consent_value("Prompt"),
        PermissionStatus::NotDetermined
    );
    assert_eq!(windows_consent_subkey(OsPermission::Camera), Some("webcam"));
    assert_eq!(
        windows_consent_subkey(OsPermission::Microphone),
        Some("microphone")
    );

    assert_eq!(
        map_xdg_portal_permission_values(&["yes".into()]),
        PermissionStatus::Granted
    );
    assert_eq!(
        map_xdg_portal_permission_values(&["no".into()]),
        PermissionStatus::Denied
    );
    assert_eq!(
        map_xdg_portal_permission_values(&["ask".into()]),
        PermissionStatus::NotDetermined
    );
}

#[test]
fn linux_secret_service_dbus_codecs_roundtrip_wire_layout() {
    let open_body = sec_linux::encode_open_session_plain_body();
    assert!(!open_body.is_empty());

    let attrs = sec_linux::encode_secret_attributes_dict("ironside.app", "user1");
    assert!(attrs.len() > 16);

    let create_body = sec_linux::encode_create_item_body(
        "/org/freedesktop/secrets/session/s1",
        &SecureStorageEntry::from_utf8("ironside.app", "user1", "secret-val"),
    );
    assert!(create_body.len() > 64);

    let mut reply = vec![1, b's', 0, 0];
    reply.extend_from_slice(&0u32.to_le_bytes());
    reply.push(0);
    while reply.len() % 4 != 0 {
        reply.push(0);
    }
    let path = "/org/freedesktop/secrets/session/s1";
    reply.extend_from_slice(&(path.len() as u32).to_le_bytes());
    reply.extend_from_slice(path.as_bytes());
    reply.push(0);
    assert_eq!(
        sec_linux::decode_open_session_path(&reply).as_deref(),
        Some(path)
    );

    let item = "/org/freedesktop/secrets/collection/default/1";
    let mut item_payload = Vec::new();
    item_payload.extend_from_slice(&(item.len() as u32).to_le_bytes());
    item_payload.extend_from_slice(item.as_bytes());
    item_payload.push(0);
    let mut search_reply = Vec::new();
    search_reply.extend_from_slice(&(item_payload.len() as u32).to_le_bytes());
    search_reply.extend_from_slice(&item_payload);
    assert_eq!(
        sec_linux::decode_first_search_item_path(&search_reply).as_deref(),
        Some(item)
    );

    let mut sec_reply = Vec::new();
    sec_reply.extend_from_slice(&(path.len() as u32).to_le_bytes());
    sec_reply.extend_from_slice(path.as_bytes());
    sec_reply.push(0);
    while sec_reply.len() % 4 != 0 {
        sec_reply.push(0);
    }
    sec_reply.extend_from_slice(&0u32.to_le_bytes());
    sec_reply.extend_from_slice(&3u32.to_le_bytes());
    sec_reply.extend_from_slice(b"tok");
    assert_eq!(
        sec_linux::decode_get_secret_value(&sec_reply).as_deref(),
        Some(b"tok".as_slice())
    );
}

#[test]
fn linux_portal_permission_and_polkit_dbus_codecs_decode_correctly() {
    assert_eq!(
        perm_linux::xdg_portal_permission_target(OsPermission::Camera),
        Some(("devices", "camera"))
    );
    assert_eq!(
        perm_linux::xdg_portal_permission_target(OsPermission::Notifications),
        Some(("notifications", "notification"))
    );
    assert_eq!(
        perm_linux::xdg_portal_permission_target(OsPermission::Files),
        None
    );

    let lookup_body = perm_linux::encode_portal_permission_lookup_body("devices", "camera");
    assert!(lookup_body.len() >= 16);

    let mut perm_reply = Vec::new();
    let app_id = "ai.yundu.ironside";
    let mut entry = Vec::new();
    entry.extend_from_slice(&(app_id.len() as u32).to_le_bytes());
    entry.extend_from_slice(app_id.as_bytes());
    entry.push(0);
    while entry.len() % 4 != 0 {
        entry.push(0);
    }
    let mut tok_arr = Vec::new();
    tok_arr.extend_from_slice(&2u32.to_le_bytes());
    tok_arr.extend_from_slice(b"no\0");
    entry.extend_from_slice(&(tok_arr.len() as u32).to_le_bytes());
    entry.extend_from_slice(&tok_arr);

    perm_reply.extend_from_slice(&(entry.len() as u32).to_le_bytes());
    perm_reply.extend_from_slice(&[0, 0, 0, 0]);
    perm_reply.extend_from_slice(&entry);

    let vals = perm_linux::decode_portal_permission_values(&perm_reply, Some(app_id))
        .expect("decode portal permission values");
    assert_eq!(vals, vec!["no".to_string()]);
    assert_eq!(
        map_xdg_portal_permission_values(&vals),
        PermissionStatus::Denied
    );

    assert!(!bio_linux::encode_name_has_owner_body("org.freedesktop.PolicyKit1").is_empty());
    assert_eq!(bio_linux::decode_dbus_bool(&1u32.to_le_bytes()), Some(true));
    assert_eq!(
        bio_linux::decode_dbus_bool(&0u32.to_le_bytes()),
        Some(false)
    );
    let polkit_req = bio_linux::encode_polkit_check_authorization_body(
        4242,
        98765,
        1000,
        "org.freedesktop.policykit.exec",
        "Authenticate vault access",
        true,
    );
    assert!(polkit_req.len() > 64);

    let mut polkit_reply = Vec::new();
    polkit_reply.extend_from_slice(&0u32.to_le_bytes());
    polkit_reply.extend_from_slice(&0u32.to_le_bytes());
    let mut dict = Vec::new();
    let k = "polkit.dismissed";
    let v = "true";
    dict.extend_from_slice(&(k.len() as u32).to_le_bytes());
    dict.extend_from_slice(k.as_bytes());
    dict.push(0);
    while dict.len() % 4 != 0 {
        dict.push(0);
    }
    dict.extend_from_slice(&(v.len() as u32).to_le_bytes());
    dict.extend_from_slice(v.as_bytes());
    dict.push(0);
    polkit_reply.extend_from_slice(&(dict.len() as u32).to_le_bytes());
    polkit_reply.extend_from_slice(&[0, 0, 0, 0]);
    polkit_reply.extend_from_slice(&dict);

    assert_eq!(
        bio_linux::decode_polkit_check_authorization_reply(&polkit_reply),
        Some((false, false, true))
    );
}

#[test]
fn desktop_host_probes_all_eight_domains_safely_without_panicking() {
    let host = DesktopOsCapabilityHost::new();

    let avail = host
        .biometrics_availability()
        .expect("availability probe should return structured result");
    if !avail.available {
        assert!(!avail.enrolled);
    }

    let files_status = host
        .permission_query(OsPermission::Files)
        .expect("files permission query should succeed");
    assert_ne!(files_status, PermissionStatus::PermanentlyDenied);

    let snap = host
        .device_state_snapshot()
        .expect("device state snapshot should succeed");
    assert!(snap.battery_level_percent.is_none_or(|pct| pct <= 100));

    // Notifications: invalid input and push token unsupported.
    assert_eq!(
        host.notification_send(&OsNotificationRequest::new("", "")),
        Err(OsCapabilityError::InvalidInput)
    );
    assert_eq!(
        host.notification_request_push_token(),
        Err(OsCapabilityError::Unsupported)
    );

    // Share / deeplink / clipboard contracts.
    assert_eq!(
        host.share(&ShareRequest::default()),
        Err(OsCapabilityError::InvalidInput)
    );
    assert_eq!(
        host.deeplink_open_url("javascript:alert(1)"),
        Err(OsCapabilityError::Denied)
    );
    assert!(
        host.deeplink_register_scheme(&SchemeRegistrationRequest {
            scheme: "ironside".to_string(),
            display_name: "Ironside".to_string(),
            bundle_id: Some("ai.yundu.ironside".to_string()),
        })
        .is_ok()
    );

    // Inbound URI queue wired through `deeplink_initial_links`.
    let queued = host
        .enqueue_inbound_deep_link("ironside://workspace/item?id=99")
        .expect("enqueue allowed custom scheme");
    assert_eq!(queued.scheme, "ironside");
    let drained = host.deeplink_initial_links().expect("drain initial links");
    assert!(drained.iter().any(|r| r.url == queued.url));

    assert_eq!(
        host.clipboard_write(&ClipboardPayload::Image(ClipboardImagePayload {
            width: 2,
            height: 2,
            rgba: vec![0; 4],
        })),
        Err(OsCapabilityError::InvalidInput)
    );
}
