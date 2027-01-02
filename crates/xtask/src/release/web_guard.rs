//! Single authoritative production zero Web-DOM / zero WebView & mobile zero-`winit` guard
//! (ADR-0024 §1, ADR-0026 §2).
//!
//! Ensures six native production targets never pull browser DOM / WebView crates into their
//! dependency graphs, mobile minimal builds never pull `winit`, and staged application packages
//! never ship `.html`/`.css`/`.js`/`.wasm` browser runtime glue.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

/// Authoritative 8 forbidden browser DOM / WebView crates that must never enter native production builds.
pub(crate) const FORBIDDEN_WEB_DOM_CRATES: &[&str] = &[
    "web-sys",
    "wasm-bindgen",
    "wasm-bindgen-futures",
    "js-sys",
    "wry",
    "webkit2gtk",
    "webview2-com",
    "tauri-runtime-wry",
];

/// Forbidden crates for minimal mobile / HarmonyOS native builds (8 Web DOM/WebView crates + `winit`).
pub(crate) const MOBILE_FORBIDDEN_CRATES: &[&str] = &[
    "web-sys",
    "wasm-bindgen",
    "wasm-bindgen-futures",
    "js-sys",
    "wry",
    "webkit2gtk",
    "webview2-com",
    "tauri-runtime-wry",
    "winit",
];

/// Forbidden browser-runtime artifact extensions in native six-platform staged package outputs.
pub(crate) const FORBIDDEN_WEB_ARTIFACT_EXTENSIONS: &[&str] =
    &["html", "htm", "css", "js", "mjs", "cjs", "wasm"];

fn is_crate_ident_char(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_')
}

/// Checks whether a `cargo tree` output line references `crate_name` as an exact crate token
/// (`<non-ident-or-start><crate_name> v<digit>`), preventing false positives such as
/// `foo-wry v0.1.0` matching `wry`.
pub(crate) fn line_references_crate(line: &str, crate_name: &str) -> bool {
    let needle = format!("{crate_name} v");
    let mut search_start = 0usize;
    while let Some(rel_idx) = line[search_start..].find(&needle) {
        let abs_idx = search_start + rel_idx;
        let valid_prefix = line[..abs_idx]
            .chars()
            .next_back()
            .is_none_or(|prev| !is_crate_ident_char(prev));
        let after = &line[abs_idx + needle.len()..];
        let valid_version = after.chars().next().is_some_and(|c| c.is_ascii_digit());
        if valid_prefix && valid_version {
            return true;
        }
        let step = line[abs_idx..].chars().next().map_or(1, char::len_utf8);
        search_start = abs_idx + step;
    }
    false
}

/// Scans `cargo tree` output lines and returns lines matching any crate in `forbidden` using
/// exact crate token boundary matching.
pub(crate) fn find_forbidden_crates_in_cargo_tree(
    tree_output: &str,
    forbidden: &[&str],
) -> Vec<String> {
    tree_output
        .lines()
        .filter(|line| {
            forbidden
                .iter()
                .any(|crate_name| line_references_crate(line, crate_name))
        })
        .map(|line| line.trim().to_string())
        .collect()
}

/// Scans `cargo tree` output lines and returns lines referencing forbidden Web DOM / WebView deps.
#[cfg(test)]
pub(crate) fn find_forbidden_web_deps_in_cargo_tree(tree_output: &str) -> Vec<String> {
    find_forbidden_crates_in_cargo_tree(tree_output, FORBIDDEN_WEB_DOM_CRATES)
}

/// Recursively scans a staged native package output path for forbidden browser runtime artifacts.
pub(crate) fn scan_package_dir_for_web_artifacts(path: &Path) -> Result<Vec<PathBuf>, String> {
    let mut offenders = Vec::new();
    collect_web_artifacts(path, &mut offenders)?;
    offenders.sort();
    Ok(offenders)
}

fn collect_web_artifacts(path: &Path, offenders: &mut Vec<PathBuf>) -> Result<(), String> {
    if !path.exists() {
        return Ok(());
    }
    if path.is_file() {
        if has_forbidden_web_extension(path) {
            offenders.push(path.to_path_buf());
        }
        return Ok(());
    }
    let entries = fs::read_dir(path)
        .map_err(|e| format!("扫描打包产物目录 `{}` 失败: {e}", path.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("读取打包目录项失败: {e}"))?;
        collect_web_artifacts(&entry.path(), offenders)?;
    }
    Ok(())
}

