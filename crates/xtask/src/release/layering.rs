//! Automated 5-layer workspace topology guard enforcing unidirectional dependencies across all
//! 5 layers, zero lateral dependencies across Layer 4 crates (with the single ADR-0015 exemption
//! `ironside-widget -> ironside-widget-macros`), zero heavy/UI deps in Layers 1–3, and clean
//! publish boundaries in Layer 5.

use std::fs;
use std::path::Path;

const LAYER_1_CRATES: &[(&str, &str)] = &[
    ("reactivity", "ironside-reactivity"),
    ("debug", "ironside-debug"),
];

const LAYER_2_CRATES: &[(&str, &str)] = &[("core", "ironside-core")];

const LAYER_3_CRATES: &[(&str, &str)] =
    &[("kernel", "ironside-kernel"), ("engine", "ironside-engine")];

const LAYER_4_CRATES: &[(&str, &str)] = &[
    ("platform", "ironside-platform"),
    ("render/embedded", "ironside-render-embedded"),
    ("render/gpu", "ironside-render-gpu"),
    ("render/pdf", "ironside-render-pdf"),
    ("render/software", "ironside-render-software"),
    ("render/terminal", "ironside-render-terminal"),
    ("widget", "ironside-widget"),
    ("widget-macros", "ironside-widget-macros"),
    ("plugins", "ironside-plugins"),
    ("protocol", "ironside-protocol"),
    ("extras/updater", "ironside-updater"),
];

const LAYER_5_CRATES: &[&str] = &[
    "ironside",
    "ironside-ui",
    "ironside-devtools",
    "ironside-cli",
    "ironside-testing",
    "ironside-xtask",
];

const PUBLISHABLE_LAYER_5_CRATES: &[(&str, &str)] = &[
    ("ironside", "ironside"),
    ("devtools", "ironside-devtools"),
    ("cli", "ironside-cli"),
];

const PRIVATE_WORKSPACE_CRATES: &[&str] = &["ironside-ui", "ironside-testing", "ironside-xtask"];

const FORBIDDEN_CORE_HEAVY_DEPS: &[&str] = &[
    "taffy",
    "wgpu",
    "winit",
    "crossterm",
    "tokio",
    "reqwest",
    "axum",
];

const FORBIDDEN_KERNEL_UI_DEPS: &[&str] = &[
    "taffy",
    "wgpu",
    "winit",
    "crossterm",
    "tokio",
    "axum",
    "tiny-skia",
];

/// Parses `[dependencies]` (and `[target.*.dependencies]`) keys from a Cargo.toml string without
/// external TOML crates, ignoring `[dev-dependencies]` and `[build-dependencies]`.
pub(crate) fn extract_normal_dep_names(cargo_toml: &str) -> Vec<String> {
    let mut deps = Vec::new();
    let mut in_normal_deps = false;

    for raw_line in cargo_toml.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let header = &line[1..line.len() - 1].trim();
            in_normal_deps = *header == "dependencies"
                || (header.starts_with("target.") && header.ends_with(".dependencies"));
            continue;
        }
        if !in_normal_deps {
            continue;
        }
        if let Some((key, _)) = line.split_once('=') {
            let raw_name = key.trim().trim_matches('"').trim_matches('\'');
            let name = raw_name.split('.').next().unwrap_or("").trim();
            if !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            {
                deps.push(name.to_string());
            }
        }
    }

    deps
}

fn crate_layer(name: &str) -> Option<u8> {
    if LAYER_1_CRATES.iter().any(|(_, n)| *n == name) {
        Some(1)
    } else if LAYER_2_CRATES.iter().any(|(_, n)| *n == name) {
        Some(2)
    } else if LAYER_3_CRATES.iter().any(|(_, n)| *n == name) {
        Some(3)
    } else if LAYER_4_CRATES.iter().any(|(_, n)| *n == name) {
        Some(4)
    } else if LAYER_5_CRATES.contains(&name) {
        Some(5)
    } else {
        None
    }
}

