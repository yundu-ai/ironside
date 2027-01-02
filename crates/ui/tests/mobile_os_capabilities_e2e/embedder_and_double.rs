use std::path::Path;

use ironside_core::os_capabilities::{CAP_SECURE_STORAGE_READ, CAP_SECURE_STORAGE_WRITE};
use ironside_ui::AppController;
use ironside_ui::mobile_bridge::IronsideAppHandle;

use super::host_harness::{destroy, human, j};

#[test]
fn three_platform_embedders_register_os_capability_handler_before_first_frame() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |rel: &str| std::fs::read_to_string(root.join(rel)).expect(rel);
    let check_order = |rel: &str, markers: &str| {
        let src = read(rel);
        let mut prev = 0;
        for m in markers.split('|') {
            let pos = src.find(m).unwrap_or_else(|| panic!("{rel} missing `{m}`"));
            assert!(pos >= prev, "{rel}: `{m}` out of order");
            prev = pos;
        }
    };
    let check_syms = |src: &str, label: &str, syms: &str| {
        for s in syms.split('|') {
            assert!(src.contains(s), "{label} missing `{s}`");
        }
    };

    check_order(
        "platform-shells/ios/IronsideViewController.swift",
        "appHandle = createAppHandle()|registerOsCapabilityHandler(handle: handle)|metalView.ensureDisplayLinkRunning()|ironside_app_set_os_capability_handler(handle, nil, nil, nil)",
    );
    check_order(
        "platform-shells/android/IronsideActivity.kt",
        "appHandle = createAppHandle()|nativeRegisterOsCapabilityHandler(appHandle, this)|setContentView(rootContainer)|nativeClearOsCapabilityHandler(appHandle)|nativeDestroy(appHandle)",
    );
    check_order(
        "platform-shells/harmonyos/ironside/src/main/ets/IronsideHostView.ets",
        "this.session.initializeNativeSession(|this.executeNativeOsCapabilityJson(|mountArkUiNode(|this.session.teardownNativeSession()",
    );
    check_order(
        "platform-shells/harmonyos/ironside/src/main/ets/IronsideHostRuntimeSupport.ets",
        "createIronsideAppWithFallback(|ironsideNative.registerOsCapabilityHandler(|ironsideNative.clearOsCapabilityHandler()|ironsideNative.destroy()",
    );
    check_order(
        "platform-shells/harmonyos/IronsidePage.ets",
        "this.createAppWithFallback();|this.registerOsCapabilityHandler();|this.syncColorScheme();|ironsideNative.clearOsCapabilityHandler();|ironsideNative.destroy();",
    );

    let domains = "secure_storage|permissions|biometrics|notifications|share_picker|deep_links|clipboard|device_state";
    for (rel, q) in [
        ("platform-shells/ios/IronsideOsCapabilities.swift", '"'),
        (
            "platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/IronsideOsCapabilities.kt",
            '"',
        ),
        (
            "platform-shells/harmonyos/ironside/src/main/ets/IronsideOsCapabilities.ets",
            '\'',
        ),
    ] {
        let src = read(rel);
        for d in domains.split('|') {
            assert!(
                src.contains(&format!("{q}{d}{q}")),
                "{rel} missing domain {d}"
            );
        }
    }

    check_syms(
        &read("platform-shells/android/jni/ironside_jni.c"),
        "Android JNI",
        "Java_ai_yundu_ironside_IronsideActivity_nativeRegisterOsCapabilityHandler|Java_ai_yundu_ironside_IronsideActivity_nativeClearOsCapabilityHandler|ironside_app_set_os_capability_handler|executeNativeOsCapabilityJson|ExceptionClear",
    );
    let napi = format!(
        "{}\n{}",
        read("platform-shells/harmonyos/napi/ironside_napi.c"),
        read("platform-shells/harmonyos/napi/ironside_napi_os_cap.c"),
    );
    check_syms(
        &napi,
        "HarmonyOS N-API",
        "\"registerOsCapabilityHandler\"|\"clearOsCapabilityHandler\"|ironside_app_set_os_capability_handler|napi_call_function|napi_create_threadsafe_function|napi_call_threadsafe_function",
    );
    check_syms(
        &read("platform-shells/harmonyos/ironside/src/main/cpp/types/libironside_napi/index.d.ts"),
        "HarmonyOS d.ts",
        "registerOsCapabilityHandler|clearOsCapabilityHandler",
    );
}

// ============================================================================
// Section B: Isolated Kernel Protocol Memory Double (Opt-In Headless Only)
// ============================================================================

#[test]
fn kernel_protocol_memory_double_opt_in_is_isolated_from_production_cffi_host() {
    let h = IronsideAppHandle::from_controller(AppController::with_memory_os_capabilities());
    let put = j(r#"{"service":"test.svc","account":"k","secret_utf8":"mem-val"}"#);
    assert_eq!(human(h, CAP_SECURE_STORAGE_WRITE, put).0, 0);
    let (rc, res) = human(
        h,
        CAP_SECURE_STORAGE_READ,
        j(r#"{"service":"test.svc","account":"k"}"#),
    );
    assert_eq!(
        (rc, res["output"]["secret_utf8"].as_str()),
        (0, Some("mem-val"))
    );
    destroy(h);
}
