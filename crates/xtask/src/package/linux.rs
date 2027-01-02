//! Linux AppDir, standard Debian `.deb` skeleton, icon/desktop registration,
//! and executable AppImage/`.deb` build script generator (`linux-appdir`).

use std::fs;
use std::path::Path;

use super::icon::{resolve_linux_png, write_bytes};
use super::{
    PackageArgs, PackageReport, PackageTarget, probe_command_exists, run_checked_command,
    stage_release_binary, write_exec_script, write_text_file,
};

/// Generates a Linux `<AppName>.AppDir`, standard Debian `.deb` staging tree
/// (`DEBIAN/control`, `usr/bin`, `usr/share/applications`, `usr/share/icons`),
/// and an executable AppImage / `.deb` packaging script.
pub(crate) fn stage_linux_appdir(
    root: &Path,
    out_dir: &Path,
    args: &PackageArgs,
) -> Result<PackageReport, String> {
    let app_dir = out_dir.join(format!("{}.AppDir", args.name));
    let usr_bin = app_dir.join("usr/bin");
    let usr_lib = app_dir.join("usr/lib");
    let app_run = app_dir.join("AppRun");
    let desktop_file = app_dir.join(format!("{}.desktop", args.bin));
    let app_share_desktop = app_dir.join(format!("usr/share/applications/{}.desktop", args.bin));
    let app_icon_hicolor = app_dir.join(format!(
        "usr/share/icons/hicolor/256x256/apps/{}.png",
        args.bin
    ));
    let app_icon_root = app_dir.join(format!("{}.png", args.bin));
    let dir_icon = app_dir.join(".DirIcon");

    let deb_pkg = sanitize_deb_package_name(&args.bin);
    let deb_root = out_dir.join(format!("{deb_pkg}_{}_amd64", args.version));
    let deb_control = deb_root.join("DEBIAN/control");
    let deb_postinst = deb_root.join("DEBIAN/postinst");
    let deb_usr_bin = deb_root.join("usr/bin");
    let deb_desktop = deb_root.join(format!("usr/share/applications/{}.desktop", args.bin));
    let deb_icon = deb_root.join(format!(
        "usr/share/icons/hicolor/256x256/apps/{}.png",
        args.bin
    ));

    let script_path = out_dir.join("package-linux.sh");
    let appimage_path = out_dir.join(format!("{}-{}-x86_64.AppImage", args.name, args.version));
    let deb_path = out_dir.join(format!("{deb_pkg}_{}_amd64.deb", args.version));

    let app_run_script = format!(
        "#!/bin/sh\n\
         set -eu\n\
         HERE=\"$(dirname \"$(readlink -f \"$0\")\")\"\n\
         export LD_LIBRARY_PATH=\"$HERE/usr/lib:${{LD_LIBRARY_PATH:-}}\"\n\
         exec \"$HERE/usr/bin/{}\" \"$@\"\n",
        args.bin
    );
    let desktop_entry = render_linux_desktop_entry(args);
    let control_body = render_debian_control(&deb_pkg, args);
    let postinst_body = render_debian_postinst();
    let script_body =
        render_linux_package_script(root, &app_dir, &deb_root, &appimage_path, &deb_path, args);

    let mut generated = vec![usr_bin.clone(), usr_lib.clone(), deb_usr_bin.clone()];
    if !args.dry_run {
        fs::create_dir_all(&usr_bin)
            .map_err(|e| format!("创建 `{}` 失败: {e}", usr_bin.display()))?;
        fs::create_dir_all(&usr_lib)
            .map_err(|e| format!("创建 `{}` 失败: {e}", usr_lib.display()))?;
        fs::create_dir_all(&deb_usr_bin)
            .map_err(|e| format!("创建 `{}` 失败: {e}", deb_usr_bin.display()))?;
    }

    write_exec_script(&app_run, &app_run_script, args.dry_run, &mut generated)?;
    write_text_file(&desktop_file, &desktop_entry, args.dry_run, &mut generated)?;
    write_text_file(
        &app_share_desktop,
        &desktop_entry,
        args.dry_run,
        &mut generated,
    )?;
    write_text_file(&deb_control, &control_body, args.dry_run, &mut generated)?;
    write_exec_script(&deb_postinst, &postinst_body, args.dry_run, &mut generated)?;
    write_text_file(&deb_desktop, &desktop_entry, args.dry_run, &mut generated)?;

    let icon_bytes = resolve_linux_png(args.icon.as_deref(), args.dry_run)?;
    for icon_dst in [&app_icon_hicolor, &app_icon_root, &dir_icon, &deb_icon] {
        if !args.dry_run {
            write_bytes(icon_dst, &icon_bytes)?;
        }
        generated.push(icon_dst.clone());
    }

    write_exec_script(&script_path, &script_body, args.dry_run, &mut generated)?;

    let release_bin = root.join("target/release").join(&args.bin);
    if !args.dry_run {
        stage_release_binary(&release_bin, &usr_bin.join(&args.bin), true, &mut generated)?;
        stage_release_binary(
            &release_bin,
            &deb_usr_bin.join(&args.bin),
            true,
            &mut generated,
        )?;
    }

    let (has_appimagetool, appimage_detail) = probe_command_exists("appimagetool", "--version");
    let (has_dpkg_deb, dpkg_detail) = probe_command_exists("dpkg-deb", "--version");

    if args.bundle && !args.dry_run {
        if !has_appimagetool && !has_dpkg_deb {
            return Err(format!(
                "Linux `--bundle` 需要本机至少安装 `appimagetool` ({appimage_detail}) 或 `dpkg-deb` ({dpkg_detail})"
            ));
        }
        let script_s = script_path
            .to_str()
            .ok_or_else(|| format!("无效脚本路径: {}", script_path.display()))?;
        run_checked_command("sh", &[script_s], Some(out_dir))?;
        for artifact in [&appimage_path, &deb_path] {
            if artifact.is_file() {
                generated.push(artifact.clone());
            }
        }
    }

    let sdk_checks = vec![
        (
            "appimagetool".to_string(),
            has_appimagetool,
            appimage_detail,
        ),
        ("dpkg-deb".to_string(), has_dpkg_deb, dpkg_detail),
    ];
    let next_steps = vec![
        format!("cargo build --release --bin {}", args.bin),
        format!("sh \"{}\"", script_path.display()),
        format!(
            "或直接传入 `--bundle` 自动封装 `{}` 与 `{}`",
            appimage_path.display(),
            deb_path.display()
        ),
    ];

    Ok(PackageReport {
        target: PackageTarget::LinuxAppDir,
        output_path: app_dir,
        extra_audit_paths: vec![deb_root],
        generated_files: generated,
        sdk_checks,
        next_steps,
        dry_run: args.dry_run,
    })
}

