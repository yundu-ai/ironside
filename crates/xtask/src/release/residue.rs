//! Release-artifact zero-residue guard verifying `ironside-debug` is neither linked nor
//! present as symbols/strings when the `debug` feature is disabled (ADR-0019 §2).

use std::fs;
use std::io::Read;
use std::path::Path;
use std::process::Command;

use super::web_guard::line_references_crate;

/// Forbidden debug-runtime, preview-host, and dev hot-reload symbols/markers that must not leak
/// into production release builds (ADR-0019 §2 / ADR-0038 §2).
pub(crate) const FORBIDDEN_DEBUG_MARKERS: &[&str] = &[
    "ironside_debug::",
    "ironside-debug",
    "IRONSIDE_DEBUG",
    "DebugRingBuffer",
    "flush_to_sinks",
    "ironside_devtools::",
    "IronsidePreviewHost",
    "IRONSIDE_PREVIEW",
    "HotPatchTable",
    "HotPatchableComponent",
    "AssetHotReloader",
    "IRONSIDE_HOT_RELOAD",
    "hot_reload::",
];

/// Result of checking a package's release dependency graph for `ironside-debug` linkage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ResidueCheckReport {
    pub(crate) package: String,
    pub(crate) offending_tree_lines: Vec<String>,
}

impl ResidueCheckReport {
    pub(crate) fn is_clean(&self) -> bool {
        self.offending_tree_lines.is_empty()
    }
}

/// Scans `cargo tree` output lines and returns every line referencing forbidden dev-only crates
/// (`ironside-debug`, `ironside-devtools`, `ironside-testing`).
pub(crate) fn find_debug_in_cargo_tree(tree_output: &str) -> Vec<String> {
    tree_output
        .lines()
        .filter(|line| {
            line_references_crate(line, "ironside-debug")
                || line_references_crate(line, "ironside-devtools")
                || line_references_crate(line, "ironside-testing")
        })
        .map(|line| line.trim().to_string())
        .collect()
}

/// Verifies `crates/ui/Cargo.toml` keeps `hot-reload` and `debug` strictly opt-in (excluded from
/// default features) and that default production dependency trees remain completely clean.
pub(crate) fn verify_hot_reload_opt_in_only(root: &Path) -> Result<(), String> {
    let manifest_path = root.join("crates/ui/Cargo.toml");
    let content = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("读取 `{}` 失败: {e}", manifest_path.display()))?;
    for line in content.lines() {
        let trimmed = line.split('#').next().unwrap_or("").trim();
        if trimmed.starts_with("default") && trimmed.contains('=') {
            for forbidden in ["hot-reload", "debug", "wasm-debug-host"] {
                if trimmed.contains(forbidden) {
                    return Err(format!(
                        "`crates/ui/Cargo.toml` default features 不允许启用 `{forbidden}`: {trimmed}"
                    ));
                }
            }
        }
    }
    let report = verify_package_no_debug_dep(root, "ironside-ui")?;
    if !report.is_clean() {
        return Err(format!(
            "默认生产依赖树检测到开发态残留:\n  - {}",
            report.offending_tree_lines.join("\n  - ")
        ));
    }
    Ok(())
}

/// Scans raw binary or symbol-dump bytes for forbidden `ironside-debug` markers using zero deps.
pub(crate) fn scan_bytes_for_debug_residue(bytes: &[u8]) -> Vec<&'static str> {
    let mut hits = Vec::new();
    for &marker in FORBIDDEN_DEBUG_MARKERS {
        let needle = marker.as_bytes();
        if !needle.is_empty() && bytes.windows(needle.len()).any(|w| w == needle) {
            hits.push(marker);
        }
    }
    hits
}

/// Scans an on-disk compiled release artifact in bounded chunks for any forbidden
/// `ironside-debug` markers without loading large binaries entirely into memory.
pub(crate) fn verify_binary_no_debug_residue(
    binary_path: &Path,
) -> Result<Vec<&'static str>, String> {
    let mut file = fs::File::open(binary_path)
        .map_err(|e| format!("读取 release 产物 `{}` 失败: {e}", binary_path.display()))?;
    let max_marker_len = FORBIDDEN_DEBUG_MARKERS
        .iter()
        .map(|m| m.len())
        .max()
        .unwrap_or(0);
    let overlap = max_marker_len.saturating_sub(1);
    const CHUNK_SIZE: usize = 1024 * 1024;
    let mut buf = vec![0u8; overlap + CHUNK_SIZE];
    let mut carry = 0usize;

    loop {
        let read = file
            .read(&mut buf[carry..])
            .map_err(|e| format!("读取 release 产物 `{}` 失败: {e}", binary_path.display()))?;
        if read == 0 {
            break;
        }
        let valid_len = carry + read;
        let hits = scan_bytes_for_debug_residue(&buf[..valid_len]);
        if !hits.is_empty() {
            return Err(format!(
                "release 产物 `{}` 检测到调试残留符号/字符串: {:?}",
                binary_path.display(),
                hits
            ));
        }
        if overlap > 0 {
            let keep = valid_len.min(overlap);
            let start = valid_len - keep;
            buf.copy_within(start..valid_len, 0);
            carry = keep;
        }
    }

    Ok(Vec::new())
}

/// Verifies via `cargo tree --edges normal` that `package` does not link `ironside-debug`
/// under default features (when `debug` feature is off).
pub(crate) fn verify_package_no_debug_dep(
    root: &Path,
    package: &str,
) -> Result<ResidueCheckReport, String> {
    let output = Command::new("cargo")
        .args([
            "tree",
            "-p",
            package,
            "--edges",
            "normal",
            "--no-dedupe",
            "--locked",
        ])
        .current_dir(root)
        .output()
        .map_err(|e| format!("执行 `cargo tree -p {package}` 失败: {e}"))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("`cargo tree -p {package}` 失败: {stderr}"));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let offending_tree_lines = find_debug_in_cargo_tree(&stdout);
    let report = ResidueCheckReport {
        package: package.to_string(),
        offending_tree_lines,
    };

    if !report.is_clean() {
        return Err(format!(
            "包 `{package}` 在关闭 `debug` feature 时仍链接了 `ironside-debug`: {:?}",
            report.offending_tree_lines
        ));
    }

    Ok(report)
}

/// Checks all default-release library crates to ensure `ironside-debug` is never linked by default.
pub(crate) fn verify_workspace_release_residue(root: &Path) -> Result<(), String> {
    const RELEASE_PACKAGES: &[&str] = &[
        "ironside-reactivity",
        "ironside-core",
        "ironside-kernel",
        "ironside-engine",
        "ironside-render-embedded",
        "ironside-render-software",
        "ironside-widget",
        "ironside-protocol",
        "ironside",
    ];
    for pkg in RELEASE_PACKAGES {
        verify_package_no_debug_dep(root, pkg)?;
    }
    Ok(())
}
