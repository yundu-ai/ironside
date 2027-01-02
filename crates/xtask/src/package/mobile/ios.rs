//! iOS XCFramework packaging staging aligned with `platform-shells/scripts/build-ios.sh`.

use std::path::Path;

use crate::package::manifest::{ArtifactManifestSpec, render_artifact_manifest_json};
use crate::package::{
    PackageArgs, PackageReport, PackageTarget, probe_command_exists, run_checked_command,
    write_exec_script, write_text_file,
};

use super::{
    audit_prebuilt_mobile_binaries, copy_if_present, format_build_steps, probe_script,
    relative_staged_list,
};

/// Stages an iOS XCFramework directory aligned with `platform-shells/scripts/build-ios.sh`
/// and writes structured `artifact-manifest.json` + executable `verify-and-build.sh`.
pub(crate) fn stage_ios_xcframework(
    root: &Path,
    out_dir: &Path,
    args: &PackageArgs,
) -> Result<PackageReport, String> {
    let stage = out_dir.join(format!("{}-ios-xcframework", args.name));
    let shells_ios = root.join("platform-shells/ios");
    let mut generated = Vec::new();

    copy_if_present(
        &shells_ios.join("IronsideBridge.h"),
        &stage.join("include/IronsideBridge.h"),
        args.dry_run,
        &mut generated,
    )?;
    copy_if_present(
        &shells_ios.join("IronsideViewController.swift"),
        &stage.join("swift/IronsideViewController.swift"),
        args.dry_run,
        &mut generated,
    )?;
    let a11y_swift = shells_ios.join("IronsideAccessibility.swift");
    if a11y_swift.is_file() {
        copy_if_present(
            &a11y_swift,
            &stage.join("swift/IronsideAccessibility.swift"),
            args.dry_run,
            &mut generated,
        )?;
    }

    let modulemap = "module CIronsideBridge {\n    header \"IronsideBridge.h\"\n    export *\n}\n";
    write_text_file(
        &stage.join("include/module.modulemap"),
        modulemap,
        args.dry_run,
        &mut generated,
    )?;

    let package_swift = format!(
        "// swift-tools-version: 5.9\n\
         import PackageDescription\n\n\
         let package = Package(\n\
         \x20   name: \"{name}\",\n\
         \x20   platforms: [.iOS(.v16)],\n\
         \x20   products: [\n\
         \x20       .library(name: \"{name}\", targets: [\"{name}Core\"]),\n\
         \x20   ],\n\
         \x20   targets: [\n\
         \x20       .binaryTarget(\n\
         \x20           name: \"{name}Core\",\n\
         \x20           path: \"{name}.xcframework\"\n\
         \x20       ),\n\
         \x20   ]\n\
         )\n",
        name = args.name,
    );
    write_text_file(
        &stage.join("Package.swift"),
        &package_swift,
        args.dry_run,
        &mut generated,
    )?;

    let (has_xcodebuild, xcode_detail) = probe_command_exists("xcodebuild", "-version");
    let (has_xcrun, xcrun_detail) = probe_command_exists("xcrun", "--version");
    let (has_build_script, script_detail) =
        probe_script(root, "platform-shells/scripts/build-ios.sh");
    let prebuilt_xcfw = root.join("platform-shells/ios/build/IronsideCore.xcframework/Info.plist");
    let sdk_checks = vec![
        ("xcodebuild".to_string(), has_xcodebuild, xcode_detail),
        ("xcrun".to_string(), has_xcrun, xcrun_detail),
        ("build-ios.sh".to_string(), has_build_script, script_detail),
        (
            "IronsideCore.xcframework".to_string(),
            prebuilt_xcfw.is_file(),
            if prebuilt_xcfw.is_file() {
                "prebuilt Info.plist verified".to_string()
            } else {
                "not built yet (run build-ios.sh)".to_string()
            },
        ),
    ];

    let lib_name = format!("lib{}.a", args.bin.replace('-', "_"));
    let next_steps = vec![
        "bash platform-shells/scripts/check-mobile-env.sh --skip-cargo".to_string(),
        "bash platform-shells/scripts/build-ios.sh --all --release".to_string(),
        format!(
            "xcodebuild -create-xcframework \
             -library target/aarch64-apple-ios/release/{lib_name} -headers \"{inc}\" \
             -library target/aarch64-apple-ios-sim/release/{lib_name} -headers \"{inc}\" \
             -output \"{out}/{name}.xcframework\"",
            inc = stage.join("include").display(),
            out = stage.display(),
            name = args.name,
        ),
    ];

    let verify_script = format!(
        "#!/bin/sh\n\
         set -eu\n\
         ROOT_DIR=\"${{ROOT_DIR:-{root}}}\"\n\
         MODE=\"${{IOS_BUILD_MODE:---all}}\"\n\
         if [ -f \"$ROOT_DIR/platform-shells/scripts/check-mobile-env.sh\" ]; then\n\
         \x20 bash \"$ROOT_DIR/platform-shells/scripts/check-mobile-env.sh\" --skip-cargo\n\
         fi\n\
         bash \"$ROOT_DIR/platform-shells/scripts/build-ios.sh\" \"$MODE\" --release\n\
         test -f \"$ROOT_DIR/platform-shells/ios/build/IronsideCore.xcframework/Info.plist\"\n",
        root = root.display(),
    );
    write_exec_script(
        &stage.join("verify-and-build.sh"),
        &verify_script,
        args.dry_run,
        &mut generated,
    )?;

    let binary_candidates = [
        root.join("target/aarch64-apple-ios/release")
            .join(&lib_name),
        root.join("target/aarch64-apple-ios-sim/release")
            .join(&lib_name),
        stage
            .join(format!("{}.xcframework/ios-arm64", args.name))
            .join(&lib_name),
        stage
            .join(format!("{}.xcframework/ios-arm64-simulator", args.name))
            .join(&lib_name),
    ];
    let debug_residue_status = audit_prebuilt_mobile_binaries(&binary_candidates, args.dry_run)?;

    let expected_artifacts = vec![
        "platform-shells/ios/build/IronsideCore.xcframework".to_string(),
        format!("{}.xcframework", args.name),
        "Package.swift".to_string(),
        "include/IronsideBridge.h".to_string(),
        "include/module.modulemap".to_string(),
    ];
    let staged_rel = relative_staged_list(&stage, &generated);
    let manifest_json = render_artifact_manifest_json(&ArtifactManifestSpec {
        target: "ios-xcframework",
        args,
        build_script: "platform-shells/scripts/build-ios.sh",
        script_present: has_build_script,
        env_check_script: "platform-shells/scripts/check-mobile-env.sh",
        cargo_targets: &["aarch64-apple-ios", "aarch64-apple-ios-sim"],
        expected_artifacts: &expected_artifacts,
        contract_files: &[
            "include/IronsideBridge.h",
            "include/module.modulemap",
            "swift/IronsideViewController.swift",
            "Package.swift",
        ],
        sdk_checks: &sdk_checks,
        staged_files: &staged_rel,
        debug_residue_status,
    });
    write_text_file(
        &stage.join("artifact-manifest.json"),
        &manifest_json,
        args.dry_run,
        &mut generated,
    )?;

    let steps_txt = format_build_steps("ios-xcframework", args, &sdk_checks, &next_steps);
    write_text_file(
        &stage.join("BUILD_STEPS.txt"),
        &steps_txt,
        args.dry_run,
        &mut generated,
    )?;

    if args.bundle && !args.dry_run {
        if !has_xcodebuild || !has_build_script {
            return Err(
                "iOS `--bundle` 需要完整版 Xcode (`xcodebuild`) 与 `platform-shells/scripts/build-ios.sh`"
                    .to_string(),
            );
        }
        run_checked_command(
            "bash",
            &["platform-shells/scripts/build-ios.sh", "--all", "--release"],
            Some(root),
        )?;
    }

    Ok(PackageReport {
        target: PackageTarget::IosXcframework,
        output_path: stage,
        extra_audit_paths: Vec::new(),
        generated_files: generated,
        sdk_checks,
        next_steps,
        dry_run: args.dry_run,
    })
}