pub(crate) fn sanitize_deb_package_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() || matches!(lower, '+' | '.' | '-') {
            out.push(lower);
        } else {
            out.push('-');
        }
    }
    let trimmed = out.trim_start_matches(['-', '.', '+']);
    if trimmed.is_empty() {
        "ironside-app".to_string()
    } else {
        trimmed.to_string()
    }
}

pub(crate) fn render_linux_desktop_entry(args: &PackageArgs) -> String {
    let exec_line = if args.scheme.is_some() {
        format!("Exec={} %u", args.bin)
    } else {
        format!("Exec={}", args.bin)
    };
    let mime_line = match &args.scheme {
        Some(scheme) => format!("MimeType=x-scheme-handler/{scheme};\n"),
        None => String::new(),
    };

    format!(
        "[Desktop Entry]\n\
         Version=1.5\n\
         Type=Application\n\
         Name={name}\n\
         {exec_line}\n\
         Icon={bin}\n\
         Terminal=false\n\
         Categories=Utility;\n\
         X-AppImage-Version={version}\n\
         X-Bundle-Identifier={bundle_id}\n\
         {mime_line}",
        name = args.name,
        bin = args.bin,
        version = args.version,
        bundle_id = args.bundle_id,
    )
}

pub(crate) fn render_debian_control(deb_pkg: &str, args: &PackageArgs) -> String {
    format!(
        "Package: {deb_pkg}\n\
         Version: {version}\n\
         Section: utils\n\
         Priority: optional\n\
         Architecture: amd64\n\
         Maintainer: Ironside <release@yundu.ai>\n\
         Description: {name} ({bundle_id})\n\
         \x20 Pure native Ironside desktop application packaged by ironside-xtask.\n",
        version = args.version,
        name = args.name,
        bundle_id = args.bundle_id,
    )
}

