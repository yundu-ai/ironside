//! macOS `.app` bundle, icon, privacy Info.plist, Universal Binary (`lipo`),
//! `codesign` / `notarytool` signing, and `.dmg` packaging generator (`macos-app`).

use std::fs;
use std::path::Path;

use crate::release::residue::verify_binary_no_debug_residue;

use super::icon::stage_macos_icns;
use super::{
    PackageArgs, PackageReport, PackageTarget, probe_command_args, probe_command_exists,
    probe_in_path, run_checked_command, set_executable_mode, stage_release_binary,
    write_exec_script, write_text_file, xml_escape,
};

/// Generates a macOS `<AppName>.app` bundle with icon, privacy usage descriptions,
/// URL Scheme registration, and an executable Universal Binary + signing + `.dmg` script.
pub(crate) fn stage_macos_app(
    root: &Path,
    out_dir: &Path,
    args: &PackageArgs,
) -> Result<PackageReport, String> {
    let app_bundle = out_dir.join(format!("{}.app", args.name));
    let contents = app_bundle.join("Contents");
    let macos_dir = contents.join("MacOS");
    let resources_dir = contents.join("Resources");
    let plist_path = contents.join("Info.plist");
    let icon_path = resources_dir.join("AppIcon.icns");
    let script_path = out_dir.join("package-macos.sh");
    let dmg_path = out_dir.join(format!("{}-{}.dmg", args.name, args.version));

    let plist_xml = render_macos_info_plist(args);
    let script_body = render_macos_package_script(root, out_dir, &app_bundle, &dmg_path, args);

    let mut generated = vec![macos_dir.clone(), resources_dir.clone()];
    if !args.dry_run {
        fs::create_dir_all(&macos_dir)
            .map_err(|e| format!("创建 `{}` 失败: {e}", macos_dir.display()))?;
        fs::create_dir_all(&resources_dir)
            .map_err(|e| format!("创建 `{}` 失败: {e}", resources_dir.display()))?;
    }

    write_text_file(&plist_path, &plist_xml, args.dry_run, &mut generated)?;
    stage_macos_icns(args.icon.as_deref(), &icon_path, args.dry_run)?;
    generated.push(icon_path);
    write_exec_script(&script_path, &script_body, args.dry_run, &mut generated)?;

    let (has_codesign, codesign_detail) = probe_in_path("codesign");
    let (has_lipo, lipo_detail) = probe_in_path("lipo");
    let (has_hdiutil, hdiutil_detail) = probe_command_exists("hdiutil", "help");
    let (has_notarytool, notary_detail) = probe_command_args("xcrun", &["notarytool", "--version"]);

    let staged_bin = macos_dir.join(&args.bin);
    if !args.dry_run {
        stage_macos_binary(root, &staged_bin, &args.bin, has_lipo, &mut generated)?;
    }

    if args.bundle && !args.dry_run {
        if !has_codesign || !has_hdiutil {
            return Err(format!(
                "macOS `--bundle` 需要本机就绪 `codesign` ({codesign_detail}) 与 `hdiutil` ({hdiutil_detail})"
            ));
        }
        let script_str = script_path
            .to_str()
            .ok_or_else(|| format!("脚本路径包含非 UTF-8 字符: {}", script_path.display()))?;
        run_checked_command("sh", &[script_str], Some(out_dir))?;
        if dmg_path.is_file() {
            generated.push(dmg_path.clone());
        }
    }

    let sdk_checks = vec![
        ("codesign".to_string(), has_codesign, codesign_detail),
        ("lipo".to_string(), has_lipo, lipo_detail),
        ("hdiutil".to_string(), has_hdiutil, hdiutil_detail),
        ("notarytool".to_string(), has_notarytool, notary_detail),
    ];

    let next_steps = vec![
        format!(
            "cargo build --release --target aarch64-apple-darwin --bin {} && cargo build --release --target x86_64-apple-darwin --bin {}",
            args.bin, args.bin
        ),
        format!(
            "APPLE_SIGN_IDENTITY=\"Developer ID Application: ...\" APPLE_NOTARY_PROFILE=\"AC_PASSWORD\" sh \"{}\"",
            script_path.display()
        ),
        format!(
            "或直接传入 `--bundle` 自动执行签名与 DMG 镜像封装（输出 `{}`）",
            dmg_path.display()
        ),
    ];

    Ok(PackageReport {
        target: PackageTarget::MacosApp,
        output_path: app_bundle,
        extra_audit_paths: vec![out_dir.to_path_buf()],
        generated_files: generated,
        sdk_checks,
        next_steps,
        dry_run: args.dry_run,
    })
}

