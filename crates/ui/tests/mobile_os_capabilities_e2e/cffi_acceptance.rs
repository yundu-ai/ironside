use std::ffi::CStr;
use std::ptr;
use std::sync::atomic::Ordering;

use ironside_core::agent::{ApprovalDecision, ApprovalId};
use ironside_core::os_capabilities::{
    CAP_BIOMETRICS_AUTHENTICATE, CAP_CLIPBOARD_READ, CAP_CLIPBOARD_WRITE, CAP_DEEPLINK_OPEN,
    CAP_DEVICE_OBSERVE, CAP_NOTIFICATION_SEND, CAP_PERMISSION_QUERY, CAP_PERMISSION_REQUEST,
    CAP_PICKER_OPEN, CAP_SECURE_STORAGE_READ, CAP_SECURE_STORAGE_WRITE, CAP_SHARE,
};
use ironside_ui::AppController;
use ironside_ui::mobile_bridge::{
    IronsideAppHandle, ironside_app_dispatch_os_capability_json,
    ironside_app_take_os_capability_result_json, ironside_string_free,
};
use serde_json::json;

use super::host_harness::{
    HOST_FREE_TEST_LOCK, HostBridge, PLATFORMS, assert_all_eight_unsupported, call, deny_probes,
    destroy, human, j, set_host, with_host,
};

// ============================================================================
// Section A: Real C-FFI Host Callback Acceptance (iOS / Android / HarmonyOS)
// ============================================================================

