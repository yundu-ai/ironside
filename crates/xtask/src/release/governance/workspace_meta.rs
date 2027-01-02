//! Workspace dependency hygiene and `docs/STABILITY.md` single-source contract guards (ADR-0052).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::split_markdown_row;

/// Parses root `Cargo.toml` `[workspace.dependencies]` and returns all `ironside-*` keys.
pub(crate) fn extract_workspace_internal_deps(root_toml: &str) -> Vec<String> {
    let mut deps = Vec::new();
    let mut section = "";
    for raw_line in root_toml.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim();
            continue;
        }
        if section == "workspace.dependencies"
            && let Some((key, _)) = line.split_once('=')
        {
            let name = key.trim().trim_matches('"').trim_matches('\'');
            if name.starts_with("ironside-") {
                deps.push(name.to_string());
            }
        }
    }
    deps
}

/// Expands `[workspace] members` (including `/*` globs like `crates/render/*`) into manifest paths.
pub(crate) fn expand_workspace_member_manifests(
    root: &Path,
    root_toml: &str,
) -> Result<Vec<PathBuf>, String> {
    let mut members = Vec::new();
    let mut section = "";
    let mut in_members = false;

    for raw_line in root_toml.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            section = line[1..line.len() - 1].trim();
            in_members = false;
            continue;
        }
        if section != "workspace" {
            continue;
        }
        if !in_members {
            if let Some((key, rest)) = line.split_once('=')
                && key.trim() == "members"
            {
                collect_quoted_strings(rest, &mut members);
                if rest.contains('[') && !rest.contains(']') {
                    in_members = true;
                }
            }
        } else {
            collect_quoted_strings(line, &mut members);
            if line.contains(']') {
                in_members = false;
            }
        }
    }

    let mut manifests = Vec::new();
    for entry in members {
        if let Some(prefix) = entry.strip_suffix("/*") {
            let parent = root.join(prefix);
            let dir =
                fs::read_dir(&parent).map_err(|e| format!("展开工作区成员 `{entry}` 失败: {e}"))?;
            for item in dir {
                let item = item.map_err(|e| format!("读取 `{entry}` 目录项失败: {e}"))?;
                let manifest = item.path().join("Cargo.toml");
                if manifest.is_file() {
                    manifests.push(manifest);
                }
            }
        } else {
            let manifest = root.join(&entry).join("Cargo.toml");
            if !manifest.is_file() {
                return Err(format!("工作区成员清单不存在: {}", manifest.display()));
            }
            manifests.push(manifest);
        }
    }
    manifests.sort();
    Ok(manifests)
}

fn collect_quoted_strings(line: &str, out: &mut Vec<String>) {
    let mut rest = line;
    while let Some(start) = rest.find('"') {
        let after = &rest[start + 1..];
        let Some(end) = after.find('"') else {
            break;
        };
        out.push(after[..end].to_string());
        rest = &after[end + 1..];
    }
}

/// Extracts all `ironside-*` workspace-inherited dependencies referenced in a member `Cargo.toml`.
pub(crate) fn extract_workspace_inherited_ironside_deps(member_toml: &str) -> BTreeSet<String> {
    let mut used = BTreeSet::new();
    let mut in_deps = false;
    let mut pending_key: Option<String> = None;

    for raw_line in member_toml.lines() {
        let line = raw_line.split('#').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if line.starts_with('[') && line.ends_with(']') {
            let header = line[1..line.len() - 1].trim();
            in_deps = is_dep_section(header);
            pending_key = None;
            continue;
        }
        if !in_deps {
            continue;
        }
        if let Some(key) = pending_key.clone() {
            if is_workspace_true(line) {
                used.insert(key);
            }
            if line.contains('}') {
                pending_key = None;
            }
            continue;
        }
        let Some((lhs, rhs)) = line.split_once('=') else {
            continue;
        };
        let key = lhs.trim().trim_matches('"').trim_matches('\'');
        if let Some(dep_name) = key.strip_suffix(".workspace") {
            if dep_name.starts_with("ironside-") && rhs.trim() == "true" {
                used.insert(dep_name.to_string());
            }
        } else if key.starts_with("ironside-") {
            if is_workspace_true(rhs) {
                used.insert(key.to_string());
            } else if rhs.contains('{') && !rhs.contains('}') {
                pending_key = Some(key.to_string());
            }
        }
    }
    used
}

fn is_dep_section(header: &str) -> bool {
    matches!(
        header,
        "dependencies" | "dev-dependencies" | "build-dependencies"
    ) || (header.starts_with("target.")
        && (header.ends_with(".dependencies")
            || header.ends_with(".dev-dependencies")
            || header.ends_with(".build-dependencies")))
}

fn is_workspace_true(s: &str) -> bool {
    let compact: String = s.chars().filter(|c| !c.is_whitespace()).collect();
    compact.contains("workspace=true")
}

/// Verifies every `ironside-*` entry in root `[workspace.dependencies]` is referenced by at least
/// one workspace member manifest.
pub(crate) fn verify_no_unused_workspace_internal_deps(
    root_toml: &str,
    member_tomls: &[(&str, &str)],
) -> Result<(), String> {
    let declared = extract_workspace_internal_deps(root_toml);
    let mut used = BTreeSet::new();
    for &(_, content) in member_tomls {
        used.extend(extract_workspace_inherited_ironside_deps(content));
    }
    let unused: Vec<String> = declared
        .into_iter()
        .filter(|dep| !used.contains(dep))
        .collect();
    if !unused.is_empty() {
        return Err(format!(
            "根 `Cargo.toml` 存在未被引用的内部 `[workspace.dependencies]` 声明: {unused:?}"
        ));
    }
    Ok(())
}

