use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::package::{
    PackageArgs, PackageCommand, execute_package, parse_package_args, workspace_root,
};

static MOBILE_TEST_SEQ: AtomicU64 = AtomicU64::new(1);

fn temp_dir(label: &str) -> PathBuf {
    let seq = MOBILE_TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "ironside-xtask-mobile-{label}-{}-{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn mobile_args(target: &str, name: &str, out: &Path, extra: &[&str]) -> PackageArgs {
    let mut raw = vec![
        target.to_string(),
        "--name".to_string(),
        name.to_string(),
        "--bin".to_string(),
        "ironside-ui".to_string(),
        "--version".to_string(),
        "0.6.0".to_string(),
        "--out".to_string(),
        out.to_string_lossy().into_owned(),
    ];
    raw.extend(extra.iter().map(|s| (*s).to_string()));
    match parse_package_args(&raw).expect("valid mobile args") {
        PackageCommand::Run(cfg) => cfg,
        PackageCommand::Help => panic!("expected Run"),
    }
}

fn expected_zero_debug_residue(candidates: &[PathBuf]) -> &'static str {
    if candidates.iter().any(|p| p.is_file()) {
        "\"zero_debug_residue\": \"verified\""
    } else {
        "\"zero_debug_residue\": \"pending_binary_build\""
    }
}

#[test]
fn stages_mobile_targets_with_unified_scripts_and_structured_manifests() {
    let root = workspace_root().expect("workspace root");
    let out = temp_dir("all");

    let ios_report = execute_package(
        &root,
        &mobile_args("ios-xcframework", "IronsideApp", &out, &[]),
    )
    .expect("stage ios");
    for rel in [
        "include/IronsideBridge.h",
        "include/module.modulemap",
        "Package.swift",
        "BUILD_STEPS.txt",
        "verify-and-build.sh",
    ] {
        assert!(ios_report.output_path.join(rel).is_file(), "missing {rel}");
    }
    let modulemap =
        fs::read_to_string(ios_report.output_path.join("include/module.modulemap")).unwrap();
    assert!(modulemap.contains("module CIronsideBridge"));
    let pkg_swift = fs::read_to_string(ios_report.output_path.join("Package.swift")).unwrap();
    assert!(pkg_swift.contains(".iOS(.v16)"));
    let ios_json =
        fs::read_to_string(ios_report.output_path.join("artifact-manifest.json")).unwrap();
    for expected in [
        "platform-shells/scripts/build-ios.sh",
        "\"script_present\": true",
        "IronsideCore.xcframework",
        "--no-default-features",
        "\"zero_web_dom_artifacts\": \"enforced\"",
    ] {
        assert!(
            ios_json.contains(expected),
            "iOS manifest missing {expected}"
        );
    }
    let ios_expected_residue = expected_zero_debug_residue(&[
        root.join("target/aarch64-apple-ios/release/libironside_ui.a"),
        root.join("target/aarch64-apple-ios-sim/release/libironside_ui.a"),
    ]);
    assert!(
        ios_json.contains(ios_expected_residue),
        "iOS manifest missing {ios_expected_residue}"
    );

    let android_args = mobile_args(
        "android-aar",
        "IronsideApp",
        &out,
        &[
            "--bundle-id",
            "ai.yundu.ironsideapp",
            "--scheme",
            "ironside",
        ],
    );
    let android_report = execute_package(&root, &android_args).expect("stage android");
    for rel in [
        "src/main/cpp/include/IronsideBridge.h",
        "src/main/cpp/ironside_jni_internal.h",
        "src/main/cpp/ironside_jni.c",
        "src/main/cpp/ironside_control_jni_gen.c",
        "src/main/cpp/CMakeLists.txt",
        "src/main/java/ai/yundu/ironside/IronsideActivity.kt",
        "src/main/java/ai/yundu/ironside/IronsideAccessibilityProvider.kt",
        "verify-and-build.sh",
    ] {
        assert!(
            android_report.output_path.join(rel).is_file(),
            "missing {rel}"
        );
    }
    let android_cmake = fs::read_to_string(
        android_report
            .output_path
            .join("src/main/cpp/CMakeLists.txt"),
    )
    .unwrap();
    assert!(android_cmake.contains("ironside_jni.c"));
    assert!(android_cmake.contains("ironside_control_jni_gen.c"));
    assert!(android_cmake.contains("\"${CMAKE_CURRENT_SOURCE_DIR}\""));
    assert!(android_cmake.contains("${CMAKE_CURRENT_SOURCE_DIR}/include"));
    assert!(
        android_cmake
            .contains("${CMAKE_CURRENT_SOURCE_DIR}/../../../jni/${ANDROID_ABI}/libironside_ui.so")
    );
    assert!(android_cmake.contains("IMPORTED_NO_SONAME TRUE"));
    assert!(android_report.output_path.join("jni/arm64-v8a").is_dir());
    let manifest = fs::read_to_string(android_report.output_path.join("AndroidManifest.xml"))
        .expect("read AndroidManifest.xml");
    assert!(manifest.contains("package=\"ai.yundu.ironsideapp\""));
    assert!(manifest.contains("android:scheme=\"ironside\""));
    let android_json =
        fs::read_to_string(android_report.output_path.join("artifact-manifest.json")).unwrap();
    let android_expected_residue = expected_zero_debug_residue(&[
        root.join("target/aarch64-linux-android/release/libironside_ui.so"),
        root.join("target/x86_64-linux-android/release/libironside_ui.so"),
    ]);
    for expected in [
        "platform-shells/scripts/build-android.sh",
        "src/main/cpp/ironside_jni_internal.h",
        "src/main/cpp/ironside_control_jni_gen.c",
        ".aar",
        ".apk",
        "arm64-v8a",
        android_expected_residue,
    ] {
        assert!(
            android_json.contains(expected),
            "Android manifest missing {expected}"
        );
    }

    let ohos_report = execute_package(
        &root,
        &mobile_args("harmonyos-har", "IronsideApp", &out, &[]),
    )
    .expect("stage harmonyos");
    for rel in [
        "src/main/cpp/include/IronsideBridge.h",
        "src/main/cpp/ironside_napi_internal.h",
        "src/main/cpp/ironside_napi.c",
        "src/main/cpp/ironside_control_napi_gen.c",
        "src/main/cpp/CMakeLists.txt",
        "oh-package.json5",
        "verify-and-build.sh",
    ] {
        assert!(ohos_report.output_path.join(rel).is_file(), "missing {rel}");
    }
    let ohos_cmake =
        fs::read_to_string(ohos_report.output_path.join("src/main/cpp/CMakeLists.txt")).unwrap();
    assert!(ohos_cmake.contains("ironside_napi.c"));
    assert!(ohos_cmake.contains("ironside_control_napi_gen.c"));
    assert!(ohos_cmake.contains("\"${CMAKE_CURRENT_SOURCE_DIR}\""));
    assert!(ohos_cmake.contains("${CMAKE_CURRENT_SOURCE_DIR}/include"));
    assert!(
        ohos_cmake
            .contains("${CMAKE_CURRENT_SOURCE_DIR}/../../../libs/${OHOS_ARCH}/libironside_ui.so")
    );
    assert!(ohos_report.output_path.join("libs/arm64-v8a").is_dir());
    let ohos_json =
        fs::read_to_string(ohos_report.output_path.join("artifact-manifest.json")).unwrap();
    let ohos_expected_residue = expected_zero_debug_residue(&[
        root.join("target/aarch64-unknown-linux-ohos/release/libironside_ui.so")
    ]);
    for expected in [
        "hvigorw",
        "src/main/cpp/ironside_napi_internal.h",
        "src/main/cpp/ironside_control_napi_gen.c",
        ".har",
        ".hap",
        "build-profile.json5",
        ohos_expected_residue,
    ] {
        assert!(
            ohos_json.contains(expected),
            "HarmonyOS manifest missing {expected}"
        );
    }

    // Pre-staging a clean native binary switches zero_debug_residue to "verified", while dirty fails.
    let verified_out = temp_dir("verified-bin");
    let abi_dir = verified_out.join("VerifiedApp-android-aar/jni/arm64-v8a");
    fs::create_dir_all(&abi_dir).unwrap();
    fs::write(abi_dir.join("libironside_ui.so"), b"\x7fELF clean release").unwrap();
    let verified_report = execute_package(
        &root,
        &mobile_args("android-aar", "VerifiedApp", &verified_out, &[]),
    )
    .expect("clean binary passes");
    let verified_json =
        fs::read_to_string(verified_report.output_path.join("artifact-manifest.json")).unwrap();
    assert!(verified_json.contains("\"zero_debug_residue\": \"verified\""));

    fs::write(abi_dir.join("libironside_ui.so"), b"\x7fELF IRONSIDE_DEBUG").unwrap();
    assert!(
        execute_package(
            &root,
            &mobile_args("android-aar", "VerifiedApp", &verified_out, &[]),
        )
        .is_err(),
        "dirty mobile binary must be rejected"
    );

    let dry_out = temp_dir("dry");
    let dry_target = dry_out.join("nested-never-created");
    let dry_args = mobile_args("ios-xcframework", "DryApp", &dry_target, &["--dry-run"]);
    let dry_report = execute_package(&root, &dry_args).expect("dry run ios");
    assert!(dry_report.dry_run);
    assert!(!dry_target.exists(), "dry-run must not write to disk");
    assert!(!dry_report.sdk_checks.is_empty());

    let _ = fs::remove_dir_all(&out);
    let _ = fs::remove_dir_all(&verified_out);
    let _ = fs::remove_dir_all(&dry_out);
}

