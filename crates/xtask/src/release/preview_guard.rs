//! Production zero-preview / zero-devtools residue guard (ADR-0019, ADR-0026).
//!
//! Enforces three invariants without external dependencies:
//! 1. Production facade `ironside-ui` (default features and mobile `--no-default-features
//!    --features bitmap`) never pulls `ironside-devtools`, `ironside-debug`, or preview servers.
//! 2. Layer 1 `ironside-debug` keeps zero external dependencies (`[dependencies]` empty).
//! 3. Staged desktop/mobile release artifacts and manifests contain no `ironside-devtools`,
//!    `IronsidePreviewHost`, or debug-only preview markers (e.g. `NSLocalNetworkUsageDescription`).

use std::fs;
use std::path::{Path, PathBuf};

use super::layering::extract_normal_dep_names;
use super::web_guard::verify_package_no_forbidden_deps;

/// Forbidden devtools / preview crates that must never enter production `ironside-ui` builds.
pub(crate) const FORBIDDEN_PREVIEW_CRATES: &[&str] = &[
    "ironside-devtools",
    "ironside-debug",
    "ironside-preview",
    "ironside-preview-server",
];

/// Forbidden preview / devtools markers in desktop & mobile release manifests and staged files.
pub(crate) const FORBIDDEN_PREVIEW_MANIFEST_MARKERS: &[&str] = &[
    "ironside-devtools",
    "ironside_devtools",
    "IronsidePreviewHost",
    "IronsidePreviewClient",
    "ironside_preview_",
    "IRONSIDE_PREVIEW",
    "NSLocalNetworkUsageDescription",
    "NSBonjourServices",
    "_ironside-preview._tcp",
    "ironside-preview-server",
    "android.permission.CAMERA",
    "ohos.permission.CAMERA",
];

/// Workspace shell release manifests checked during workspace-wide preview zero-residue audits.
const WORKSPACE_RELEASE_MANIFESTS: &[&str] = &[
    "platform-shells/ios/App/Info.plist",
    "platform-shells/android/AndroidManifest.xml",
    "platform-shells/harmonyos/oh-package.json5",
    "platform-shells/harmonyos/build-profile.json5",
    "platform-shells/harmonyos/entry/oh-package.json5",
    "platform-shells/harmonyos/entry/build-profile.json5",
    "platform-shells/embedded/esp32/standalone-esp-idf/Cargo.toml",
];

const AUDITED_MANIFEST_EXTENSIONS: &[&str] = &[
    "plist",
    "xml",
    "json",
    "json5",
    "wxs",
    "desktop",
    "kts",
    "txt",
    "sh",
    "ps1",
    "modulemap",
    "yml",
    "yaml",
];

/// Verifies a `crates/debug/Cargo.toml` string declares zero normal dependencies.
pub(crate) fn verify_debug_crate_zero_deps_toml(cargo_toml: &str) -> Result<(), String> {
    let deps = extract_normal_dep_names(cargo_toml);
    if !deps.is_empty() {
        return Err(format!(
            "Layer 1 `ironside-debug` 必须保持零外部依赖（`[dependencies]` 必须为空），当前检测到: {deps:?}"
        ));
    }
    Ok(())
}

/// Verifies `crates/debug/Cargo.toml` in the workspace has an empty `[dependencies]` table.
pub(crate) fn verify_debug_crate_zero_deps(root: &Path) -> Result<(), String> {
    let manifest_path = root.join("crates/debug/Cargo.toml");
    let content = fs::read_to_string(&manifest_path)
        .map_err(|e| format!("读取 `{}` 失败: {e}", manifest_path.display()))?;
    verify_debug_crate_zero_deps_toml(&content)
}