fn has_forbidden_web_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            FORBIDDEN_WEB_ARTIFACT_EXTENSIONS
                .iter()
                .any(|forbidden| ext.eq_ignore_ascii_case(forbidden))
        })
}

/// Verifies a staged native package output contains zero browser runtime files.
#[cfg(test)]
pub(crate) fn verify_package_output_no_web_artifacts(path: &Path) -> Result<(), String> {
    let offenders = scan_package_dir_for_web_artifacts(path)?;
    if !offenders.is_empty() {
        let listed: Vec<String> = offenders.iter().map(|p| p.display().to_string()).collect();
        return Err(format!(
            "原生生产打包产物 `{}` 检测到禁止的浏览器 DOM/Web 运行时文件: {:?}",
            path.display(),
            listed
        ));
    }
    Ok(())
}

/// Verifies via `cargo tree --edges normal` that `package` (with optional extra Cargo flags)
/// contains none of the crates listed in `forbidden`.
pub(crate) fn verify_package_no_forbidden_deps(
    root: &Path,
    package: &str,
    extra_args: &[&str],
    forbidden: &[&str],
) -> Result<(), String> {
    let mut args = vec!["tree", "-p", package, "--edges", "normal", "--locked"];
    args.extend_from_slice(extra_args);
    let output = Command::new("cargo")
        .args(&args)
        .current_dir(root)
        .output()
        .map_err(|e| format!("执行 `cargo {}` 失败: {e}", args.join(" ")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("`cargo {}` 失败: {stderr}", args.join(" ")));
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let offenders = find_forbidden_crates_in_cargo_tree(&stdout, forbidden);
    if !offenders.is_empty() {
        return Err(format!(
            "包 `{package}` ({:?}) 在生产构建中检测到禁止依赖 ({forbidden:?}): {:?}",
            extra_args, offenders
        ));
    }
    Ok(())
}

/// Enforces that minimal mobile / HarmonyOS builds (`ironside-platform --no-default-features`,
/// `ironside-ui --no-default-features --features bitmap`, and
/// `ironside --no-default-features --features bitmap`) contain zero `winit`, zero `accesskit`
/// (for `ironside`), and zero Web DOM/WebView deps.
pub(crate) fn verify_mobile_zero_winit(root: &Path) -> Result<(), String> {
    verify_package_no_forbidden_deps(
        root,
        "ironside-platform",
        &["--no-default-features"],
        MOBILE_FORBIDDEN_CRATES,
    )?;
    verify_package_no_forbidden_deps(
        root,
        "ironside-ui",
        &["--no-default-features", "--features", "bitmap"],
        MOBILE_FORBIDDEN_CRATES,
    )?;
    let mut facade_forbidden = MOBILE_FORBIDDEN_CRATES.to_vec();
    facade_forbidden.push("accesskit");
    verify_package_no_forbidden_deps(
        root,
        "ironside",
        &["--no-default-features", "--features", "bitmap"],
        &facade_forbidden,
    )?;
    Ok(())
}

/// Audits all production native packages (including default desktop and minimal mobile/OHOS
/// configurations) to guarantee zero Web DOM / WebView dependencies and mobile zero `winit`
/// (ADR-0024 §1, ADR-0026 §2).
pub(crate) fn verify_workspace_no_web_dom_deps(root: &Path) -> Result<(), String> {
    const CHECKS: &[(&str, &[&str])] = &[
        ("ironside-reactivity", &[]),
        ("ironside-core", &[]),
        ("ironside-kernel", &[]),
        ("ironside-engine", &[]),
        ("ironside-platform", &[]),
        ("ironside-render-embedded", &[]),
        ("ironside-render-gpu", &[]),
        ("ironside-render-software", &[]),
        ("ironside-render-terminal", &[]),
        ("ironside-widget", &[]),
        ("ironside-protocol", &[]),
        ("ironside-updater", &[]),
        ("ironside", &[]),
        ("ironside-ui", &[]),
        ("ironside-devtools", &[]),
        ("ironside-cli", &[]),
    ];

    for &(pkg, extra_args) in CHECKS {
        verify_package_no_forbidden_deps(root, pkg, extra_args, FORBIDDEN_WEB_DOM_CRATES)?;
    }
    verify_mobile_zero_winit(root)?;
    Ok(())
}