fn stage_macos_binary(
    root: &Path,
    staged_bin: &Path,
    bin_name: &str,
    has_lipo: bool,
    generated: &mut Vec<std::path::PathBuf>,
) -> Result<(), String> {
    let arm64 = root
        .join("target")
        .join("aarch64-apple-darwin")
        .join("release")
        .join(bin_name);
    let x86_64 = root
        .join("target")
        .join("x86_64-apple-darwin")
        .join("release")
        .join(bin_name);

    if has_lipo && arm64.is_file() && x86_64.is_file() {
        let arm_s = arm64
            .to_str()
            .ok_or_else(|| format!("无效路径: {}", arm64.display()))?;
        let x86_s = x86_64
            .to_str()
            .ok_or_else(|| format!("无效路径: {}", x86_64.display()))?;
        let dst_s = staged_bin
            .to_str()
            .ok_or_else(|| format!("无效路径: {}", staged_bin.display()))?;
        run_checked_command("lipo", &["-create", arm_s, x86_s, "-output", dst_s], None)?;
        set_executable_mode(staged_bin)?;
        verify_binary_no_debug_residue(staged_bin)?;
        generated.push(staged_bin.to_path_buf());
        return Ok(());
    }

    let release_bin = root.join("target").join("release").join(bin_name);
    stage_release_binary(&release_bin, staged_bin, true, generated)?;
    Ok(())
}

pub(crate) fn render_macos_info_plist(args: &PackageArgs) -> String {
    let name = xml_escape(&args.name);
    let bin = xml_escape(&args.bin);
    let bundle_id = xml_escape(&args.bundle_id);
    let version = xml_escape(&args.version);

    let url_types = match &args.scheme {
        Some(scheme) => {
            let esc = xml_escape(scheme);
            format!(
                "\t<key>CFBundleURLTypes</key>\n\
                 \t<array>\n\
                 \t\t<dict>\n\
                 \t\t\t<key>CFBundleURLName</key>\n\
                 \t\t\t<string>{bundle_id}</string>\n\
                 \t\t\t<key>CFBundleURLSchemes</key>\n\
                 \t\t\t<array>\n\
                 \t\t\t\t<string>{esc}</string>\n\
                 \t\t\t</array>\n\
                 \t\t</dict>\n\
                 \t</array>\n"
            )
        }
        None => String::new(),
    };

    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!DOCTYPE plist PUBLIC \"-//Apple//DTD PLIST 1.0//EN\" \
         \"http://www.apple.com/DTDs/PropertyList-1.0.dtd\">\n\
         <plist version=\"1.0\">\n\
         <dict>\n\
         \t<key>CFBundleName</key>\n\
         \t<string>{name}</string>\n\
         \t<key>CFBundleDisplayName</key>\n\
         \t<string>{name}</string>\n\
         \t<key>CFBundleExecutable</key>\n\
         \t<string>{bin}</string>\n\
         \t<key>CFBundleIdentifier</key>\n\
         \t<string>{bundle_id}</string>\n\
         \t<key>CFBundleInfoDictionaryVersion</key>\n\
         \t<string>6.0</string>\n\
         \t<key>CFBundleShortVersionString</key>\n\
         \t<string>{version}</string>\n\
         \t<key>CFBundleVersion</key>\n\
         \t<string>{version}</string>\n\
         \t<key>CFBundlePackageType</key>\n\
         \t<string>APPL</string>\n\
         \t<key>CFBundleIconFile</key>\n\
         \t<string>AppIcon</string>\n\
         \t<key>LSMinimumSystemVersion</key>\n\
         \t<string>12.0</string>\n\
         \t<key>NSPrincipalClass</key>\n\
         \t<string>NSApplication</string>\n\
         \t<key>NSHighResolutionCapable</key>\n\
         \t<true/>\n\
         \t<key>NSSupportsAutomaticGraphicsSwitching</key>\n\
         \t<true/>\n\
         \t<key>NSDesktopFolderUsageDescription</key>\n\
         \t<string>{name} requests access to your Desktop folder to open and save user-selected files.</string>\n\
         \t<key>NSDocumentsFolderUsageDescription</key>\n\
         \t<string>{name} requests access to your Documents folder to open and save user-selected files.</string>\n\
         \t<key>NSDownloadsFolderUsageDescription</key>\n\
         \t<string>{name} requests access to your Downloads folder to open and save user-selected files.</string>\n\
         \t<key>NSAppleEventsUsageDescription</key>\n\
         \t<string>{name} uses system events to coordinate native desktop integrations.</string>\n\
         {url_types}\
         </dict>\n\
         </plist>\n"
    )
}

