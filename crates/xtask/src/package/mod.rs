//! Zero-dependency app packaging CLI (`cargo xtask package <target> ...`).

pub(crate) mod crypto;
pub(crate) mod icon;
pub(crate) mod linux;
pub(crate) mod macos;
pub(crate) mod manifest;
pub(crate) mod mobile;
pub(crate) mod support;
pub(crate) mod update_manifest;
pub(crate) mod windows;

#[cfg(test)]
mod tests;

use std::path::{Path, PathBuf};

use crate::release::preview_guard::verify_package_output_no_preview_residue;
use crate::release::version::validate_semver;
use crate::release::web_guard::scan_package_dir_for_web_artifacts;

pub(crate) use support::{
    probe_command_args, probe_command_exists, probe_in_path, run_checked_command,
    set_executable_mode, stage_release_binary, write_exec_script, write_text_file, xml_escape,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PackageTarget {
    MacosApp,
    LinuxAppDir,
    WindowsWix,
    IosXcframework,
    AndroidAar,
    HarmonyosHar,
}

impl PackageTarget {
    pub(crate) fn parse(raw: &str) -> Result<Self, String> {
        match raw {
            "macos-app" => Ok(Self::MacosApp),
            "linux-appdir" => Ok(Self::LinuxAppDir),
            "windows-wix" => Ok(Self::WindowsWix),
            "ios-xcframework" => Ok(Self::IosXcframework),
            "android-aar" => Ok(Self::AndroidAar),
            "harmonyos-har" => Ok(Self::HarmonyosHar),
            other => Err(format!(
                "不支持的打包目标 `{other}`，可选值: macos-app | linux-appdir | windows-wix | ios-xcframework | android-aar | harmonyos-har"
            )),
        }
    }

    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::MacosApp => "macos-app",
            Self::LinuxAppDir => "linux-appdir",
            Self::WindowsWix => "windows-wix",
            Self::IosXcframework => "ios-xcframework",
            Self::AndroidAar => "android-aar",
            Self::HarmonyosHar => "harmonyos-har",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct PackageArgs {
    pub(crate) target: PackageTarget,
    pub(crate) name: String,
    pub(crate) bin: String,
    pub(crate) version: String,
    pub(crate) out: Option<PathBuf>,
    pub(crate) bundle_id: String,
    pub(crate) scheme: Option<String>,
    pub(crate) icon: Option<PathBuf>,
    pub(crate) bundle: bool,
    pub(crate) dry_run: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum PackageCommand {
    Help,
    Run(PackageArgs),
}

/// Summary returned after staging or dry-running a package target.
#[derive(Debug, Clone)]
pub(crate) struct PackageReport {
    pub(crate) target: PackageTarget,
    pub(crate) output_path: PathBuf,
    pub(crate) extra_audit_paths: Vec<PathBuf>,
    pub(crate) generated_files: Vec<PathBuf>,
    pub(crate) sdk_checks: Vec<(String, bool, String)>,
    pub(crate) next_steps: Vec<String>,
    pub(crate) dry_run: bool,
}

pub(crate) fn print_package_help() {
    println!(
        "Ironside 应用打包 CLI\n\n\
         用法:\n\
         \x20 cargo xtask package <target> --name <AppName> --bin <bin_name> --version <semver> [选项]\n\n\
         目标 (<target>):\n\
         \x20 macos-app        生成 macOS <AppName>.app Bundle（图标/隐私键/Universal + DMG 签名脚本）\n\
         \x20 linux-appdir     生成 Linux AppDir、标准 Debian .deb 骨架与 AppImage/.deb 构造脚本\n\
         \x20 windows-wix      生成 Windows WiX v4 安装器清单（图标/快捷方式/卸载/URL Scheme）与 signtool 脚本\n\
         \x20 ios-xcframework  对接 build-ios.sh 生成 iOS XCFramework 打包目录与结构化产物清单\n\
         \x20 android-aar      对接 build-android.sh 生成 Android AAR/APK 打包目录与结构化产物清单\n\
         \x20 harmonyos-har    对接 HarmonyOS HAR/HAP 构建校验契约与结构化产物清单\n\n\
         选项:\n\
         \x20 --name <AppName>       应用显示名称（必填）\n\
         \x20 --bin <bin_name>       可执行/库产物名称（必填）\n\
         \x20 --version <semver>     SemVer 版本号（必填，如 0.6.0）\n\
         \x20 --out <dir>            输出目录（默认 target/package/<target>）\n\
         \x20 --bundle-id <id>       包标识（默认 ai.yundu.<appname>）\n\
         \x20 --scheme <url_scheme>  可选自定义 URL Scheme（如 ironside）\n\
         \x20 --icon <path>          可选自定义图标文件（.icns/.ico/.png）\n\
         \x20 --bundle               工具链就绪时直接执行打包/签名脚本产出分发包\n\
         \x20 --dry-run              仅诚实校验参数与 SDK 环境并打印步骤，不写入文件"
    );
}

const FORBIDDEN_SHELL_META: &[char] = &['"', '\'', '$', '`', ';', '|', '&', '\n', '\r'];

fn validate_safe_ident(field: &str, value: &str) -> Result<(), String> {
    if value.trim().is_empty() {
        return Err(format!("`{field}` 不能为空"));
    }
    if value.contains('/') || value.contains('\\') || value.contains("..") {
        return Err(format!("`{field}` 不能包含路径分隔符或 `..`: `{value}`"));
    }
    if value.chars().any(|ch| FORBIDDEN_SHELL_META.contains(&ch)) {
        return Err(format!(
            "`{field}` 不能包含 shell 元字符或换行符: `{value}`"
        ));
    }
    Ok(())
}

fn validate_scheme(scheme: &str) -> Result<(), String> {
    let mut chars = scheme.chars();
    let Some(first) = chars.next() else {
        return Err("`--scheme` 不能为空".to_string());
    };
    if !first.is_ascii_alphabetic()
        || !chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
    {
        return Err(format!(
            "非法 URL Scheme `{scheme}`，必须以 ASCII 字母开头且仅含字母/数字/+/-/."
        ));
    }
    Ok(())
}

fn default_bundle_id(name: &str) -> String {
    let slug: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_lowercase())
        .collect();
    let suffix = if slug.is_empty() { "app" } else { &slug };
    format!("ai.yundu.{suffix}")
}

pub(crate) fn parse_package_args(args: &[String]) -> Result<PackageCommand, String> {
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        return Ok(PackageCommand::Help);
    }

    let target = PackageTarget::parse(&args[0])?;
    let mut name: Option<String> = None;
    let mut bin: Option<String> = None;
    let mut version: Option<String> = None;
    let mut out: Option<PathBuf> = None;
    let mut bundle_id: Option<String> = None;
    let mut scheme: Option<String> = None;
    let mut icon: Option<PathBuf> = None;
    let mut bundle = false;
    let mut dry_run = false;

    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "--dry-run" => {
                dry_run = true;
                i += 1;
            }
            "--bundle" => {
                bundle = true;
                i += 1;
            }
            "--name" => {
                name = Some(next_value(args, i, "--name")?);
                i += 2;
            }
            "--bin" => {
                bin = Some(next_value(args, i, "--bin")?);
                i += 2;
            }
            "--version" => {
                version = Some(next_value(args, i, "--version")?);
                i += 2;
            }
            "--out" => {
                out = Some(PathBuf::from(next_value(args, i, "--out")?));
                i += 2;
            }
            "--bundle-id" => {
                bundle_id = Some(next_value(args, i, "--bundle-id")?);
                i += 2;
            }
            "--scheme" => {
                let val = next_value(args, i, "--scheme")?;
                validate_scheme(&val)?;
                scheme = Some(val);
                i += 2;
            }
            "--icon" => {
                let val = next_value(args, i, "--icon")?;
                if val.trim().is_empty() {
                    return Err("`--icon` 路径不能为空".to_string());
                }
                icon = Some(PathBuf::from(val));
                i += 2;
            }
            other => return Err(format!("未知选项或多余参数 `{other}`")),
        }
    }

    let name = name.ok_or_else(|| "缺少必填选项 `--name <AppName>`".to_string())?;
    let bin = bin.ok_or_else(|| "缺少必填选项 `--bin <bin_name>`".to_string())?;
    let version = version.ok_or_else(|| "缺少必填选项 `--version <semver>`".to_string())?;

    validate_safe_ident("--name", &name)?;
    validate_safe_ident("--bin", &bin)?;
    validate_semver(&version)?;

    let bundle_id = bundle_id.unwrap_or_else(|| default_bundle_id(&name));
    validate_safe_ident("--bundle-id", &bundle_id)?;

    Ok(PackageCommand::Run(PackageArgs {
        target,
        name,
        bin,
        version,
        out,
        bundle_id,
        scheme,
        icon,
        bundle,
        dry_run,
    }))
}

