//! Mobile & HarmonyOS packaging workflows (`ios-xcframework`, `android-aar`, `harmonyos-har`).

mod android;
mod harmonyos;
mod ios;

#[cfg(test)]
mod tests;

use std::env;
use std::fs;
use std::path::{Path, PathBuf};

use crate::release::residue::verify_binary_no_debug_residue;

use super::PackageArgs;

pub(crate) use android::stage_android_aar;
pub(crate) use harmonyos::stage_harmonyos_har;
pub(crate) use ios::stage_ios_xcframework;

/// Audits any prebuilt native binaries found among `candidates` for zero `ironside-debug` residue.
/// Returns `"verified"` only when at least one real binary was scanned and passed; otherwise
/// honestly reports `"pending_binary_build"`.
pub(super) fn audit_prebuilt_mobile_binaries(
    candidates: &[PathBuf],
    dry_run: bool,
) -> Result<&'static str, String> {
    if dry_run {
        return Ok("pending_binary_build");
    }
    let mut scanned = false;
    for path in candidates {
        if path.is_file() {
            verify_binary_no_debug_residue(path)?;
            scanned = true;
        }
    }
    Ok(if scanned {
        "verified"
    } else {
        "pending_binary_build"
    })
}

pub(super) fn probe_env_dir(var: &str) -> (bool, String) {
    match env::var(var) {
        Ok(val) if !val.trim().is_empty() => {
            if Path::new(&val).exists() {
                (true, val)
            } else {
                (false, format!("{val} (path does not exist)"))
            }
        }
        _ => (false, format!("{var} is not set")),
    }
}

pub(super) fn probe_script(root: &Path, rel: &str) -> (bool, String) {
    if root.join(rel).is_file() {
        (true, rel.to_string())
    } else {
        (false, format!("{rel} not found"))
    }
}

pub(super) fn copy_if_present(
    src: &Path,
    dst: &Path,
    dry_run: bool,
    out: &mut Vec<PathBuf>,
) -> Result<(), String> {
    if !src.is_file() {
        return Err(format!("缺少移动端原生桥接模板文件: {}", src.display()));
    }
    if !dry_run {
        if let Some(parent) = dst.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("创建目录 `{}` 失败: {e}", parent.display()))?;
        }
        fs::copy(src, dst)
            .map_err(|e| format!("复制 `{}` -> `{}` 失败: {e}", src.display(), dst.display()))?;
    }
    out.push(dst.to_path_buf());
    Ok(())
}

pub(super) fn relative_staged_list(stage: &Path, generated: &[PathBuf]) -> Vec<String> {
    generated
        .iter()
        .map(|p| {
            p.strip_prefix(stage)
                .unwrap_or(p)
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect()
}

pub(super) fn format_build_steps(
    target: &str,
    args: &PackageArgs,
    sdk_checks: &[(String, bool, String)],
    steps: &[String],
) -> String {
    let mut out = format!(
        "Ironside Mobile Packaging Plan ({target})\n\
         App: {} ({}) v{}\n\
         Binary/Library: {}\n\n\
         Detected SDK Status:\n",
        args.name, args.bundle_id, args.version, args.bin
    );
    for (tool, ok, detail) in sdk_checks {
        let tag = if *ok { "OK" } else { "MISSING" };
        out.push_str(&format!("  - [{tag}] {tool}: {detail}\n"));
    }
    out.push_str("\nBuild & Link Steps:\n");
    for (idx, step) in steps.iter().enumerate() {
        out.push_str(&format!("  {}. {step}\n", idx + 1));
    }
    out
}