#[test]
fn unregistered_and_cleared_host_returns_explicit_unsupported_across_all_eight_domains() {
    let _guard = HOST_FREE_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let dummy = HostBridge::new(PLATFORMS[1], false);
    assert_eq!(set_host(ptr::null_mut(), Some(&dummy)), -1);

    let ctrl = AppController::new();
    assert!(!ctrl.has_os_capability_callback());
    let h = IronsideAppHandle::from_controller(ctrl);
    assert_all_eight_unsupported(h, "unregistered");

    let key = j(r#"{"service":"ai.ironside","account":"token"}"#);
    let (rc, res) = call(h, "agent", CAP_SECURE_STORAGE_READ, key);
    assert_eq!((rc, res["status"].as_str()), (1, Some("pending_approval")));

    let host = Box::new(HostBridge::new(PLATFORMS[1], false));
    assert_eq!(set_host(h, Some(&host)), 0);
    assert_eq!(human(h, CAP_DEVICE_OBSERVE, json!({})).0, 0);

    assert_eq!(set_host(h, None), 0);
    assert_all_eight_unsupported(h, "cleared");

    #[allow(unsafe_code)]
    unsafe {
        let bad = "{not-json";
        let rc = ironside_app_dispatch_os_capability_json(h, bad.as_ptr(), bad.len());
        assert_eq!(rc, -1);
        let raw = ironside_app_take_os_capability_result_json(h);
        let parsed = j(CStr::from_ptr(raw).to_str().unwrap());
        ironside_string_free(raw);
        assert_eq!(parsed["code"], "invalid_input");
    }
    destroy(h);
}

#[test]
fn cffi_host_callback_succeeds_across_all_eight_domains_for_ios_android_and_harmonyos() {
    for meta in PLATFORMS {
        let (tag, bio_kind, _) = meta;
        with_host(meta, false, 12, |h, host| {
            let secret = format!("s3cr3t-{tag}");
            let key = j(r#"{"service":"ai.ironside","account":"token"}"#);
            let put = json!({"service": "ai.ironside", "account": "token", "secret_utf8": secret});
            assert_eq!(human(h, CAP_SECURE_STORAGE_WRITE, put).0, 0);
            let (rc, res) = human(h, CAP_SECURE_STORAGE_READ, key.clone());
            assert_eq!(
                (rc, res["output"]["secret_utf8"].as_str()),
                (0, Some(secret.as_str()))
            );

            let before = host.calls.load(Ordering::SeqCst);
            let (rc, res) = call(h, "agent", CAP_SECURE_STORAGE_READ, key);
            assert_eq!((rc, host.calls.load(Ordering::SeqCst)), (1, before));
            let id = ApprovalId::new(res["approval_id"].as_u64().unwrap());
            let dec = ApprovalDecision::Approve {
                reason: Some(format!("{tag} ok")),
            };
            #[allow(unsafe_code)]
            let out = unsafe {
                (&mut *h)
                    .controller_mut()
                    .decide_os_capability_approval(id, dec)
                    .unwrap()
            };
            assert_eq!(out.outcome.unwrap().output["secret_utf8"], secret);
            assert_eq!(host.calls.load(Ordering::SeqCst), before + 1);

            let (rc, res) = human(h, CAP_PERMISSION_QUERY, j(r#"{"permission":"camera"}"#));
            assert_eq!((rc, res["output"]["status"].as_str()), (0, Some("granted")));
            let req = j(r#"{"permission":"camera","rationale":"Scan"}"#);
            let (rc, res) = human(h, CAP_PERMISSION_REQUEST, req);
            assert_eq!((rc, res["output"]["status"].as_str()), (0, Some("granted")));

            let (rc, res) = human(h, CAP_BIOMETRICS_AUTHENTICATE, j(r#"{"reason":"Unlock"}"#));
            assert_eq!(
                (rc, res["output"]["authenticated"].as_bool()),
                (0, Some(true))
            );
            assert_eq!(res["output"]["used_kind"], bio_kind);

            let notif = j(r#"{"request":{"id":"n-1","title":"Build","body":"Ready"}}"#);
            let (rc, res) = human(h, CAP_NOTIFICATION_SEND, notif);
            assert_eq!((rc, res["output"]["delivered"].as_bool()), (0, Some(true)));

            assert_eq!(human(h, CAP_SHARE, j(r#"{"text":"Shared"}"#)).0, 0);
            assert_eq!(call(h, "agent", CAP_SHARE, j(r#"{"text":"Agent"}"#)).0, 1);
            assert_eq!(human(h, CAP_PICKER_OPEN, j(r#"{"op":"pick_files"}"#)).0, 0);
            assert_eq!(
                human(h, CAP_DEEPLINK_OPEN, j(r#"{"url":"ironside://open/42"}"#)).0,
                0
            );

            let clip = format!("Copied-{tag}");
            let w = json!({"payload": {"kind": "text", "text": clip}});
            assert_eq!(human(h, CAP_CLIPBOARD_WRITE, w).0, 0);
            let (rc, res) = human(h, CAP_CLIPBOARD_READ, j(r#"{"format":"text"}"#));
            assert_eq!(
                (rc, res["output"]["text"].as_str()),
                (0, Some(clip.as_str()))
            );

            let (rc, res) = human(h, CAP_DEVICE_OBSERVE, json!({}));
            assert_eq!(
                (rc, res["output"]["battery_level_percent"].as_u64()),
                (0, Some(88))
            );
            assert_eq!(res["output"]["thermal_state"], "nominal");
        });
    }
}

#[test]
fn cffi_host_callback_propagates_denial_and_cancellation_for_ios_android_and_harmonyos() {
    for meta in PLATFORMS {
        let (tag, _, _) = meta;
        with_host(meta, true, 10, |h, _| {
            let (rc, res) = human(h, CAP_PERMISSION_QUERY, j(r#"{"permission":"camera"}"#));
            assert_eq!((rc, res["output"]["status"].as_str()), (0, Some("denied")));
            let req = j(r#"{"permission":"camera","rationale":"Scan"}"#);
            let (rc, res) = human(h, CAP_PERMISSION_REQUEST, req);
            assert_eq!(
                (rc, res["output"]["status"].as_str()),
                (0, Some("permanently_denied"))
            );

            for (token, action, raw) in deny_probes() {
                let (rc, res) = human(h, action, j(raw));
                assert_eq!(rc, -2, "{tag} {action}: {res}");
                assert!(
                    res["error"].as_str().unwrap_or("").contains(token),
                    "{tag}: {res}"
                );
            }
        });
    }
}
