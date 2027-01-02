//! Android AAR/APK packaging staging aligned with `platform-shells/scripts/build-android.sh`.

use std::fs;
use std::path::Path;

use crate::package::manifest::{ArtifactManifestSpec, render_artifact_manifest_json};
use crate::package::{
    PackageArgs, PackageReport, PackageTarget, probe_command_exists, probe_in_path,
    run_checked_command, write_exec_script, write_text_file, xml_escape,
};

use super::{
    audit_prebuilt_mobile_binaries, copy_if_present, format_build_steps, probe_env_dir,
    probe_script, relative_staged_list,
};

/// Stages an Android AAR/APK workflow aligned with `platform-shells/scripts/build-android.sh`
/// and writes structured `artifact-manifest.json` + executable `verify-and-build.sh`.
pub(crate) fn stage_android_aar(
    root: &Path,
    out_dir: &Path,
    args: &PackageArgs,
) -> Result<PackageReport, String> {
    let stage = out_dir.join(format!("{}-android-aar", args.name));
    let shells_ios = root.join("platform-shells/ios");
    let shells_android = root.join("platform-shells/android");
    let mut generated = Vec::new();

    let lib_so = format!("lib{}.so", args.bin.replace('-', "_"));
    copy_if_present(
        &shells_ios.join("IronsideBridge.h"),
        &stage.join("src/main/cpp/include/IronsideBridge.h"),
        args.dry_run,
        &mut generated,
    )?;
    copy_if_present(
        &shells_android.join("jni/ironside_jni.c"),
        &stage.join("src/main/cpp/ironside_jni.c"),
        args.dry_run,
        &mut generated,
    )?;
    copy_if_present(
        &shells_android.join("jni/ironside_jni_codec_input.c"),
        &stage.join("src/main/cpp/ironside_jni_codec_input.c"),
        args.dry_run,
        &mut generated,
    )?;
    copy_if_present(
        &shells_android.join("jni/surface_and_render.c"),
        &stage.join("src/main/cpp/surface_and_render.c"),
        args.dry_run,
        &mut generated,
    )?;
    copy_if_present(
        &shells_android.join("ironside-shell/src/main/cpp/ironside_jni_internal.h"),
        &stage.join("src/main/cpp/ironside_jni_internal.h"),
        args.dry_run,
        &mut generated,
    )?;
    copy_if_present(
        &shells_android.join("ironside-shell/src/main/cpp/ironside_control_jni_gen.c"),
        &stage.join("src/main/cpp/ironside_control_jni_gen.c"),
        args.dry_run,
        &mut generated,
    )?;
    let cmake_lists = render_staged_android_cmake(&lib_so);
    write_text_file(
        &stage.join("src/main/cpp/CMakeLists.txt"),
        &cmake_lists,
        args.dry_run,
        &mut generated,
    )?;
    let shell_java = shells_android.join("ironside-shell/src/main/java/ai/yundu/ironside");
    for kt_name in [
        "IronsideActivity.kt",
        "IronsideActivityDelegates.kt",
        "IronsideSurfaceView.kt",
        "IronsideImeSyncController.kt",
        "IronsideAccessibilityProvider.kt",
        "accessibility/NodeHelpers.kt",
        "IronsideOsCapabilities.kt",
        "IronsideOsSecurityHandlers.kt",
        "IronsideOsPlatformHandlers.kt",
        "IronsideNativeIslandHost.kt",
        "IronsideNativeControlBinder.kt",
        "generated/IronsideControlPlane.kt",
    ] {
        let primary = shell_java.join(kt_name);
        let fallback = shells_android.join(kt_name);
        let src = if primary.is_file() { primary } else { fallback };
        if src.is_file() {
            copy_if_present(
                &src,
                &stage.join(format!("src/main/java/ai/yundu/ironside/{kt_name}")),
                args.dry_run,
                &mut generated,
            )?;
        }
    }

    let scheme_filter = match &args.scheme {
        Some(scheme) => {
            let esc = xml_escape(scheme);
            format!(
                "            <intent-filter>\n\
                 \x20               <action android:name=\"android.intent.action.VIEW\" />\n\
                 \x20               <category android:name=\"android.intent.category.DEFAULT\" />\n\
                 \x20               <category android:name=\"android.intent.category.BROWSABLE\" />\n\
                 \x20               <data android:scheme=\"{esc}\" />\n\
                 \x20           </intent-filter>\n"
            )
        }
        None => String::new(),
    };
    let manifest_xml = format!(
        "<?xml version=\"1.0\" encoding=\"utf-8\"?>\n\
         <manifest xmlns:android=\"http://schemas.android.com/apk/res/android\"\n\
         \x20   package=\"{bundle_id}\">\n\
         \x20   <application android:label=\"{name}\">\n\
         \x20       <activity android:name=\"ai.yundu.ironside.IronsideActivity\" android:exported=\"true\">\n\
         {scheme_filter}\
         \x20       </activity>\n\
         \x20   </application>\n\
         </manifest>\n",
        bundle_id = xml_escape(&args.bundle_id),
        name = xml_escape(&args.name),
    );
    write_text_file(
        &stage.join("AndroidManifest.xml"),
        &manifest_xml,
        args.dry_run,
        &mut generated,
    )?;

    let gradle = format!(
        "plugins {{\n\
         \x20   id(\"com.android.library\")\n\
         \x20   id(\"org.jetbrains.kotlin.android\")\n\
         }}\n\n\
         android {{\n\
         \x20   namespace = \"{bundle_id}\"\n\
         \x20   compileSdk = 35\n\
         \x20   defaultConfig {{\n\
         \x20       minSdk = 26\n\
         \x20       versionName = \"{version}\"\n\
         \x20       ndk {{ abiFilters += listOf(\"arm64-v8a\", \"x86_64\") }}\n\
         \x20   }}\n\
         \x20   sourceSets {{\n\
         \x20       getByName(\"main\") {{ jniLibs.srcDirs(\"jni\") }}\n\
         \x20   }}\n\
         \x20   externalNativeBuild {{\n\
         \x20       cmake {{ path = file(\"src/main/cpp/CMakeLists.txt\") }}\n\
         \x20   }}\n\
         }}\n",
        bundle_id = args.bundle_id,
        version = args.version,
    );
    write_text_file(
        &stage.join("build.gradle.kts"),
        &gradle,
        args.dry_run,
        &mut generated,
    )?;

    for abi in ["jni/arm64-v8a", "jni/x86_64"] {
        let dir = stage.join(abi);
        if !args.dry_run {
            fs::create_dir_all(&dir).map_err(|e| format!("创建 `{}` 失败: {e}", dir.display()))?;
        }
        generated.push(dir);
    }

    let (has_ndk, ndk_detail) = probe_env_dir("ANDROID_NDK_HOME");
    let (has_cargo_ndk, cargo_ndk_detail) = probe_command_exists("cargo-ndk", "--version");
    let (has_gradle, gradle_detail) = probe_in_path("gradle");
    let (has_build_script, script_detail) =
        probe_script(root, "platform-shells/scripts/build-android.sh");
    let sdk_checks = vec![
        ("ANDROID_NDK_HOME".to_string(), has_ndk, ndk_detail),
        ("cargo-ndk".to_string(), has_cargo_ndk, cargo_ndk_detail),
        ("gradle".to_string(), has_gradle, gradle_detail),
        (
            "build-android.sh".to_string(),
            has_build_script,
            script_detail,
        ),
    ];

    let next_steps = vec![
        "bash platform-shells/scripts/build-android.sh --release".to_string(),
        format!(
            "cargo ndk -t arm64-v8a -t x86_64 -o \"{}\" build -p {} --release --no-default-features --features bitmap --locked",
            stage.join("jni").display(),
            args.bin
        ),
        format!("cd \"{}\" && ./gradlew assembleRelease", stage.display()),
    ];

    let verify_script = format!(
        "#!/bin/sh\n\
         set -eu\n\
         ROOT_DIR=\"${{ROOT_DIR:-{root}}}\"\n\
         STAGE_DIR=\"${{STAGE_DIR:-{stage}}}\"\n\
         if [ -f \"$ROOT_DIR/platform-shells/scripts/build-android.sh\" ]; then\n\
         \x20 bash \"$ROOT_DIR/platform-shells/scripts/build-android.sh\" --release\n\
         else\n\
         \x20 cargo ndk -t arm64-v8a -t x86_64 -o \"$STAGE_DIR/jni\" build -p {bin} --release --no-default-features --features bitmap --locked\n\
         \x20 (cd \"$STAGE_DIR\" && ./gradlew assembleRelease)\n\
         fi\n",
        root = root.display(),
        stage = stage.display(),
        bin = args.bin,
    );
    write_exec_script(
        &stage.join("verify-and-build.sh"),
        &verify_script,
        args.dry_run,
        &mut generated,
    )?;

    let binary_candidates = [
        root.join("target/aarch64-linux-android/release")
            .join(&lib_so),
        root.join("target/x86_64-linux-android/release")
            .join(&lib_so),
        stage.join("jni/arm64-v8a").join(&lib_so),
        stage.join("jni/x86_64").join(&lib_so),
    ];
    let debug_residue_status = audit_prebuilt_mobile_binaries(&binary_candidates, args.dry_run)?;

    let expected_artifacts = vec![
        format!("{}-release.aar", args.name),
        format!("{}-release.apk", args.name),
        format!("jni/arm64-v8a/{lib_so}"),
        format!("jni/x86_64/{lib_so}"),
        "AndroidManifest.xml".to_string(),
        "build.gradle.kts".to_string(),
    ];
    let staged_rel = relative_staged_list(&stage, &generated);
    let manifest_json = render_artifact_manifest_json(&ArtifactManifestSpec {
        target: "android-aar",
        args,
        build_script: "platform-shells/scripts/build-android.sh",
        script_present: has_build_script,
        env_check_script: "platform-shells/scripts/check-mobile-env.sh",
        cargo_targets: &["aarch64-linux-android", "x86_64-linux-android"],
        expected_artifacts: &expected_artifacts,
        contract_files: &[
            "src/main/cpp/include/IronsideBridge.h",
            "src/main/cpp/ironside_jni_internal.h",
            "src/main/cpp/ironside_jni.c",
            "src/main/cpp/ironside_control_jni_gen.c",
            "src/main/cpp/CMakeLists.txt",
            "src/main/java/ai/yundu/ironside/IronsideActivity.kt",
            "AndroidManifest.xml",
            "build.gradle.kts",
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

    let steps_txt = format_build_steps("android-aar", args, &sdk_checks, &next_steps);
    write_text_file(
        &stage.join("BUILD_STEPS.txt"),
        &steps_txt,
        args.dry_run,
        &mut generated,
    )?;

    if args.bundle && !args.dry_run {
        if has_build_script {
            run_checked_command(
                "bash",
                &["platform-shells/scripts/build-android.sh", "--release"],
                Some(root),
            )?;
        } else if !has_ndk || !has_cargo_ndk {
            return Err(
                "Android `--bundle` 需要 `platform-shells/scripts/build-android.sh` 或本机就绪 `ANDROID_NDK_HOME` + `cargo-ndk`"
                    .to_string(),
            );
        } else {
            let script_s = stage
                .join("verify-and-build.sh")
                .to_string_lossy()
                .into_owned();
            run_checked_command("sh", &[&script_s], Some(&stage))?;
        }
    }

    Ok(PackageReport {
        target: PackageTarget::AndroidAar,
        output_path: stage,
        extra_audit_paths: Vec::new(),
        generated_files: generated,
        sdk_checks,
        next_steps,
        dry_run: args.dry_run,
    })
}

fn render_staged_android_cmake(lib_so: &str) -> String {
    format!(
        "cmake_minimum_required(VERSION 3.22.1)\n\
         project(ironside_jni LANGUAGES C)\n\n\
         set(CMAKE_C_STANDARD 11)\n\
         set(CMAKE_C_STANDARD_REQUIRED ON)\n\
         set(CMAKE_C_EXTENSIONS OFF)\n\n\
         set(IRONSIDE_UI_LIB\n\
         \x20   \"${{CMAKE_CURRENT_SOURCE_DIR}}/../../../jni/${{ANDROID_ABI}}/{lib_so}\"\n\
         \x20   CACHE FILEPATH \"Path to prebuilt {lib_so} for ANDROID_ABI\"\n\
         )\n\n\
         add_library(ironside_ui SHARED IMPORTED)\n\
         set_target_properties(\n\
         \x20   ironside_ui\n\
         \x20   PROPERTIES\n\
         \x20       IMPORTED_LOCATION \"${{IRONSIDE_UI_LIB}}\"\n\
         \x20       IMPORTED_NO_SONAME TRUE\n\
         )\n\n\
         add_library(\n\
         \x20   ironside_jni\n\
         \x20   SHARED\n\
         \x20       ironside_jni.c\n\
         \x20       ironside_jni_codec_input.c\n\
         \x20       surface_and_render.c\n\
         \x20       ironside_control_jni_gen.c\n\
         )\n\n\
         target_include_directories(\n\
         \x20   ironside_jni\n\
         \x20   PRIVATE\n\
         \x20       \"${{CMAKE_CURRENT_SOURCE_DIR}}\"\n\
         \x20       \"${{CMAKE_CURRENT_SOURCE_DIR}}/include\"\n\
         )\n\n\
         target_compile_options(\n\
         \x20   ironside_jni\n\
         \x20   PRIVATE -Wall -Wextra -Werror\n\
         )\n\n\
         find_library(ANDROID_LIB android REQUIRED)\n\
         find_library(LOG_LIB log REQUIRED)\n\n\
         target_link_libraries(\n\
         \x20   ironside_jni\n\
         \x20   PRIVATE\n\
         \x20       ironside_ui\n\
         \x20       ${{ANDROID_LIB}}\n\
         \x20       ${{LOG_LIB}}\n\
         )\n"
    )
}
