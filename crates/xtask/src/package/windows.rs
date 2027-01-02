//! Windows WiX v4 MSI installer manifest, icon, Start Menu shortcuts, uninstall entry,
//! custom URL Scheme registry binding, and Authenticode `signtool` script (`windows-wix`).

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::release::residue::verify_binary_no_debug_residue;

use super::icon::stage_windows_ico;
use super::{
    PackageArgs, PackageReport, PackageTarget, probe_command_exists, probe_in_path,
    run_checked_command, write_text_file, xml_escape,
};

/// Generates a WiX v4 `<AppName>.wxs` installer manifest, `.ico` resource, and Authenticode
/// `signtool` PowerShell packaging script.
pub(crate) fn stage_windows_wix(
    root: &Path,
    out_dir: &Path,
    args: &PackageArgs,
) -> Result<PackageReport, String> {
    let wxs_path: PathBuf = out_dir.join(format!("{}.wxs", args.name));
    let ico_path: PathBuf = out_dir.join(format!("{}.ico", args.name));
    let ps1_path: PathBuf = out_dir.join("package-windows.ps1");
    let msi_path: PathBuf = out_dir.join(format!("{}-{}.msi", args.name, args.version));

    let wxs_xml = render_windows_wix(args);
    let ps1_body = render_windows_package_script(root, &wxs_path, &ico_path, &msi_path, args);

    let mut generated = Vec::new();
    if !args.dry_run {
        fs::create_dir_all(out_dir)
            .map_err(|e| format!("创建 `{}` 失败: {e}", out_dir.display()))?;
    }

    write_text_file(&wxs_path, &wxs_xml, args.dry_run, &mut generated)?;
    stage_windows_ico(args.icon.as_deref(), &ico_path, args.dry_run)?;
    generated.push(ico_path.clone());
    write_text_file(&ps1_path, &ps1_body, args.dry_run, &mut generated)?;

    let (has_wix, wix_detail) = probe_command_exists("wix", "--version");
    let (has_signtool, signtool_detail) = probe_in_path("signtool");

    let stage_paths = WindowsStagePaths {
        wxs: &wxs_path,
        ico: &ico_path,
        msi: &msi_path,
    };
    let probe = WindowsToolchainProbe {
        has_wix,
        wix_detail: &wix_detail,
        has_signtool,
    };
    if args.bundle && !args.dry_run {
        bundle_windows_msi(root, &stage_paths, args, &probe, &mut generated)?;
    }

    let sdk_checks = vec![
        ("wix".to_string(), has_wix, wix_detail),
        ("signtool".to_string(), has_signtool, signtool_detail),
    ];
    let next_steps = vec![
        format!(
            "cargo build --release --target x86_64-pc-windows-msvc --bin {}",
            args.bin
        ),
        format!(
            "wix build \"{}\" -d BinDir=target\\x86_64-pc-windows-msvc\\release -d IconPath=\"{}\" -o \"{}\"",
            wxs_path.display(),
            ico_path.display(),
            msi_path.display(),
        ),
        format!(
            "pwsh -File \"{}\" -CertFile <cert.pfx> -CertPassword <password>（自动执行 signtool Authenticode SHA-256 签名与验签）",
            ps1_path.display(),
        ),
    ];

    Ok(PackageReport {
        target: PackageTarget::WindowsWix,
        output_path: wxs_path,
        extra_audit_paths: vec![out_dir.to_path_buf()],
        generated_files: generated,
        sdk_checks,
        next_steps,
        dry_run: args.dry_run,
    })
}

struct WindowsStagePaths<'a> {
    wxs: &'a Path,
    ico: &'a Path,
    msi: &'a Path,
}

struct WindowsToolchainProbe<'a> {
    has_wix: bool,
    wix_detail: &'a str,
    has_signtool: bool,
}

