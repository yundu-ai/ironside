//! Six-platform compile-time `Platform Slice` zero-cross-contamination audit (ADR-0043 / Ticket 06).
//!
//! Verifies via `cargo tree --target <triple> --edges normal --locked` and release symbol lists
//! that each of the 6 native production targets compiles strictly within its own Platform Slice:
//! - iOS: zero Android / HarmonyOS / Desktop / Terminal / Software / Plugin / Protocol / Web deps
//! - Android: zero Apple / HarmonyOS / Desktop / Terminal / Software / Plugin / Protocol / Web deps
//! - HarmonyOS: zero Apple / Android / Desktop / Terminal / Software / Plugin / Protocol / Web deps
//! - macOS / Linux / Windows: zero mobile bridge or foreign desktop OS bindings

use std::path::Path;
use std::process::Command;

use super::web_guard::line_references_crate;

/// Specification of one production Platform Slice target audit.
pub(crate) struct PlatformSliceAuditSpec {
    pub name: &'static str,
    pub target_triple: &'static str,
    pub cargo_extra_args: &'static [&'static str],
    pub forbidden_deps: &'static [&'static str],
    #[cfg_attr(not(test), allow(dead_code))]
    pub forbidden_symbols: &'static [&'static str],
}

const SLICE_SPECS: &[PlatformSliceAuditSpec] = &[
    PlatformSliceAuditSpec {
        name: "ios",
        target_triple: "aarch64-apple-ios",
        cargo_extra_args: &[
            "--no-default-features",
            "--features",
            "bitmap,mobile-bridge",
        ],
        forbidden_deps: &[
            "winit",
            "crossterm",
            "arboard",
            "rfd",
            "muda",
            "tray-icon",
            "ironside-render-embedded",
            "ironside-render-software",
            "ironside-render-terminal",
            "ironside-plugins",
            "ironside-protocol",
            "ironside-devtools",
            "ironside-debug",
            "windows-sys",
            "x11rb",
            "wayland-client",
            "web-sys",
            "wasm-bindgen",
            "js-sys",
            "wry",
        ],
        forbidden_symbols: &[
            "discover_android_system_font_paths",
            "discover_harmonyos_system_font_paths",
            "map_android_motion_action",
            "map_harmony_touch_type",
            "ironside_preview_",
        ],
    },
    PlatformSliceAuditSpec {
        name: "android",
        target_triple: "aarch64-linux-android",
        cargo_extra_args: &[
            "--no-default-features",
            "--features",
            "bitmap,mobile-bridge",
        ],
        forbidden_deps: &[
            "winit",
            "crossterm",
            "arboard",
            "rfd",
            "muda",
            "tray-icon",
            "objc2",
            "objc2-app-kit",
            "ironside-render-embedded",
            "ironside-render-software",
            "ironside-render-terminal",
            "ironside-plugins",
            "ironside-protocol",
            "ironside-devtools",
            "ironside-debug",
            "windows-sys",
            "x11rb",
            "wayland-client",
            "web-sys",
            "wasm-bindgen",
            "js-sys",
            "wry",
        ],
        forbidden_symbols: &[
            "discover_harmonyos_system_font_paths",
            "map_harmony_touch_type",
            "ironside_preview_",
        ],
    },
    PlatformSliceAuditSpec {
        name: "harmonyos",
        target_triple: "aarch64-unknown-linux-ohos",
        cargo_extra_args: &[
            "--no-default-features",
            "--features",
            "bitmap,mobile-bridge",
        ],
        forbidden_deps: &[
            "winit",
            "crossterm",
            "arboard",
            "rfd",
            "muda",
            "tray-icon",
            "objc2",
            "objc2-app-kit",
            "ironside-render-embedded",
            "ironside-render-software",
            "ironside-render-terminal",
            "ironside-plugins",
            "ironside-protocol",
            "ironside-devtools",
            "ironside-debug",
            "windows-sys",
            "x11rb",
            "wayland-client",
            "web-sys",
            "wasm-bindgen",
            "js-sys",
            "wry",
        ],
        forbidden_symbols: &[
            "discover_android_system_font_paths",
            "map_android_motion_action",
            "ironside_preview_",
        ],
    },
    PlatformSliceAuditSpec {
        name: "macos",
        target_triple: "aarch64-apple-darwin",
        cargo_extra_args: &[],
        forbidden_deps: &[
            "windows-sys",
            "x11rb",
            "wayland-client",
            "web-sys",
            "wasm-bindgen",
            "ironside-devtools",
            "ironside-debug",
            "ironside-render-embedded",
        ],
        forbidden_symbols: &[
            "discover_android_system_font_paths",
            "discover_harmonyos_system_font_paths",
            "ironside_app_create_todo",
            "ironside_preview_",
        ],
    },
    PlatformSliceAuditSpec {
        name: "linux",
        target_triple: "x86_64-unknown-linux-gnu",
        cargo_extra_args: &[],
        forbidden_deps: &[
            "objc2",
            "objc2-app-kit",
            "windows-sys",
            "web-sys",
            "wasm-bindgen",
            "ironside-devtools",
            "ironside-debug",
            "ironside-render-embedded",
        ],
        forbidden_symbols: &[
            "discover_android_system_font_paths",
            "discover_harmonyos_system_font_paths",
            "ironside_app_create_todo",
            "ironside_preview_",
        ],
    },
    PlatformSliceAuditSpec {
        name: "windows",
        target_triple: "x86_64-pc-windows-msvc",
        cargo_extra_args: &[],
        forbidden_deps: &[
            "objc2",
            "objc2-app-kit",
            "x11rb",
            "wayland-client",
            "web-sys",
            "wasm-bindgen",
            "ironside-devtools",
            "ironside-debug",
            "ironside-render-embedded",
        ],
        forbidden_symbols: &[
            "discover_android_system_font_paths",
            "discover_harmonyos_system_font_paths",
            "ironside_app_create_todo",
            "ironside_preview_",
        ],
    },
];