pub(crate) fn render_macos_package_script(
    root: &Path,
    out_dir: &Path,
    app_bundle: &Path,
    dmg_path: &Path,
    args: &PackageArgs,
) -> String {
    let arm64 = root
        .join("target/aarch64-apple-darwin/release")
        .join(&args.bin);
    let x86_64 = root
        .join("target/x86_64-apple-darwin/release")
        .join(&args.bin);
    let single = root.join("target/release").join(&args.bin);

    format!(
        "#!/bin/sh\n\
         set -eu\n\n\
         APP_BUNDLE=\"${{APP_BUNDLE:-{app_bundle}}}\"\n\
         OUT_DIR=\"${{OUT_DIR:-{out_dir}}}\"\n\
         BIN_NAME=\"{bin}\"\n\
         APP_NAME=\"{name}\"\n\
         ARM64_BIN=\"${{ARM64_BIN:-{arm64}}}\"\n\
         X86_64_BIN=\"${{X86_64_BIN:-{x86_64}}}\"\n\
         SINGLE_BIN=\"${{SINGLE_BIN:-{single}}}\"\n\
         DMG_OUTPUT=\"${{DMG_OUTPUT:-{dmg}}}\"\n\
         APPLE_SIGN_IDENTITY=\"${{APPLE_SIGN_IDENTITY:--}}\"\n\
         APPLE_ENTITLEMENTS=\"${{APPLE_ENTITLEMENTS:-}}\"\n\
         APPLE_NOTARY_PROFILE=\"${{APPLE_NOTARY_PROFILE:-}}\"\n\n\
         TARGET_BIN=\"$APP_BUNDLE/Contents/MacOS/$BIN_NAME\"\n\
         if [ -f \"$ARM64_BIN\" ] && [ -f \"$X86_64_BIN\" ] && command -v lipo >/dev/null 2>&1; then\n\
         \x20 echo \"==> Merging Universal Binary with lipo...\"\n\
         \x20 lipo -create \"$ARM64_BIN\" \"$X86_64_BIN\" -output \"$TARGET_BIN\"\n\
         \x20 chmod +x \"$TARGET_BIN\"\n\
         elif [ -f \"$SINGLE_BIN\" ]; then\n\
         \x20 echo \"==> Staging release binary into .app bundle...\"\n\
         \x20 cp \"$SINGLE_BIN\" \"$TARGET_BIN\"\n\
         \x20 chmod +x \"$TARGET_BIN\"\n\
         fi\n\n\
         if [ ! -f \"$TARGET_BIN\" ]; then\n\
         \x20 echo \"[ERROR] Missing executable: $TARGET_BIN\" >&2\n\
         \x20 echo \"        Run: cargo build --release --bin $BIN_NAME\" >&2\n\
         \x20 exit 1\n\
         fi\n\n\
         echo \"==> Signing $APP_BUNDLE (identity: $APPLE_SIGN_IDENTITY)...\"\n\
         if [ \"$APPLE_SIGN_IDENTITY\" = \"-\" ]; then\n\
         \x20 codesign --force --deep --sign - \"$APP_BUNDLE\"\n\
         elif [ -n \"$APPLE_ENTITLEMENTS\" ]; then\n\
         \x20 codesign --force --deep --options runtime --timestamp --entitlements \"$APPLE_ENTITLEMENTS\" --sign \"$APPLE_SIGN_IDENTITY\" \"$APP_BUNDLE\"\n\
         else\n\
         \x20 codesign --force --deep --options runtime --timestamp --sign \"$APPLE_SIGN_IDENTITY\" \"$APP_BUNDLE\"\n\
         fi\n\
         codesign --verify --deep --strict \"$APP_BUNDLE\"\n\n\
         echo \"==> Building DMG image: $DMG_OUTPUT\"\n\
         DMG_STAGE=\"$(mktemp -d \"$OUT_DIR/.dmg-stage.XXXXXX\")\"\n\
         trap 'rm -rf \"$DMG_STAGE\"' EXIT\n\
         cp -R \"$APP_BUNDLE\" \"$DMG_STAGE/\"\n\
         ln -s /Applications \"$DMG_STAGE/Applications\"\n\
         hdiutil create -volname \"$APP_NAME\" -srcfolder \"$DMG_STAGE\" -ov -format UDZO \"$DMG_OUTPUT\"\n\n\
         if [ \"$APPLE_SIGN_IDENTITY\" != \"-\" ]; then\n\
         \x20 codesign --force --timestamp --sign \"$APPLE_SIGN_IDENTITY\" \"$DMG_OUTPUT\"\n\
         fi\n\n\
         if [ -n \"$APPLE_NOTARY_PROFILE\" ]; then\n\
         \x20 echo \"==> Submitting DMG to Apple notarization service (notarytool)...\"\n\
         \x20 xcrun notarytool submit \"$DMG_OUTPUT\" --keychain-profile \"$APPLE_NOTARY_PROFILE\" --wait\n\
         \x20 xcrun stapler staple \"$DMG_OUTPUT\"\n\
         \x20 xcrun stapler staple \"$APP_BUNDLE\"\n\
         fi\n\n\
         echo \"==> macOS packaging complete: $DMG_OUTPUT\"\n",
        app_bundle = app_bundle.display(),
        out_dir = out_dir.display(),
        bin = args.bin,
        name = args.name,
        arm64 = arm64.display(),
        x86_64 = x86_64.display(),
        single = single.display(),
        dmg = dmg_path.display(),
    )
}