fn bundle_windows_msi(
    root: &Path,
    paths: &WindowsStagePaths<'_>,
    args: &PackageArgs,
    probe: &WindowsToolchainProbe<'_>,
    generated: &mut Vec<PathBuf>,
) -> Result<(), String> {
    if !probe.has_wix {
        return Err(format!(
            "Windows `--bundle` 需要本机安装 WiX Toolset v4 (`wix`: {})",
            probe.wix_detail
        ));
    }

    let cross_dir = root.join("target/x86_64-pc-windows-msvc/release");
    let host_dir = root.join("target/release");
    let exe_name = format!("{}.exe", args.bin);
    let bin_dir = if cross_dir.join(&exe_name).is_file() {
        cross_dir
    } else if host_dir.join(&exe_name).is_file() {
        host_dir
    } else {
        return Err(format!(
            "未找到 Windows 可执行产物 `{exe_name}`，请先执行 `cargo build --release --target x86_64-pc-windows-msvc --bin {}`",
            args.bin
        ));
    };

    verify_binary_no_debug_residue(&bin_dir.join(&exe_name))?;

    let wxs_s = paths
        .wxs
        .to_str()
        .ok_or_else(|| format!("无效路径: {}", paths.wxs.display()))?;
    let bin_arg = format!("BinDir={}", bin_dir.display());
    let icon_arg = format!("IconPath={}", paths.ico.display());
    let msi_s = paths
        .msi
        .to_str()
        .ok_or_else(|| format!("无效路径: {}", paths.msi.display()))?;
    run_checked_command(
        "wix",
        &["build", wxs_s, "-d", &bin_arg, "-d", &icon_arg, "-o", msi_s],
        None,
    )?;

    if let Ok(pfx) = env::var("WINDOWS_SIGN_PFX")
        && !pfx.trim().is_empty()
    {
        if !probe.has_signtool {
            return Err("已配置 WINDOWS_SIGN_PFX 但未在 PATH 中找到 `signtool`".to_string());
        }
        let timestamp = env::var("WINDOWS_TIMESTAMP_URL")
            .unwrap_or_else(|_| "http://timestamp.digicert.com".to_string());
        let mut sign_args = vec![
            "sign", "/fd", "SHA256", "/tr", &timestamp, "/td", "SHA256", "/f", &pfx,
        ];
        let pwd = env::var("WINDOWS_SIGN_PASSWORD").unwrap_or_default();
        if !pwd.is_empty() {
            sign_args.push("/p");
            sign_args.push(&pwd);
        }
        sign_args.push(msi_s);
        run_checked_command("signtool", &sign_args, None)?;
    }

    if paths.msi.is_file() {
        generated.push(paths.msi.to_path_buf());
    }
    Ok(())
}

/// Derives a deterministic RFC 4122 v5-like UUID string from `bundle_id` using zero deps.
fn deterministic_upgrade_guid(bundle_id: &str) -> String {
    let mut h1: u64 = 0xcbf29ce484222325;
    let mut h2: u64 = 0x84222325cbf29ce4;
    for b in bundle_id.as_bytes() {
        h1 ^= u64::from(*b);
        h1 = h1.wrapping_mul(0x100000001b3);
        h2 = h2.wrapping_mul(0x100000001b3) ^ u64::from(*b);
    }
    let bytes = [
        (h1 >> 56) as u8,
        (h1 >> 48) as u8,
        (h1 >> 40) as u8,
        (h1 >> 32) as u8,
        (h1 >> 24) as u8,
        (h1 >> 16) as u8,
        (((h1 >> 8) as u8) & 0x0f) | 0x50,
        h1 as u8,
        (((h2 >> 56) as u8) & 0x3f) | 0x80,
        (h2 >> 48) as u8,
        (h2 >> 40) as u8,
        (h2 >> 32) as u8,
        (h2 >> 24) as u8,
        (h2 >> 16) as u8,
        (h2 >> 8) as u8,
        h2 as u8,
    ];
    format!(
        "{:02X}{:02X}{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
        bytes[0],
        bytes[1],
        bytes[2],
        bytes[3],
        bytes[4],
        bytes[5],
        bytes[6],
        bytes[7],
        bytes[8],
        bytes[9],
        bytes[10],
        bytes[11],
        bytes[12],
        bytes[13],
        bytes[14],
        bytes[15]
    )
}