/// Statically verifies `crates/ui/Cargo.toml` never enables devtools/debug/preview in `default`
/// features and keeps any `ironside-devtools` / `ironside-debug` dependency strictly `optional = true`.
pub(crate) fn verify_ui_cargo_toml_no_default_preview(cargo_toml: &str) -> Result<(), String> {
    let mut section = "";
    let mut in_default_array = false;
    let mut default_buf = String::new();

    for raw_line in cargo_toml.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            in_default_array = false;
            section = line[1..line.len() - 1].trim();
            continue;
        }

        if section == "features" {
            if in_default_array {
                default_buf.push(' ');
                default_buf.push_str(line);
                if line.contains(']') {
                    in_default_array = false;
                }
            } else if let Some((key, val)) = line.split_once('=')
                && key.trim() == "default"
            {
                default_buf.push_str(val.trim());
                if val.contains('[') && !val.contains(']') {
                    in_default_array = true;
                }
            }
        } else if section == "dependencies"
            || (section.starts_with("target.") && section.ends_with(".dependencies"))
        {
            if let Some((key, val)) = line.split_once('=') {
                let dep = key.trim().trim_matches('"').trim_matches('\'');
                if FORBIDDEN_PREVIEW_CRATES.contains(&dep) && !val.contains("optional = true") {
                    return Err(format!(
                        "`crates/ui/Cargo.toml` 的生产依赖 `{dep}` 必须标记 `optional = true`，禁止默认引入"
                    ));
                }
            }
        }
    }

    for forbidden_feat in ["debug", "preview", "ironside-devtools", "ironside-debug"] {
        let quoted = format!("\"{forbidden_feat}\"");
        if default_buf.contains(&quoted) {
            return Err(format!(
                "`crates/ui/Cargo.toml` 的 `default` 特性禁止包含 `{forbidden_feat}`: {default_buf}"
            ));
        }
    }

    Ok(())
}

/// Verifies production `ironside-ui` (default features and minimal mobile `bitmap` features)
/// never pulls `ironside-devtools`, `ironside-debug`, or preview servers.
pub(crate) fn verify_ui_production_no_preview_deps(root: &Path) -> Result<(), String> {
    let ui_manifest = root.join("crates/ui/Cargo.toml");
    let content = fs::read_to_string(&ui_manifest)
        .map_err(|e| format!("读取 `{}` 失败: {e}", ui_manifest.display()))?;
    verify_ui_cargo_toml_no_default_preview(&content)?;

    verify_package_no_forbidden_deps(root, "ironside-ui", &[], FORBIDDEN_PREVIEW_CRATES)?;
    verify_package_no_forbidden_deps(
        root,
        "ironside-ui",
        &["--no-default-features", "--features", "bitmap"],
        FORBIDDEN_PREVIEW_CRATES,
    )?;
    verify_package_no_forbidden_deps(root, "ironside", &[], FORBIDDEN_PREVIEW_CRATES)?;
    verify_package_no_forbidden_deps(
        root,
        "ironside",
        &["--no-default-features", "--features", "bitmap"],
        FORBIDDEN_PREVIEW_CRATES,
    )?;
    Ok(())
}

/// Strips the `"forbidden_deps": [...]` metadata declaration block from structured
/// `artifact-manifest.json` files so audit allowlists/denylists do not trigger false positives.
fn strip_forbidden_deps_audit_block(content: &str) -> String {
    let mut out = String::with_capacity(content.len());
    let mut rest = content;
    while let Some(idx) = rest.find("\"forbidden_deps\"") {
        out.push_str(&rest[..idx]);
        let after_key = &rest[idx..];
        if let Some(open_rel) = after_key.find('[')
            && let Some(close_rel) = after_key[open_rel..].find(']')
        {
            rest = &after_key[open_rel + close_rel + 1..];
            continue;
        }
        out.push_str("\"forbidden_deps\"");
        rest = &after_key["\"forbidden_deps\"".len()..];
    }
    out.push_str(rest);
    out
}

/// Scans a release manifest text for forbidden devtools / preview markers.
pub(crate) fn find_preview_markers_in_manifest(content: &str) -> Vec<&'static str> {
    let sanitized = strip_forbidden_deps_audit_block(content);
    FORBIDDEN_PREVIEW_MANIFEST_MARKERS
        .iter()
        .copied()
        .filter(|marker| sanitized.contains(marker))
        .collect()
}