/// Parses `[package]` `name` and publishable flag (`publish != false`) across all member manifests.
pub(crate) fn collect_workspace_publish_lists(
    member_tomls: &[(&str, &str)],
) -> Result<(BTreeSet<String>, BTreeSet<String>), String> {
    let mut publishable = BTreeSet::new();
    let mut private = BTreeSet::new();

    for &(label, content) in member_tomls {
        let mut in_pkg = false;
        let mut name: Option<String> = None;
        let mut is_publishable = true;
        for raw_line in content.lines() {
            let line = raw_line.split('#').next().unwrap_or("").trim();
            if line.is_empty() {
                continue;
            }
            if line.starts_with('[') && line.ends_with(']') {
                in_pkg = line[1..line.len() - 1].trim() == "package";
                continue;
            }
            if !in_pkg {
                continue;
            }
            if let Some((k, v)) = line.split_once('=') {
                match k.trim() {
                    "name" => name = Some(v.trim().trim_matches('"').to_string()),
                    "publish" if v.trim() == "false" || v.trim() == "[]" => {
                        is_publishable = false;
                    }
                    _ => {}
                }
            }
        }
        let pkg_name = name.ok_or_else(|| format!("清单 `{label}` 缺少 `[package] name`"))?;
        if is_publishable {
            publishable.insert(pkg_name);
        } else {
            private.insert(pkg_name);
        }
    }
    Ok((publishable, private))
}

/// Verifies `docs/STABILITY.md` publishable and `publish = false` crate lists match Cargo metadata.
pub(crate) fn verify_stability_contract(
    stability_md: &str,
    expected_publishable: &BTreeSet<String>,
    expected_private: &BTreeSet<String>,
) -> Result<(), String> {
    let lines: Vec<&str> = stability_md.lines().collect();
    let pub_idx = lines
        .iter()
        .position(|l| l.trim().starts_with("## Publishable Workspace Crates"))
        .ok_or_else(|| {
            "`docs/STABILITY.md` 缺少 `## Publishable Workspace Crates` 标题".to_string()
        })?;
    let priv_idx = lines
        .iter()
        .position(|l| l.trim().starts_with("## Unpublished"))
        .ok_or_else(|| "`docs/STABILITY.md` 缺少 `## Unpublished` 标题".to_string())?;
    if priv_idx <= pub_idx {
        return Err("`docs/STABILITY.md` 章节顺序异常".to_string());
    }

    let pub_heading = lines[pub_idx];
    let expected_pub_tag = format!("({} Crate", expected_publishable.len());
    if !pub_heading.contains(&expected_pub_tag) {
        return Err(format!(
            "`docs/STABILITY.md` 可发布标题数量与 Cargo 元数据不一致（应含 `{expected_pub_tag}`）: {pub_heading}"
        ));
    }
    let priv_heading = lines[priv_idx];
    let expected_priv_tag = format!("{} Crate", expected_private.len());
    if !priv_heading.contains(&expected_priv_tag) {
        return Err(format!(
            "`docs/STABILITY.md` 未发布标题数量与 Cargo 元数据不一致（应含 `{expected_priv_tag}`）: {priv_heading}"
        ));
    }

    let mut found_pub = BTreeSet::new();
    for &line in &lines[pub_idx + 1..priv_idx] {
        let cells = split_markdown_row(line);
        if let Some(first) = cells.first()
            && let Some(crate_name) = extract_backtick_crate(first)
            && !found_pub.insert(crate_name.to_string())
        {
            return Err(format!(
                "`docs/STABILITY.md` 可发布表存在重复 crate `{crate_name}`"
            ));
        }
    }

    let priv_end = lines[priv_idx + 1..]
        .iter()
        .position(|l| l.starts_with("## "))
        .map_or(lines.len(), |rel| priv_idx + 1 + rel);
    let mut found_priv = BTreeSet::new();
    for &line in &lines[priv_idx + 1..priv_end] {
        let trimmed = line.trim();
        if let Some(after_dash) = trimmed.strip_prefix("- ")
            && let Some(crate_name) = extract_backtick_crate(after_dash)
            && !found_priv.insert(crate_name.to_string())
        {
            return Err(format!(
                "`docs/STABILITY.md` 未发布列表存在重复 crate `{crate_name}`"
            ));
        }
    }

    if &found_pub != expected_publishable {
        let missing: Vec<&String> = expected_publishable.difference(&found_pub).collect();
        let extra: Vec<&String> = found_pub.difference(expected_publishable).collect();
        return Err(format!(
            "`docs/STABILITY.md` 可发布 crate 名单与 Cargo 元数据不一致（缺少 {missing:?}，多余 {extra:?}）"
        ));
    }
    if &found_priv != expected_private {
        let missing: Vec<&String> = expected_private.difference(&found_priv).collect();
        let extra: Vec<&String> = found_priv.difference(expected_private).collect();
        return Err(format!(
            "`docs/STABILITY.md` 未发布 crate 名单与 Cargo 元数据不一致（缺少 {missing:?}，多余 {extra:?}）"
        ));
    }

    Ok(())
}

fn extract_backtick_crate(cell: &str) -> Option<&str> {
    let after = cell.strip_prefix('`')?;
    let end = after.find('`')?;
    let name = &after[..end];
    name.starts_with("ironside").then_some(name)
}