pub(crate) fn render_windows_wix(args: &PackageArgs) -> String {
    let name = xml_escape(&args.name);
    let bin = xml_escape(&args.bin);
    let bundle_id = xml_escape(&args.bundle_id);
    // WiX MSI Version requires numeric MAJOR.MINOR.PATCH without prerelease tag.
    let msi_version = args.version.split('-').next().unwrap_or(&args.version);
    let upgrade_guid = deterministic_upgrade_guid(&args.bundle_id);

    let scheme_block = match &args.scheme {
        Some(scheme) => {
            let esc = xml_escape(scheme);
            format!(
                "          <RegistryKey Root=\"HKCR\" Key=\"{esc}\">\n\
                 \x20           <RegistryValue Type=\"string\" Value=\"URL:{name} Protocol\" />\n\
                 \x20           <RegistryValue Name=\"URL Protocol\" Type=\"string\" Value=\"\" />\n\
                 \x20           <RegistryKey Key=\"DefaultIcon\">\n\
                 \x20             <RegistryValue Type=\"string\" Value=\"[INSTALLFOLDER]{bin}.exe,0\" />\n\
                 \x20           </RegistryKey>\n\
                 \x20           <RegistryKey Key=\"shell\\open\\command\">\n\
                 \x20             <RegistryValue Type=\"string\" Value=\"&quot;[INSTALLFOLDER]{bin}.exe&quot; &quot;%1&quot;\" />\n\
                 \x20           </RegistryKey>\n\
                 \x20         </RegistryKey>\n"
            )
        }
        None => String::new(),
    };

    format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <!-- Generated by ironside-xtask (SemVer: {semver}, BundleId: {bundle_id}) -->\n\
         <?ifndef IconPath?><?define IconPath = \"{name}.ico\" ?><?endif?>\n\
         <Wix xmlns=\"http://wixtoolset.org/schemas/v4/wxs\">\n\
         \x20 <Package Name=\"{name}\" Manufacturer=\"Ironside\" Version=\"{msi_version}\" UpgradeCode=\"{upgrade_guid}\">\n\
         \x20   <MajorUpgrade DowngradeErrorMessage=\"A newer version of {name} is already installed.\" />\n\
         \x20   <MediaTemplate EmbedCab=\"yes\" />\n\
         \x20   <Icon Id=\"AppIcon.ico\" SourceFile=\"$(var.IconPath)\" />\n\
         \x20   <Property Id=\"ARPPRODUCTICON\" Value=\"AppIcon.ico\" />\n\
         \x20   <Property Id=\"ARPHELPLINK\" Value=\"https://ironside.yundu.ai\" />\n\
         \x20   <StandardDirectory Id=\"ProgramFiles64Folder\">\n\
         \x20     <Directory Id=\"INSTALLFOLDER\" Name=\"{name}\">\n\
         \x20       <Component Id=\"MainExecutable\" Guid=\"*\">\n\
         \x20         <File Id=\"AppBinary\" Source=\"$(var.BinDir)\\{bin}.exe\" KeyPath=\"yes\" />\n\
         {scheme_block}\
         \x20       </Component>\n\
         \x20     </Directory>\n\
         \x20   </StandardDirectory>\n\
         \x20   <StandardDirectory Id=\"ProgramMenuFolder\">\n\
         \x20     <Directory Id=\"ApplicationProgramsFolder\" Name=\"{name}\">\n\
         \x20       <Component Id=\"ApplicationShortcuts\" Guid=\"*\">\n\
         \x20         <Shortcut Id=\"StartMenuShortcut\" Name=\"{name}\" Description=\"Launch {name}\" Target=\"[INSTALLFOLDER]{bin}.exe\" WorkingDirectory=\"INSTALLFOLDER\" Icon=\"AppIcon.ico\" />\n\
         \x20         <Shortcut Id=\"UninstallShortcut\" Name=\"Uninstall {name}\" Description=\"Uninstall {name}\" Target=\"[System64Folder]msiexec.exe\" Arguments=\"/x [ProductCode]\" />\n\
         \x20         <RemoveFolder Id=\"CleanUpStartMenuFolder\" Directory=\"ApplicationProgramsFolder\" On=\"uninstall\" />\n\
         \x20         <RegistryValue Root=\"HKCU\" Key=\"Software\\Ironside\\{bundle_id}\" Name=\"installed\" Type=\"integer\" Value=\"1\" KeyPath=\"yes\" />\n\
         \x20       </Component>\n\
         \x20     </Directory>\n\
         \x20   </StandardDirectory>\n\
         \x20   <Feature Id=\"Main\" Title=\"{name}\" Level=\"1\">\n\
         \x20     <ComponentRef Id=\"MainExecutable\" />\n\
         \x20     <ComponentRef Id=\"ApplicationShortcuts\" />\n\
         \x20   </Feature>\n\
         \x20 </Package>\n\
         </Wix>\n",
        semver = xml_escape(&args.version),
    )
}