/// Validates a single release manifest string contains zero devtools / preview residue.
pub(crate) fn verify_release_manifest_no_preview_residue(
    label: &str,
    content: &str,
) -> Result<(), String> {
    let hits = find_preview_markers_in_manifest(content);
    if !hits.is_empty() {
        return Err(format!(
            "Release 清单 `{label}` 检测到禁止的 DevTools / Preview 残留标记: {hits:?}"
        ));
    }
    Ok(())
}

fn is_audited_manifest_file(path: &Path) -> bool {
    if let Some(name) = path.file_name().and_then(|n| n.to_str())
        && matches!(
            name,
            "control" | "Info.plist" | "AndroidManifest.xml" | "Package.swift"
        )
    {
        return true;
    }
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            AUDITED_MANIFEST_EXTENSIONS
                .iter()
                .any(|cand| ext.eq_ignore_ascii_case(cand))
        })
}

/// Recursively scans a staged package output path for forbidden devtools / preview residue
/// in file names and release manifests.
pub(crate) fn scan_package_dir_for_preview_residue(
    path: &Path,
) -> Result<Vec<(PathBuf, Vec<&'static str>)>, String> {
    let mut offenders = Vec::new();
    collect_preview_residue(path, &mut offenders)?;
    offenders.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(offenders)
}

fn collect_preview_residue(
    path: &Path,
    offenders: &mut Vec<(PathBuf, Vec<&'static str>)>,
) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    if path.is_file() {
        let mut hits = Vec::new();
        if let Some(name) = path.file_name().and_then(|n| n.to_str()) {
            for &marker in FORBIDDEN_PREVIEW_MANIFEST_MARKERS {
                if name.contains(marker) && !hits.contains(&marker) {
                    hits.push(marker);
                }
            }
        }
        if is_audited_manifest_file(path)
            && let Ok(content) = fs::read_to_string(path)
        {
            for marker in find_preview_markers_in_manifest(&content) {
                if !hits.contains(&marker) {
                    hits.push(marker);
                }
            }
        }
        if !hits.is_empty() {
            offenders.push((path.to_path_buf(), hits));
        }
        return Ok(());
    }

    let entries = fs::read_dir(path)
        .map_err(|e| format!("扫描打包产物目录 `{}` 失败: {e}", path.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("读取打包目录项失败: {e}"))?;
        collect_preview_residue(&entry.path(), offenders)?;
    }
    Ok(())
}

/// Verifies one or more staged release package output paths contain zero devtools / preview residue.
pub(crate) fn verify_package_output_no_preview_residue(paths: &[&Path]) -> Result<(), String> {
    let mut offenders = Vec::new();
    for &path in paths {
        offenders.extend(scan_package_dir_for_preview_residue(path)?);
    }
    offenders.sort_by(|a, b| a.0.cmp(&b.0));
    offenders.dedup_by(|a, b| a.0 == b.0);
    if !offenders.is_empty() {
        let details: Vec<String> = offenders
            .iter()
            .map(|(p, markers)| format!("{} ({markers:?})", p.display()))
            .collect();
        return Err(format!(
            "Release 产物检测到禁止的 DevTools / Preview 残留: {}",
            details.join(", ")
        ));
    }
    Ok(())
}

/// Runs the complete workspace preview zero-residue audit:
/// - Layer 1 `ironside-debug` zero external dependencies;
/// - Production `ironside-ui` (default and mobile `bitmap`) zero `ironside-devtools` / preview deps;
/// - Workspace mobile release manifests zero preview / local-network debug markers.
pub(crate) fn audit_preview_zero_residue(root: &Path) -> Result<(), String> {
    verify_debug_crate_zero_deps(root)?;
    verify_ui_production_no_preview_deps(root)?;

    for rel in WORKSPACE_RELEASE_MANIFESTS {
        let path = root.join(rel);
        if path.is_file() {
            let content = fs::read_to_string(&path)
                .map_err(|e| format!("读取 Release 清单 `{}` 失败: {e}", path.display()))?;
            verify_release_manifest_no_preview_residue(rel, &content)?;
        }
    }

    Ok(())
}