#[test]
fn package_pipeline_blocks_injected_preview_residue_in_staged_outputs() {
    let root = workspace_root().expect("workspace root");

    let ios_out = temp_dir("preview-poison-ios");
    let poisoned_plist = ios_out.join("PoisonApp-ios-xcframework/Info.plist");
    fs::create_dir_all(poisoned_plist.parent().unwrap()).unwrap();
    fs::write(
        &poisoned_plist,
        "<plist><dict><key>NSLocalNetworkUsageDescription</key><string>LAN preview</string></dict></plist>",
    )
    .unwrap();
    let err = execute_package(
        &root,
        &mobile_args("ios-xcframework", "PoisonApp", &ios_out, &[]),
    )
    .expect_err("iOS package must reject NSLocalNetworkUsageDescription residue");
    assert!(err.contains("NSLocalNetworkUsageDescription"));

    let android_out = temp_dir("preview-poison-android");
    let poisoned_host = android_out.join("PoisonApp-android-aar/IronsidePreviewHost.kt");
    fs::create_dir_all(poisoned_host.parent().unwrap()).unwrap();
    fs::write(&poisoned_host, "class IronsidePreviewHost").unwrap();
    let err = execute_package(
        &root,
        &mobile_args("android-aar", "PoisonApp", &android_out, &[]),
    )
    .expect_err("Android package must reject IronsidePreviewHost residue");
    assert!(err.contains("IronsidePreviewHost"));

    let _ = fs::remove_dir_all(&ios_out);
    let _ = fs::remove_dir_all(&android_out);
}