pub(crate) fn render_windows_package_script(
    root: &Path,
    wxs_path: &Path,
    ico_path: &Path,
    msi_path: &Path,
    args: &PackageArgs,
) -> String {
    let default_bin_dir = root.join("target/x86_64-pc-windows-msvc/release");
    format!(
        "param(\n\
         \x20   [string]$BinDir = \"{bin_dir}\",\n\
         \x20   [string]$WxsPath = \"{wxs}\",\n\
         \x20   [string]$IconPath = \"{ico}\",\n\
         \x20   [string]$OutputMsi = \"{msi}\",\n\
         \x20   [string]$CertFile = $env:WINDOWS_SIGN_PFX,\n\
         \x20   [string]$CertPassword = $env:WINDOWS_SIGN_PASSWORD,\n\
         \x20   [string]$CertThumbprint = $env:WINDOWS_SIGN_SHA1,\n\
         \x20   [string]$TimestampUrl = \"http://timestamp.digicert.com\"\n\
         )\n\n\
         $ErrorActionPreference = \"Stop\"\n\
         $ExePath = Join-Path $BinDir \"{bin}.exe\"\n\
         if (-not (Test-Path $ExePath)) {{\n\
         \x20   throw \"Missing Windows binary: $ExePath (run: cargo build --release --target x86_64-pc-windows-msvc --bin {bin})\"\n\
         }}\n\n\
         function Invoke-AuthenticodeSign([string]$TargetFile) {{\n\
         \x20   if ($CertFile) {{\n\
         \x20       $signArgs = @(\"sign\", \"/fd\", \"SHA256\", \"/tr\", $TimestampUrl, \"/td\", \"SHA256\", \"/d\", \"{name}\", \"/f\", $CertFile)\n\
         \x20       if ($CertPassword) {{ $signArgs += @(\"/p\", $CertPassword) }}\n\
         \x20       $signArgs += $TargetFile\n\
         \x20       & signtool @signArgs\n\
         \x20       & signtool verify /pa /v $TargetFile\n\
         \x20   }} elseif ($CertThumbprint) {{\n\
         \x20       & signtool sign /fd SHA256 /tr $TimestampUrl /td SHA256 /d \"{name}\" /sha1 $CertThumbprint $TargetFile\n\
         \x20       & signtool verify /pa /v $TargetFile\n\
         \x20   }}\n\
         }}\n\n\
         Write-Host \"==> Signing Windows executable (Authenticode SHA-256 if certificate configured)...\"\n\
         Invoke-AuthenticodeSign $ExePath\n\n\
         Write-Host \"==> Building WiX v4 MSI installer: $OutputMsi\"\n\
         & wix build $WxsPath -d \"BinDir=$BinDir\" -d \"IconPath=$IconPath\" -o $OutputMsi\n\n\
         Write-Host \"==> Signing MSI installer (Authenticode SHA-256 if certificate configured)...\"\n\
         Invoke-AuthenticodeSign $OutputMsi\n\n\
         Write-Host \"==> Windows MSI packaging complete: $OutputMsi\"\n",
        bin_dir = default_bin_dir.display(),
        wxs = wxs_path.display(),
        ico = ico_path.display(),
        msi = msi_path.display(),
        bin = args.bin,
        name = args.name,
    )
}