/// Audits a `cargo tree` text output against a target's forbidden crate list using exact crate
/// token boundaries (`line_references_crate`) to eliminate prefix/suffix false positives.
pub(crate) fn verify_tree_output_no_slice_leak(
    target_name: &str,
    tree_output: &str,
    forbidden: &[&str],
) -> Result<(), String> {
    let mut hits = Vec::new();
    for line in tree_output.lines() {
        for &dep in forbidden {
            if line_references_crate(line, dep) && !hits.contains(&dep) {
                hits.push(dep);
            }
        }
    }
    if !hits.is_empty() {
        return Err(format!(
            "Platform Slice `{target_name}` 检测到跨平台/非预期依赖串台: {hits:?}"
        ));
    }
    Ok(())
}

/// Audits a symbol dump (e.g. from `nm` / `llvm-nm`) against a target's forbidden symbol markers.
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) fn verify_symbol_dump_no_slice_leak(
    target_name: &str,
    symbols: &str,
    forbidden: &[&str],
) -> Result<(), String> {
    let mut hits = Vec::new();
    for &sym in forbidden {
        if symbols.contains(sym) {
            hits.push(sym);
        }
    }
    if !hits.is_empty() {
        return Err(format!(
            "Platform Slice `{target_name}` Release 产物检测到跨平台/预览符号泄漏: {hits:?}"
        ));
    }
    Ok(())
}

fn run_slice_tree_audit(
    root: &Path,
    package: &str,
    label: &str,
    target_triple: &str,
    extra_args: &[&str],
    forbidden: &[&str],
) -> Result<(), String> {
    let mut cmd = Command::new("cargo");
    cmd.current_dir(root).args([
        "tree",
        "-p",
        package,
        "--target",
        target_triple,
        "--edges",
        "normal",
        "--locked",
    ]);
    cmd.args(extra_args);
    let out = cmd.output().map_err(|e| {
        format!("执行 `cargo tree -p {package} --target {target_triple}` 失败: {e}")
    })?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!(
            "`cargo tree -p {package} --target {target_triple}` 退出码非零:\n{stderr}"
        ));
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    verify_tree_output_no_slice_leak(label, &stdout, forbidden)
}

/// Runs the six-platform `Platform Slice` dependency tree audit for `ironside-ui`.
pub(crate) fn audit_six_platform_slices(root: &Path) -> Result<(), String> {
    for spec in SLICE_SPECS {
        run_slice_tree_audit(
            root,
            "ironside-ui",
            spec.name,
            spec.target_triple,
            spec.cargo_extra_args,
            spec.forbidden_deps,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slice_guard_catches_cross_platform_dep_and_symbol_leaks() {
        let clean_ios = "ironside-ui v0.6.0\n├── ironside-core v0.6.0\n├── foo-rfd v0.1.0\n└── ironside-render-gpu v0.6.0\n";
        assert!(
            verify_tree_output_no_slice_leak("ios", clean_ios, SLICE_SPECS[0].forbidden_deps)
                .is_ok()
        );

        let leaky_ios = "ironside-ui v0.6.0\n├── ironside-render-terminal v0.6.0\n├── crossterm v0.28.1\n├── arboard v3.4.0\n├── rfd v0.15.0\n├── muda v0.17.0\n├── tray-icon v0.21.0\n└── winit v0.30.0\n";
        let err = verify_tree_output_no_slice_leak("ios", leaky_ios, SLICE_SPECS[0].forbidden_deps)
            .unwrap_err();
        for expected in [
            "ironside-render-terminal",
            "crossterm",
            "arboard",
            "rfd",
            "muda",
            "tray-icon",
            "winit",
        ] {
            assert!(err.contains(expected), "missing {expected} in err: {err}");
        }

        assert!(
            verify_symbol_dump_no_slice_leak(
                "ios",
                "T _ironside_app_render_frame\n",
                SLICE_SPECS[0].forbidden_symbols
            )
            .is_ok()
        );
        let sym_err = verify_symbol_dump_no_slice_leak(
            "ios",
            "T _discover_android_system_font_paths\nT _ironside_preview_render\n",
            SLICE_SPECS[0].forbidden_symbols,
        )
        .unwrap_err();
        assert!(sym_err.contains("discover_android_system_font_paths"));
        assert!(sym_err.contains("ironside_preview_"));
    }
}