fn render_debian_postinst() -> String {
    "#!/bin/sh\n\
     set -e\n\
     if command -v update-desktop-database >/dev/null 2>&1; then\n\
     \x20 update-desktop-database -q /usr/share/applications || true\n\
     fi\n\
     if command -v gtk-update-icon-cache >/dev/null 2>&1; then\n\
     \x20 gtk-update-icon-cache -q -t -f /usr/share/icons/hicolor || true\n\
     fi\n"
        .to_string()
}

pub(crate) fn render_linux_package_script(
    root: &Path,
    app_dir: &Path,
    deb_root: &Path,
    appimage_path: &Path,
    deb_path: &Path,
    args: &PackageArgs,
) -> String {
    let default_bin = root.join("target/release").join(&args.bin);
    format!(
        "#!/bin/sh\n\
         set -eu\n\n\
         APPDIR=\"${{APPDIR:-{app_dir}}}\"\n\
         DEB_ROOT=\"${{DEB_ROOT:-{deb_root}}}\"\n\
         BIN_NAME=\"{bin}\"\n\
         BIN_PATH=\"${{BIN_PATH:-{default_bin}}}\"\n\
         APPIMAGE_OUT=\"${{APPIMAGE_OUT:-{appimage}}}\"\n\
         DEB_OUT=\"${{DEB_OUT:-{deb}}}\"\n\n\
         if [ -f \"$BIN_PATH\" ]; then\n\
         \x20 cp \"$BIN_PATH\" \"$APPDIR/usr/bin/$BIN_NAME\"\n\
         \x20 chmod 755 \"$APPDIR/usr/bin/$BIN_NAME\"\n\
         \x20 cp \"$BIN_PATH\" \"$DEB_ROOT/usr/bin/$BIN_NAME\"\n\
         \x20 chmod 755 \"$DEB_ROOT/usr/bin/$BIN_NAME\"\n\
         fi\n\n\
         if [ -f \"$APPDIR/usr/bin/$BIN_NAME\" ] && command -v ldd >/dev/null 2>&1; then\n\
         \x20 echo \"==> Collecting non-system shared libraries via ldd into $APPDIR/usr/lib...\"\n\
         \x20 ldd \"$APPDIR/usr/bin/$BIN_NAME\" | awk '/=> \\// {{ print $3 }}' | while IFS= read -r lib; do\n\
         \x20   base=\"$(basename \"$lib\")\"\n\
         \x20   case \"$base\" in\n\
         \x20     libc.so*|libm.so*|libdl.so*|libpthread.so*|librt.so*|ld-linux*|libGL*|libEGL*|libvulkan*|libX11*|libwayland*) continue ;;\n\
         \x20   esac\n\
         \x20   [ -f \"$lib\" ] && cp -L \"$lib\" \"$APPDIR/usr/lib/$base\" || true\n\
         \x20 done\n\
         fi\n\n\
         if command -v appimagetool >/dev/null 2>&1; then\n\
         \x20 echo \"==> Building AppImage: $APPIMAGE_OUT\"\n\
         \x20 appimagetool \"$APPDIR\" \"$APPIMAGE_OUT\"\n\
         else\n\
         \x20 echo \"[SKIP] appimagetool not found in PATH\"\n\
         fi\n\n\
         if command -v dpkg-deb >/dev/null 2>&1; then\n\
         \x20 echo \"==> Building Debian package: $DEB_OUT\"\n\
         \x20 dpkg-deb --build --root-owner-group \"$DEB_ROOT\" \"$DEB_OUT\"\n\
         else\n\
         \x20 echo \"[SKIP] dpkg-deb not found in PATH\"\n\
         fi\n",
        app_dir = app_dir.display(),
        deb_root = deb_root.display(),
        bin = args.bin,
        default_bin = default_bin.display(),
        appimage = appimage_path.display(),
        deb = deb_path.display(),
    )
}
