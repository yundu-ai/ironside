//! Tiered platform governance, no-stub policy, workspace hygiene, and single-source metadata
//! guard (ADR-0046, ADR-0052, ADR-0053).
//!
//! Enforces four zero-dependency invariants during `xtask audit` and `cargo release`:
//! 1. ESP32 `compile_error!` firmware templates cannot be marked `Verified` in `FEATURE_MATRIX.md`,
//!    and `FEATURE_MATRIX.md` must declare orthogonal Tier 1 / Tier 2 / Tier 3 commitments.
//! 2. Non-Apple GPU hardware media modules (`linux_dmabuf.rs`, `windows_dxgi.rs`, `android_ahb.rs`)
//!    must not contain bare-`Option` zero-copy `None` placeholder stubs, and `FEATURE_MATRIX.md`
//!    must label them as `Explicit Upload Fallback`.
//! 3. Root `Cargo.toml` `[workspace.dependencies]` must contain zero unused `ironside-*` entries.
//! 4. `docs/STABILITY.md` publishable and `publish = false` crate lists must match Cargo workspace
//!    member manifests 1:1.

pub(crate) mod no_stub;
pub(crate) mod workspace_meta;

#[cfg(test)]
mod tests;

use std::fs;
use std::path::Path;

const NON_APPLE_GPU_MEDIA_MODULES: &[&str] = &[
    "crates/render/gpu/src/image/linux_dmabuf.rs",
    "crates/render/gpu/src/image/windows_dxgi.rs",
    "crates/render/gpu/src/image/android_ahb.rs",
];

/// Runs the complete governance, no-stub, workspace hygiene, and metadata consistency audit.
pub(crate) fn audit_governance_and_no_stub(root: &Path) -> Result<(), String> {
    let matrix_path = root.join("FEATURE_MATRIX.md");
    let matrix_text = fs::read_to_string(&matrix_path)
        .map_err(|e| format!("读取 `{}` 失败: {e}", matrix_path.display()))?;

    let esp32_stubs = no_stub::find_esp32_compile_error_files(root)?;
    no_stub::verify_matrix_no_stub_and_tiers(&matrix_text, &esp32_stubs)?;

    for rel in NON_APPLE_GPU_MEDIA_MODULES {
        let path = root.join(rel);
        let src = fs::read_to_string(&path)
            .map_err(|e| format!("读取 `{}` 失败: {e}", path.display()))?;
        no_stub::verify_gpu_media_fallback_source(rel, &src)?;
    }

    let root_toml_path = root.join("Cargo.toml");
    let root_toml = fs::read_to_string(&root_toml_path)
        .map_err(|e| format!("读取 `{}` 失败: {e}", root_toml_path.display()))?;
    let member_paths = workspace_meta::expand_workspace_member_manifests(root, &root_toml)?;
    let mut member_contents = Vec::with_capacity(member_paths.len());
    for path in &member_paths {
        let content =
            fs::read_to_string(path).map_err(|e| format!("读取 `{}` 失败: {e}", path.display()))?;
        member_contents.push((path.display().to_string(), content));
    }
    let member_refs: Vec<(&str, &str)> = member_contents
        .iter()
        .map(|(p, c)| (p.as_str(), c.as_str()))
        .collect();
    workspace_meta::verify_no_unused_workspace_internal_deps(&root_toml, &member_refs)?;

    let (publishable, private) = workspace_meta::collect_workspace_publish_lists(&member_refs)?;
    let stability_path = root.join("docs/STABILITY.md");
    let stability_text = fs::read_to_string(&stability_path)
        .map_err(|e| format!("读取 `{}` 失败: {e}", stability_path.display()))?;
    workspace_meta::verify_stability_contract(&stability_text, &publishable, &private)?;

    Ok(())
}

/// Splits a pipe-delimited Markdown table row into trimmed cells.
pub(super) fn split_markdown_row(line: &str) -> Vec<&str> {
    let trimmed = line.trim();
    if !trimmed.starts_with('|') {
        return Vec::new();
    }
    trimmed
        .trim_matches('|')
        .split('|')
        .map(str::trim)
        .collect()
}