fn next_value(args: &[String], flag_idx: usize, flag: &str) -> Result<String, String> {
    args.get(flag_idx + 1)
        .filter(|v| !v.starts_with("--"))
        .cloned()
        .ok_or_else(|| format!("选项 `{flag}` 缺少参数值"))
}

pub(crate) fn workspace_root() -> Result<PathBuf, String> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| "无法定位 workspace 根目录".to_string())?
        .to_path_buf();
    if !root.join("Cargo.toml").exists() {
        return Err(format!("根目录未找到 Cargo.toml: {}", root.display()));
    }
    Ok(root)
}

pub(crate) fn resolve_out_dir(root: &Path, args: &PackageArgs) -> PathBuf {
    args.out.clone().unwrap_or_else(|| {
        root.join("target")
            .join("package")
            .join(args.target.as_str())
    })
}

pub(crate) fn execute_package(root: &Path, args: &PackageArgs) -> Result<PackageReport, String> {
    let out_dir = resolve_out_dir(root, args);
    let report = match args.target {
        PackageTarget::MacosApp => macos::stage_macos_app(root, &out_dir, args)?,
        PackageTarget::LinuxAppDir => linux::stage_linux_appdir(root, &out_dir, args)?,
        PackageTarget::WindowsWix => windows::stage_windows_wix(root, &out_dir, args)?,
        PackageTarget::IosXcframework => mobile::stage_ios_xcframework(root, &out_dir, args)?,
        PackageTarget::AndroidAar => mobile::stage_android_aar(root, &out_dir, args)?,
        PackageTarget::HarmonyosHar => mobile::stage_harmonyos_har(root, &out_dir, args)?,
    };
    if !args.dry_run {
        let mut offenders = scan_package_dir_for_web_artifacts(&report.output_path)?;
        for extra in &report.extra_audit_paths {
            offenders.extend(scan_package_dir_for_web_artifacts(extra)?);
        }
        offenders.sort();
        offenders.dedup();
        if !offenders.is_empty() {
            let listed: Vec<String> = offenders.iter().map(|p| p.display().to_string()).collect();
            return Err(format!(
                "原生生产打包产物 `{}` 及关联审计路径检测到禁止的浏览器 DOM/Web 运行时文件: {:?}",
                report.output_path.display(),
                listed
            ));
        }
        let mut preview_audit_paths = Vec::with_capacity(1 + report.extra_audit_paths.len());
        preview_audit_paths.push(report.output_path.as_path());
        for extra in &report.extra_audit_paths {
            preview_audit_paths.push(extra.as_path());
        }
        verify_package_output_no_preview_residue(&preview_audit_paths)?;
    }
    Ok(report)
}

pub(crate) fn run_package(args: &PackageArgs) -> Result<(), String> {
    let root = workspace_root()?;
    let report = execute_package(&root, args)?;

    println!(
        "=== Ironside 应用打包: {} ({}{}) ===",
        report.target.as_str(),
        args.name,
        if report.dry_run { " [DRY-RUN]" } else { "" }
    );
    println!("输出路径: {}", report.output_path.display());

    if !report.sdk_checks.is_empty() {
        println!("\n环境 / SDK 探测:");
        for (tool, ok, detail) in &report.sdk_checks {
            let status = if *ok { "OK  " } else { "MISS" };
            println!("  [{status}] {tool}: {detail}");
        }
    }

    if report.dry_run {
        println!(
            "\n[DRY-RUN] 计划生成 {} 个文件/目录（未写入磁盘）:",
            report.generated_files.len()
        );
    } else {
        println!("\n已生成 {} 个打包文件/目录:", report.generated_files.len());
    }
    for path in &report.generated_files {
        println!("  - {}", path.display());
    }

    if !report.next_steps.is_empty() {
        println!("\n后续构建与签名步骤:");
        for (idx, step) in report.next_steps.iter().enumerate() {
            println!("  {}. {step}", idx + 1);
        }
    }

    Ok(())
}
