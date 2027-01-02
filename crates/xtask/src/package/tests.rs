use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::release::web_guard::verify_package_output_no_web_artifacts;

use super::{
    PackageArgs, PackageCommand, PackageTarget, execute_package,
    icon::{minimal_png_bytes, zlib_stored},
    parse_package_args, workspace_root,
};

static PKG_TEST_SEQ: AtomicU64 = AtomicU64::new(1);

fn unique_temp_dir(label: &str) -> PathBuf {
    let seq = PKG_TEST_SEQ.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "ironside-xtask-pkg-{label}-{}-{seq}",
        std::process::id()
    ));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn parse_raw(spec: &str) -> Result<PackageCommand, String> {
    let args: Vec<String> = spec.split_whitespace().map(str::to_string).collect();
    parse_package_args(&args)
}

fn pkg_args(
    target: &str,
    name: &str,
    bin: &str,
    version: &str,
    out: &Path,
    extra: &[&str],
) -> PackageArgs {
    let mut raw = vec![
        target.to_string(),
        "--name".to_string(),
        name.to_string(),
        "--bin".to_string(),
        bin.to_string(),
        "--version".to_string(),
        version.to_string(),
        "--out".to_string(),
        out.to_string_lossy().into_owned(),
    ];
    raw.extend(extra.iter().map(|s| (*s).to_string()));
    match parse_package_args(&raw).expect("valid package args") {
        PackageCommand::Run(cfg) => cfg,
        PackageCommand::Help => panic!("expected Run"),
    }
}

fn assert_rejects_spoof_icon(root: &Path, target: &str, out: &Path, filename: &str) {
    let fake = out.join(filename);
    fs::write(&fake, b"not-a-valid-icon").unwrap();
    let fake_s = fake.to_str().unwrap();
    let args = pkg_args(
        target,
        "Spoof",
        "todo-studio",
        "0.6.0",
        out,
        &["--icon", fake_s],
    );
    assert!(
        execute_package(root, &args).is_err(),
        "{target} must reject spoofed {filename}"
    );
}

#[test]
fn parse_package_args_validates_targets_flags_and_scheme() {
    assert_eq!(parse_package_args(&[]), Ok(PackageCommand::Help));
    assert_eq!(parse_raw("--help"), Ok(PackageCommand::Help));

    let PackageCommand::Run(cfg) = parse_raw(
        "macos-app --name IronsideDemo --bin ironside-demo --version 0.6.0 \
         --bundle-id ai.yundu.demo --scheme ironside --icon assets/app.icns --bundle --dry-run",
    )
    .expect("valid args") else {
        panic!("expected Run");
    };
    assert_eq!(cfg.target, PackageTarget::MacosApp);
    assert_eq!(cfg.name, "IronsideDemo");
    assert_eq!(cfg.bin, "ironside-demo");
    assert_eq!(cfg.version, "0.6.0");
    assert_eq!(cfg.bundle_id, "ai.yundu.demo");
    assert_eq!(cfg.scheme.as_deref(), Some("ironside"));
    assert_eq!(cfg.icon, Some(PathBuf::from("assets/app.icns")));
    assert!(cfg.bundle);
    assert!(cfg.dry_run);

    assert!(parse_raw("unknown-target").is_err());
    assert!(parse_raw("macos-app --name App --bin app --version v0.6.0").is_err());
    assert!(parse_raw("macos-app --name App --bin app --version 0.6.0 --scheme 9bad").is_err());
    assert!(parse_raw("macos-app --name App --bin app --version 0.6.0 --icon").is_err());

    for bad in [
        "App\"Bad",
        "App'Bad",
        "App$HOME",
        "App`id`",
        "App;rm",
        "App|sh",
        "App&bg",
        "App\nLine",
        "App\rLine",
    ] {
        let raw = vec![
            "macos-app".into(),
            "--name".into(),
            bad.into(),
            "--bin".into(),
            "app".into(),
            "--version".into(),
            "0.6.0".into(),
        ];
        assert!(parse_package_args(&raw).is_err(), "must reject `{bad:?}`");
    }
}

