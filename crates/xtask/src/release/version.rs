#[derive(Debug, PartialEq, Eq)]
pub(crate) struct ReleaseArgs {
    pub(crate) version: String,
    pub(crate) dry_run: bool,
    pub(crate) push: bool,
}

#[derive(Debug, PartialEq, Eq)]
pub(crate) enum CliCommand {
    Help,
    Release(ReleaseArgs),
}

pub(crate) fn parse_args(args: &[String]) -> Result<CliCommand, String> {
    if args.is_empty() || args.iter().any(|a| a == "-h" || a == "--help") {
        return Ok(CliCommand::Help);
    }
    if args[0] != "release" {
        return Err(format!("未知子命令 `{}`，目前仅支持 `release`", args[0]));
    }

    let mut version: Option<String> = None;
    let mut dry_run = false;
    let mut push = false;

    for arg in &args[1..] {
        match arg.as_str() {
            "--dry-run" => dry_run = true,
            "--push" => push = true,
            flag if flag.starts_with('-') => return Err(format!("不支持的选项 `{flag}`")),
            val => {
                if version.is_some() {
                    return Err(format!("提供了多余的位置参数 `{val}`"));
                }
                version = Some(val.to_string());
            }
        }
    }

    if dry_run && push {
        return Err("`--dry-run` 与 `--push` 不能同时使用".to_string());
    }

    let version = version.ok_or_else(|| "请提供目标版本号，例如 `0.3.0`".to_string())?;
    validate_semver(&version)?;
    Ok(CliCommand::Release(ReleaseArgs {
        version,
        dry_run,
        push,
    }))
}

/// 校验基础 SemVer 格式（如 `0.3.0` 或 `0.3.0-alpha.1`），并友好拦截误写 `v` 前缀。
pub(crate) fn validate_semver(version: &str) -> Result<(), String> {
    if version.starts_with(['v', 'V']) {
        let stripped = version.trim_start_matches(['v', 'V']);
        return Err(format!(
            "版本号不需要带 `v` 前缀，请改为 `{stripped}`（Tag 会自动加上 `v` 前缀）"
        ));
    }

    let (core, prerelease) = version
        .split_once('-')
        .map_or((version, None), |(c, p)| (c, Some(p)));
    let parts: Vec<&str> = core.split('.').collect();
    if parts.len() != 3
        || parts
            .iter()
            .any(|p| p.is_empty() || !p.chars().all(|c| c.is_ascii_digit()))
    {
        return Err(format!(
            "非法版本号 `{version}`，请使用 `MAJOR.MINOR.PATCH`（可选 `-prerelease`），例如 `0.3.0` 或 `0.3.0-alpha.1`"
        ));
    }

    if let Some(pre) = prerelease
        && (pre.is_empty()
            || pre.split('.').any(|seg| {
                seg.is_empty() || !seg.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            }))
    {
        return Err(format!("非法预发布标识 `{pre}`"));
    }

    Ok(())
}

/// 在保留全部注释与格式的前提下，同步更新根 `Cargo.toml` 的 workspace 版本号与所有 `ironside-*` 内部依赖版本。
pub(crate) fn bump_workspace_cargo_toml(
    content: &str,
    new_version: &str,
) -> Result<(String, usize), String> {
    let mut section = String::new();
    let mut updated_package_version = false;
    let mut updated_internal_deps = 0usize;
    let mut out_lines = Vec::new();

    for line in content.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') && trimmed.ends_with(']') {
            section = trimmed.to_string();
            out_lines.push(line.to_string());
            continue;
        }

        if section == "[workspace.package]" && trimmed.starts_with("version") {
            let replaced = replace_quoted_version_field(line, new_version)
                .ok_or_else(|| format!("无法解析 [workspace.package] 的 version 行: `{line}`"))?;
            updated_package_version = true;
            out_lines.push(replaced);
            continue;
        }

        if section == "[workspace.dependencies]"
            && trimmed.starts_with("ironside-")
            && trimmed.contains("version")
        {
            let replaced = replace_quoted_version_field(line, new_version)
                .ok_or_else(|| format!("无法解析内部依赖的 version 行: `{line}`"))?;
            updated_internal_deps += 1;
            out_lines.push(replaced);
            continue;
        }

        out_lines.push(line.to_string());
    }

    if !updated_package_version {
        return Err("未在根 Cargo.toml 的 [workspace.package] 中找到 version 字段".to_string());
    }

    let mut result = out_lines.join("\n");
    if content.ends_with('\n') {
        result.push('\n');
    }
    Ok((result, updated_internal_deps))
}

fn replace_quoted_version_field(line: &str, new_version: &str) -> Option<String> {
    let key_idx = line.find("version")?;
    let after_key = &line[key_idx + "version".len()..];
    let eq_rel = after_key.find('=')?;
    let after_eq = &after_key[eq_rel + 1..];
    let open_rel = after_eq.find('"')?;
    let value_start = key_idx + "version".len() + eq_rel + 1 + open_rel + 1;
    let close_rel = line[value_start..].find('"')?;
    let value_end = value_start + close_rel;

    let mut updated = String::with_capacity(line.len() + new_version.len());
    updated.push_str(&line[..value_start]);
    updated.push_str(new_version);
    updated.push_str(&line[value_end..]);
    Some(updated)
}