/// Validates a single crate's normal dependencies against the full 5-layer topology rules.
pub(crate) fn validate_crate_deps(crate_name: &str, deps: &[String]) -> Vec<String> {
    let mut violations = Vec::new();
    let Some(my_layer) = crate_layer(crate_name) else {
        return violations;
    };

    for dep in deps {
        if let Some(dep_layer) = crate_layer(dep) {
            if dep_layer > my_layer {
                violations.push(format!(
                    "Layer {my_layer} crate `{crate_name}` must not depend upward on Layer {dep_layer} crate `{dep}`"
                ));
                continue;
            }
            if my_layer == 4 && dep_layer == 4 && dep != crate_name {
                let exempt = crate_name == "ironside-widget" && dep == "ironside-widget-macros";
                if !exempt {
                    violations.push(format!(
                        "Layer 4 lateral dependency forbidden: `{crate_name}` -> `{dep}`"
                    ));
                }
            }
        }

        match crate_name {
            "ironside-debug" => {
                violations.push(format!(
                    "Layer 1 crate `ironside-debug` must remain zero-dependency, found `{dep}`"
                ));
            }
            "ironside-reactivity" if dep != "ironside-debug" => {
                violations.push(format!(
                    "Layer 1 crate `ironside-reactivity` only allows optional `ironside-debug`, found `{dep}`"
                ));
            }
            "ironside-core" if FORBIDDEN_CORE_HEAVY_DEPS.contains(&dep.as_str()) => {
                violations.push(format!(
                    "Layer 2 crate `ironside-core` must not depend on heavy runtime `{dep}`"
                ));
            }
            "ironside-kernel" if FORBIDDEN_KERNEL_UI_DEPS.contains(&dep.as_str()) => {
                violations.push(format!(
                    "Layer 3 Sans-I/O crate `ironside-kernel` must not depend on UI/network crate `{dep}`"
                ));
            }
            "ironside-render-embedded" if dep != "ironside-core" => {
                violations.push(format!(
                    "Layer 4 `#![no_std]` crate `ironside-render-embedded` only allows optional `ironside-core`, found `{dep}`"
                ));
            }
            _ => {}
        }

        if PUBLISHABLE_LAYER_5_CRATES
            .iter()
            .any(|(_, n)| *n == crate_name)
            && PRIVATE_WORKSPACE_CRATES.contains(&dep.as_str())
        {
            violations.push(format!(
                "Publishable Layer 5 crate `{crate_name}` must not depend on private crate `{dep}`"
            ));
        }
    }

    violations
}

/// Validates a single Layer 4 crate's normal dependencies against the 5-layer topology rules.
#[cfg(test)]
pub(crate) fn validate_layer4_deps(crate_name: &str, deps: &[String]) -> Vec<String> {
    validate_crate_deps(crate_name, deps)
}

/// Verifies all 5 layers in the workspace obey unidirectional dependencies and publish boundaries.
pub(crate) fn verify_layer4_no_lateral_deps(root: &Path) -> Result<(), String> {
    let mut all_violations = Vec::new();
    let all_crates = LAYER_1_CRATES
        .iter()
        .chain(LAYER_2_CRATES.iter())
        .chain(LAYER_3_CRATES.iter())
        .chain(LAYER_4_CRATES.iter())
        .chain(PUBLISHABLE_LAYER_5_CRATES.iter());

    for &(dir, crate_name) in all_crates {
        let manifest_path = root.join("crates").join(dir).join("Cargo.toml");
        let content = fs::read_to_string(&manifest_path)
            .map_err(|e| format!("读取 `{}` 失败: {e}", manifest_path.display()))?;
        let deps = extract_normal_dep_names(&content);
        all_violations.extend(validate_crate_deps(crate_name, &deps));
    }

    if !all_violations.is_empty() {
        return Err(format!(
            "五层单向依赖门禁失败:\n  - {}",
            all_violations.join("\n  - ")
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_five_layer_rules_enforce_boundaries() {
        assert!(!validate_crate_deps("ironside-debug", &["serde".into()]).is_empty());
        assert!(validate_crate_deps("ironside-reactivity", &["ironside-debug".into()]).is_empty());
        assert!(!validate_crate_deps("ironside-reactivity", &["tokio".into()]).is_empty());
        assert!(!validate_crate_deps("ironside-core", &["wgpu".into()]).is_empty());
        assert!(!validate_crate_deps("ironside-kernel", &["winit".into()]).is_empty());
        assert!(!validate_crate_deps("ironside-render-embedded", &["serde".into()]).is_empty());
        assert!(
            validate_crate_deps("ironside-render-embedded", &["ironside-core".into()]).is_empty()
        );
        assert!(!validate_crate_deps("ironside-cli", &["ironside-ui".into()]).is_empty());
        assert!(!validate_crate_deps("ironside", &["ironside-testing".into()]).is_empty());
    }

    #[test]
    fn extract_normal_dep_names_strips_workspace_suffix() {
        let toml = "[dependencies]\nironside-core.workspace = true\nserde = { workspace = true }\n";
        assert_eq!(
            extract_normal_dep_names(toml),
            vec!["ironside-core", "serde"]
        );
    }
}
