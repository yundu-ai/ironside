//! Minimal mobile `Platform Slice` transitive dependency count measurement for `xtask budget`
//! (ADR-0043).

use std::collections::BTreeSet;
use std::path::Path;
use std::process::Command;

pub(crate) const MINIMAL_SLICE_PACKAGE: &str = "ironside-ui";
pub(crate) const MINIMAL_SLICE_TARGET: &str = "aarch64-apple-ios";
pub(crate) const MINIMAL_SLICE_FEATURES: &str = "bitmap,mobile-bridge";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MinimalSliceDepAudit {
    pub(crate) package: &'static str,
    pub(crate) target: &'static str,
    pub(crate) features: &'static str,
    pub(crate) transitive_crates: Option<usize>,
    pub(crate) desktop_default_crates: Option<usize>,
}

impl MinimalSliceDepAudit {
    pub(crate) fn pruned_crates(&self) -> Option<usize> {
        let min = self.transitive_crates?;
        let desktop = self.desktop_default_crates?;
        Some(desktop.saturating_sub(min))
    }
}

/// Counts unique `name vX.Y.Z` crate entries in `cargo tree --prefix none` output.
pub(crate) fn count_unique_crates_from_tree(tree_output: &str) -> usize {
    let mut seen = BTreeSet::new();
    for line in tree_output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut parts = trimmed.split_whitespace();
        let Some(name) = parts.next() else {
            continue;
        };
        let Some(ver) = parts.next() else {
            continue;
        };
        if ver.starts_with('v') && ver.as_bytes().get(1).is_some_and(u8::is_ascii_digit) {
            seen.insert(format!("{name} {ver}"));
        }
    }
    seen.len()
}

fn run_tree_count(root: &Path, args: &[&str]) -> Option<usize> {
    let out = Command::new("cargo")
        .current_dir(root)
        .args(args)
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let stdout = String::from_utf8_lossy(&out.stdout);
    Some(count_unique_crates_from_tree(&stdout))
}

/// Measures the exact transitive crate count of the minimal mobile slice
/// (`ironside-ui --target aarch64-apple-ios --no-default-features --features bitmap,mobile-bridge`)
/// alongside the default desktop dependency count for transparent pruning delta reporting.
pub(crate) fn measure_minimal_slice_deps(root: &Path) -> MinimalSliceDepAudit {
    let transitive_crates = run_tree_count(
        root,
        &[
            "tree",
            "-p",
            MINIMAL_SLICE_PACKAGE,
            "--target",
            MINIMAL_SLICE_TARGET,
            "--no-default-features",
            "--features",
            MINIMAL_SLICE_FEATURES,
            "--edges",
            "normal",
            "--prefix",
            "none",
            "--locked",
        ],
    );
    let desktop_default_crates = run_tree_count(
        root,
        &[
            "tree",
            "-p",
            MINIMAL_SLICE_PACKAGE,
            "--edges",
            "normal",
            "--prefix",
            "none",
            "--locked",
        ],
    );
    MinimalSliceDepAudit {
        package: MINIMAL_SLICE_PACKAGE,
        target: MINIMAL_SLICE_TARGET,
        features: MINIMAL_SLICE_FEATURES,
        transitive_crates,
        desktop_default_crates,
    }
}

pub(crate) fn format_minimal_slice_json(audit: &MinimalSliceDepAudit) -> String {
    let min_json = audit
        .transitive_crates
        .map_or_else(|| "null".to_string(), |n| n.to_string());
    let desk_json = audit
        .desktop_default_crates
        .map_or_else(|| "null".to_string(), |n| n.to_string());
    let pruned_json = audit
        .pruned_crates()
        .map_or_else(|| "null".to_string(), |n| n.to_string());
    format!(
        "{{\"package\":\"{}\",\"target\":\"{}\",\"features\":\"{}\",\"transitive_crates\":{min_json},\"desktop_default_crates\":{desk_json},\"pruned_crates\":{pruned_json}}}",
        audit.package, audit.target, audit.features
    )
}

pub(crate) fn report_minimal_slice_deps(audit: &MinimalSliceDepAudit) {
    match (audit.transitive_crates, audit.desktop_default_crates) {
        (Some(min), Some(desk)) => {
            let pruned = desk.saturating_sub(min);
            let pct = if desk > 0 {
                (pruned as f64 / desk as f64) * 100.0
            } else {
                0.0
            };
            println!(
                "[INFO] 最小移动切片依赖 ({} --target {} --no-default-features --features {}): {} crates（较桌面默认 {} crates 裁剪 {} 个 / -{:.1}%）",
                audit.package, audit.target, audit.features, min, desk, pruned, pct
            );
        }
        (Some(min), None) => {
            println!(
                "[INFO] 最小移动切片依赖 ({} --target {} --no-default-features --features {}): {} crates",
                audit.package, audit.target, audit.features, min
            );
        }
        _ => {
            println!(
                "[INFO] 最小移动切片依赖 ({} --target {} --no-default-features --features {}): 暂不可用",
                audit.package, audit.target, audit.features
            );
        }
    }
}