#[test]
fn stages_macos_app_bundle_with_icon_privacy_keys_and_dmg_script() {
    let root = workspace_root().expect("workspace root");
    let out = unique_temp_dir("macos");
    let args = pkg_args(
        "macos-app",
        "TodoStudio",
        "todo-studio",
        "0.6.0",
        &out,
        &[
            "--bundle-id",
            "ai.yundu.todostudio",
            "--scheme",
            "todostudio",
        ],
    );

    let report = execute_package(&root, &args).expect("stage macos-app");
    let bundle = out.join("TodoStudio.app");
    assert_eq!(report.output_path, bundle);
    assert!(bundle.join("Contents/MacOS").is_dir());
    assert!(bundle.join("Contents/Resources").is_dir());

    let icns = fs::read(bundle.join("Contents/Resources/AppIcon.icns")).expect("read AppIcon.icns");
    assert!(
        icns.starts_with(b"icns"),
        "generated icon must be valid ICNS"
    );

    let plist = fs::read_to_string(bundle.join("Contents/Info.plist")).expect("read Info.plist");
    for expected in [
        "<string>ai.yundu.todostudio</string>",
        "<string>0.6.0</string>",
        "<key>CFBundleIconFile</key>\n\t<string>AppIcon</string>",
        "<key>NSHighResolutionCapable</key>\n\t<true/>",
        "<key>NSDesktopFolderUsageDescription</key>",
        "<key>NSDocumentsFolderUsageDescription</key>",
        "<key>NSDownloadsFolderUsageDescription</key>",
        "<key>CFBundleURLTypes</key>",
        "<string>todostudio</string>",
    ] {
        assert!(plist.contains(expected), "Info.plist missing {expected}");
    }

    let script_path = out.join("package-macos.sh");
    let script = fs::read_to_string(&script_path).expect("read package-macos.sh");
    for expected in [
        "lipo -create",
        "codesign",
        "notarytool",
        "hdiutil create",
        ".dmg",
    ] {
        assert!(script.contains(expected), "script missing {expected}");
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_ne!(
            fs::metadata(&script_path).unwrap().permissions().mode() & 0o111,
            0
        );
    }

    // Custom --icon (.icns copy, .png -> .icns wrap, missing file error)
    let custom_out = unique_temp_dir("macos-icon");
    let custom_icns = custom_out.join("custom.icns");
    let payload = b"icns\x00\x00\x00\x10icp4\x00\x00\x00\x08";
    fs::write(&custom_icns, payload).unwrap();
    let custom_args = pkg_args(
        "macos-app",
        "TodoStudio",
        "todo-studio",
        "0.6.0",
        &custom_out,
        &["--icon", custom_icns.to_str().unwrap()],
    );
    execute_package(&root, &custom_args).expect("custom icns");
    assert_eq!(
        fs::read(custom_out.join("TodoStudio.app/Contents/Resources/AppIcon.icns")).unwrap(),
        payload
    );

    let png_path = custom_out.join("logo.png");
    fs::write(&png_path, minimal_png_bytes()).unwrap();
    let png_args = pkg_args(
        "macos-app",
        "TodoPng",
        "todo-studio",
        "0.6.0",
        &custom_out,
        &["--icon", png_path.to_str().unwrap()],
    );
    execute_package(&root, &png_args).expect("png to icns");
    assert!(
        fs::read(custom_out.join("TodoPng.app/Contents/Resources/AppIcon.icns"))
            .unwrap()
            .starts_with(b"icns")
    );

    let missing = custom_out.join("does-not-exist.icns");
    let missing_args = pkg_args(
        "macos-app",
        "Missing",
        "todo-studio",
        "0.6.0",
        &custom_out,
        &["--icon", missing.to_str().unwrap()],
    );
    assert!(execute_package(&root, &missing_args).is_err());

    // Spoofed extension without valid magic bytes must be rejected across all targets.
    assert_rejects_spoof_icon(&root, "macos-app", &custom_out, "spoof.icns");
    assert_eq!(
        zlib_stored(&[]),
        vec![
            0x78, 0x01, 0x01, 0x00, 0x00, 0xff, 0xff, 0x00, 0x00, 0x00, 0x01
        ]
    );

    let _ = fs::remove_dir_all(&out);
    let _ = fs::remove_dir_all(&custom_out);
}

#[cfg(target_os = "macos")]
#[test]
fn macos_bundle_flag_executes_codesign_and_builds_dmg_when_executable_staged() {
    use std::os::unix::fs::PermissionsExt;

    let root = workspace_root().expect("workspace root");
    let out = unique_temp_dir("macos-bundle");
    let pre_bin_dir = out.join("BundleDemo.app/Contents/MacOS");
    fs::create_dir_all(&pre_bin_dir).unwrap();
    let stub_bin = pre_bin_dir.join("bundle-demo");
    fs::write(&stub_bin, "#!/bin/sh\nexit 0\n").unwrap();
    fs::set_permissions(&stub_bin, fs::Permissions::from_mode(0o755)).unwrap();

    let args = pkg_args(
        "macos-app",
        "BundleDemo",
        "bundle-demo",
        "0.6.0",
        &out,
        &["--bundle"],
    );
    let report = execute_package(&root, &args).expect("macos --bundle should sign and build dmg");
    let dmg = out.join("BundleDemo-0.6.0.dmg");
    assert!(dmg.is_file(), "DMG image must be created");
    assert!(report.generated_files.contains(&dmg));

    let _ = fs::remove_dir_all(&out);
}

#[test]
fn stages_linux_appdir_deb_skeleton_and_package_script() {
    let root = workspace_root().expect("workspace root");
    let out = unique_temp_dir("linux");
    let args = pkg_args(
        "linux-appdir",
        "TodoStudio",
        "todo-studio",
        "0.6.0",
        &out,
        &["--scheme", "todostudio"],
    );

    let report = execute_package(&root, &args).expect("stage linux-appdir");
    let appdir = out.join("TodoStudio.AppDir");
    assert_eq!(report.output_path, appdir);
    assert!(appdir.join("usr/bin").is_dir());
    assert!(appdir.join("usr/lib").is_dir());

    let apprun = appdir.join("AppRun");
    assert!(
        fs::read_to_string(&apprun)
            .unwrap()
            .contains("exec \"$HERE/usr/bin/todo-studio\"")
    );

    let icon_bytes =
        fs::read(appdir.join("usr/share/icons/hicolor/256x256/apps/todo-studio.png")).unwrap();
    assert!(icon_bytes.starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(appdir.join(".DirIcon").is_file());

    let desktop = fs::read_to_string(appdir.join("todo-studio.desktop")).expect("read .desktop");
    for expected in [
        "[Desktop Entry]",
        "Name=TodoStudio",
        "Exec=todo-studio %u",
        "MimeType=x-scheme-handler/todostudio;",
    ] {
        assert!(desktop.contains(expected), ".desktop missing {expected}");
    }

    let deb_root = out.join("todo-studio_0.6.0_amd64");
    assert!(deb_root.join("usr/bin").is_dir());
    assert!(
        deb_root
            .join("usr/share/applications/todo-studio.desktop")
            .is_file()
    );
    assert!(
        deb_root
            .join("usr/share/icons/hicolor/256x256/apps/todo-studio.png")
            .is_file()
    );
    let control = fs::read_to_string(deb_root.join("DEBIAN/control")).expect("DEBIAN/control");
    for expected in [
        "Package: todo-studio",
        "Version: 0.6.0",
        "Architecture: amd64",
        "Description:",
    ] {
        assert!(control.contains(expected), "control missing {expected}");
    }

    let script_path = out.join("package-linux.sh");
    let script = fs::read_to_string(&script_path).expect("read package-linux.sh");
    for expected in ["appimagetool", "dpkg-deb --build", "ldd"] {
        assert!(script.contains(expected), "script missing {expected}");
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for exec_file in [&apprun, &script_path, &deb_root.join("DEBIAN/postinst")] {
            assert_ne!(
                fs::metadata(exec_file).unwrap().permissions().mode() & 0o111,
                0
            );
        }
    }

    assert_rejects_spoof_icon(&root, "linux-appdir", &out, "spoof.png");
    let _ = fs::remove_dir_all(&out);
}

#[test]
fn stages_windows_wix_v4_manifest_icon_shortcuts_and_signtool_script() {
    let root = workspace_root().expect("workspace root");
    let out = unique_temp_dir("wix");
    let png_path = out.join("custom.png");
    fs::write(&png_path, minimal_png_bytes()).unwrap();
    let args = pkg_args(
        "windows-wix",
        "TodoStudio",
        "todo-studio",
        "0.6.0-beta.1",
        &out,
        &[
            "--scheme",
            "todostudio",
            "--icon",
            png_path.to_str().unwrap(),
        ],
    );

    let report = execute_package(&root, &args).expect("stage windows-wix");
    let wxs = out.join("TodoStudio.wxs");
    assert_eq!(report.output_path, wxs);

    let ico = fs::read(out.join("TodoStudio.ico")).expect("read TodoStudio.ico");
    assert!(ico.starts_with(&[0x00, 0x00, 0x01, 0x00, 0x01, 0x00]));

    let xml = fs::read_to_string(&wxs).expect("read .wxs");
    for expected in [
        "http://wixtoolset.org/schemas/v4/wxs",
        "Version=\"0.6.0\"",
        "todo-studio.exe",
        "<Icon Id=\"AppIcon.ico\"",
        "ARPPRODUCTICON",
        "ProgramMenuFolder",
        "StartMenuShortcut",
        "UninstallShortcut",
        "msiexec.exe",
        "Key=\"todostudio\"",
        "URL Protocol",
        "DefaultIcon",
    ] {
        assert!(xml.contains(expected), ".wxs missing {expected}");
    }

    let ps1 = fs::read_to_string(out.join("package-windows.ps1")).expect("package-windows.ps1");
    for expected in ["wix build", "signtool", "SHA256", "verify /pa"] {
        assert!(
            ps1.contains(expected),
            "package-windows.ps1 missing {expected}"
        );
    }

    assert_rejects_spoof_icon(&root, "windows-wix", &out, "spoof.ico");
    let _ = fs::remove_dir_all(&out);
}

#[test]
fn rejects_injected_web_html_and_wasm_artifacts_in_package_outputs() {
    let root = workspace_root().expect("workspace root");

    let mac_out = unique_temp_dir("web-guard-mac");
    let poison_dir = mac_out.join("PoisonApp.app/Contents/Resources");
    fs::create_dir_all(&poison_dir).unwrap();
    fs::write(poison_dir.join("index.html"), "<html></html>").unwrap();
    fs::write(poison_dir.join("runtime.wasm"), b"\0asm\x01\0\0\0").unwrap();
    fs::write(mac_out.join("sibling.js"), "console.log(1)").unwrap();
    let mac_args = pkg_args(
        "macos-app",
        "PoisonApp",
        "poison-app",
        "0.6.0",
        &mac_out,
        &[],
    );
    let err =
        execute_package(&root, &mac_args).expect_err("must block .html/.wasm in macOS bundle");
    assert!(
        err.contains("index.html") && err.contains("runtime.wasm") && err.contains("sibling.js")
    );

    let linux_out = unique_temp_dir("web-guard-linux");
    let deb_poison = linux_out.join("poison-app_0.6.0_amd64/usr/share/poison-app");
    fs::create_dir_all(&deb_poison).unwrap();
    fs::write(deb_poison.join("web.wasm"), b"\0asm").unwrap();
    let linux_args = pkg_args(
        "linux-appdir",
        "PoisonApp",
        "poison-app",
        "0.6.0",
        &linux_out,
        &[],
    );
    let err = execute_package(&root, &linux_args).expect_err("must block .wasm in deb skeleton");
    assert!(err.contains("web.wasm"));

    let win_out = unique_temp_dir("web-guard-win");
    fs::write(win_out.join("webview.html"), "<html></html>").unwrap();
    let win_args = pkg_args(
        "windows-wix",
        "PoisonApp",
        "poison-app",
        "0.6.0",
        &win_out,
        &[],
    );
    let err = execute_package(&root, &win_args).expect_err("must block .html in windows output");
    assert!(err.contains("webview.html"));

    let ios_out = unique_temp_dir("web-guard-ios");
    let ios_args = pkg_args(
        "ios-xcframework",
        "CleanApp",
        "ironside-ui",
        "0.6.0",
        &ios_out,
        &[],
    );
    let report = execute_package(&root, &ios_args).expect("clean ios passes");
    assert!(verify_package_output_no_web_artifacts(&report.output_path).is_ok());
    fs::write(report.output_path.join("bridge.html"), "<html>").unwrap();
    assert!(verify_package_output_no_web_artifacts(&report.output_path).is_err());

    let _ = fs::remove_dir_all(&mac_out);
    let _ = fs::remove_dir_all(&linux_out);
    let _ = fs::remove_dir_all(&win_out);
    let _ = fs::remove_dir_all(&ios_out);
}
