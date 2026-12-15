//! Ironside 工程自动化 CLI（`cargo release <version> [--dry-run] [--push]`）。
//!
//! 零外部依赖纯标准库实现，将版本号同步、锁文件刷新、全量 CI 门禁校验、
//! crates.io 打包干跑、提交、打 Tag 与可选推送收口为一条命令。

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};

/// 发版前需额外执行 clippy 的交叉目标（覆盖 `cfg(target_os)` 门控的 Linux / Win32 宿主代码）。
const CROSS_CLIPPY_TARGETS: &[&str] = &["x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc"];

#[derive(Debug, PartialEq, Eq)]
struct ReleaseArgs {
    version: String,
    dry_run: bool,
    push: bool,
}

#[derive(Debug, PartialEq, Eq)]
enum CliCommand {
    Help,
    Release(ReleaseArgs),
}

fn main() -> ExitCode {
    let raw_args: Vec<String> = env::args().skip(1).collect();
    let cmd = match parse_args(&raw_args) {
        Ok(cmd) => cmd,
        Err(msg) => {
            eprintln!("参数错误: {msg}\n");
            print_help();
            return ExitCode::from(2);
        }
    };

    match cmd {
        CliCommand::Help => {
            print_help();
            ExitCode::SUCCESS
        }
        CliCommand::Release(args) => match run_release(&args) {
            Ok(()) => ExitCode::SUCCESS,
            Err(err) => {
                eprintln!("\n[发布中止] {err}");
                ExitCode::FAILURE
            }
        },
    }
}

fn print_help() {
    println!(
        "Ironside 发布助手 CLI\n\n\
         用法:\n\
         \x20 cargo release <版本号> [--dry-run] [--push]\n\n\
         示例:\n\
         \x20 cargo release 0.3.0 --dry-run    # 全流程演练（改版本 + 跑全量门禁与打包干跑，结束后自动还原）\n\
         \x20 cargo release 0.3.0              # 自动改版本、跑门禁、commit 并打本地 tag v0.3.0（不推送）\n\
         \x20 cargo release 0.3.0 --push       # 一条命令跑完上述全部步骤并推送 main 与 v0.3.0 触发自动发版\n\
         \x20 cargo release 0.3.0-alpha.1      # 预发布版本（GitHub Actions 会自动标为 Pre-release）"
    );
}

fn parse_args(args: &[String]) -> Result<CliCommand, String> {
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
            flag if flag.starts_with('-') => {
                return Err(format!("不支持的选项 `{flag}`"));
            }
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
fn validate_semver(version: &str) -> Result<(), String> {
    if version.starts_with('v') || version.starts_with('V') {
        let stripped = version.trim_start_matches(['v', 'V']);
        return Err(format!(
            "版本号不需要带 `v` 前缀，请改为 `{stripped}`（Tag 会自动加上 `v` 前缀）"
        ));
    }

    let (core, prerelease) = match version.split_once('-') {
        Some((c, pre)) => (c, Some(pre)),
        None => (version, None),
    };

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

    if let Some(pre) = prerelease {
        if pre.is_empty()
            || pre.split('.').any(|seg| {
                seg.is_empty() || !seg.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            })
        {
            return Err(format!("非法预发布标识 `{pre}`"));
        }
    }

    Ok(())
}

/// 在保留全部注释与格式的前提下，同步更新根 `Cargo.toml` 的 workspace 版本号与所有 `ironside-*` 内部依赖版本。
fn bump_workspace_cargo_toml(content: &str, new_version: &str) -> Result<(String, usize), String> {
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
    let rest = &line[value_start..];
    let close_rel = rest.find('"')?;
    let value_end = value_start + close_rel;

    let mut updated = String::with_capacity(line.len() + new_version.len());
    updated.push_str(&line[..value_start]);
    updated.push_str(new_version);
    updated.push_str(&line[value_end..]);
    Some(updated)
}

fn workspace_root() -> Result<PathBuf, String> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    // crates/xtask -> workspace root
    let root = manifest_dir
        .parent()
        .and_then(Path::parent)
        .ok_or_else(|| "无法定位 workspace 根目录".to_string())?
        .to_path_buf();
    if !root.join("Cargo.toml").exists() {
        return Err(format!("根目录未找到 Cargo.toml: {}", root.display()));
    }
    Ok(root)
}

fn run_release(args: &ReleaseArgs) -> Result<(), String> {
    let root = workspace_root()?;
    let tag = format!("v{}", args.version);

    println!(
        "=== Ironside 发布流程 ({}{}) ===",
        tag,
        if args.dry_run { " [DRY-RUN]" } else { "" }
    );

    // 1. Git 安全前置检查
    println!("\n[1/6] 检查 Git 分支、工作区与 Tag 状态...");
    let branch = capture_stdout(&root, "git", &["rev-parse", "--abbrev-ref", "HEAD"])?;
    if branch.trim() != "main" {
        return Err(format!(
            "当前位于分支 `{}`，请先切换到 `main` 分支后再发布",
            branch.trim()
        ));
    }

    let status = capture_stdout(&root, "git", &["status", "--porcelain"])?;
    if !args.dry_run && !status.trim().is_empty() {
        return Err(format!(
            "工作区存在未提交改动，请先提交或清理后再执行正式发版（或加 `--dry-run` 仅做演练）：\n{status}"
        ));
    }

    let existing_tag = capture_stdout(&root, "git", &["tag", "-l", &tag])?;
    if existing_tag.trim() == tag {
        return Err(format!("本地已存在同名 Tag `{tag}`，请更换新版本号"));
    }

    // 2. 更新根 Cargo.toml（保存原始快照，dry-run 或失败时可无损还原）
    let cargo_toml_path = root.join("Cargo.toml");
    let cargo_lock_path = root.join("Cargo.lock");
    let orig_toml =
        fs::read_to_string(&cargo_toml_path).map_err(|e| format!("读取 Cargo.toml 失败: {e}"))?;
    let orig_lock =
        fs::read_to_string(&cargo_lock_path).map_err(|e| format!("读取 Cargo.lock 失败: {e}"))?;

    let (next_toml, dep_count) = bump_workspace_cargo_toml(&orig_toml, &args.version)?;
    if next_toml == orig_toml {
        return Err(format!(
            "根 Cargo.toml 当前版本号已经是 `{}`，请指定一个新版本号",
            args.version
        ));
    }

    println!(
        "\n[2/6] 更新根 Cargo.toml 版本号 -> {}（同步更新 {} 个 ironside-* 内部依赖）...",
        args.version, dep_count
    );
    fs::write(&cargo_toml_path, &next_toml).map_err(|e| format!("写入 Cargo.toml 失败: {e}"))?;

    let verify_result = (|| -> Result<(), String> {
        println!("\n[3/6] 同步更新 Cargo.lock...");
        run_cmd(&root, "cargo", &["check", "--workspace"])?;

        println!("\n[4/6] 运行完整 CI 质量门禁（fmt / clippy / test / examples）...");
        run_cmd(&root, "cargo", &["fmt", "--all", "--", "--check"])?;
        run_cmd(
            &root,
            "cargo",
            &[
                "clippy",
                "--workspace",
                "--all-targets",
                "--locked",
                "--",
                "-D",
                "warnings",
            ],
        )?;
        // 交叉目标 clippy：`cfg(target_os)` 门控的宿主代码（如 Linux/Win32 Native Island）
        // 在 macOS 本机不会参与编译，必须在发版前用目标三元组提前暴露 CI 才会触发的告警。
        // 缺少目标时请先执行 `rustup target add <triple>`。
        for target in CROSS_CLIPPY_TARGETS {
            run_cmd(
                &root,
                "cargo",
                &[
                    "clippy",
                    "--workspace",
                    "--all-targets",
                    "--locked",
                    "--target",
                    target,
                    "--",
                    "-D",
                    "warnings",
                ],
            )?;
        }
        run_cmd(&root, "cargo", &["test", "--workspace", "--locked"])?;
        run_cmd(
            &root,
            "cargo",
            &["build", "-p", "ironside-ui", "--examples", "--locked"],
        )?;

        println!("\n[5/6] 执行 crates.io 打包干跑（不上传）...");
        run_cmd(
            &root,
            "cargo",
            &[
                "publish",
                "--workspace",
                "--dry-run",
                "--locked",
                "--allow-dirty",
            ],
        )?;
        Ok(())
    })();

    if let Err(err) = verify_result {
        let _ = fs::write(&cargo_toml_path, &orig_toml);
        let _ = fs::write(&cargo_lock_path, &orig_lock);
        eprintln!("\n已自动还原 Cargo.toml 与 Cargo.lock，工作区保持干净。");
        return Err(err);
    }

    if args.dry_run {
        fs::write(&cargo_toml_path, &orig_toml)
            .map_err(|e| format!("还原 Cargo.toml 失败: {e}"))?;
        fs::write(&cargo_lock_path, &orig_lock)
            .map_err(|e| format!("还原 Cargo.lock 失败: {e}"))?;
        println!(
            "\n[6/6] DRY-RUN 全部通过！已还原 Cargo.toml 与 Cargo.lock。\n\
             正式发布请运行：\n\
             \x20 cargo release {} --push",
            args.version
        );
        return Ok(());
    }

    // 6. 提交并打 Tag（可选推送）
    println!("\n[6/6] 创建发版提交与 Tag `{tag}`...");
    let commit_msg = format!("chore(release): bump workspace version to {}", args.version);
    run_cmd(&root, "git", &["add", "Cargo.toml", "Cargo.lock"])?;
    run_cmd(&root, "git", &["commit", "-m", &commit_msg])?;
    run_cmd(&root, "git", &["tag", "-a", &tag, "-m", &tag])?;

    if args.push {
        println!("\n正在推送 `main` 与 Tag `{tag}` 到 origin...");
        run_cmd(&root, "git", &["push", "origin", "main"])?;
        run_cmd(&root, "git", &["push", "origin", &tag])?;
        println!(
            "\n发布触发完成！请打开 GitHub Actions 审批/查看进度：\n\
             \x20 https://github.com/yundu-ai/ironside/actions/workflows/release.yml"
        );
    } else {
        println!(
            "\n本地发版提交与 Tag `{tag}` 已就绪！\n\
             执行以下命令推送并触发 GitHub Actions 自动发布：\n\
             \x20 git push origin main && git push origin {tag}"
        );
    }

    Ok(())
}

fn run_cmd(cwd: &Path, program: &str, args: &[&str]) -> Result<(), String> {
    println!("  $ {} {}", program, args.join(" "));
    let status = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .status()
        .map_err(|e| format!("执行 `{program}` 失败: {e}"))?;
    if !status.success() {
        return Err(format!(
            "命令 `{} {}` 失败（退出码: {:?}）",
            program,
            args.join(" "),
            status.code()
        ));
    }
    Ok(())
}

fn capture_stdout(cwd: &Path, program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(|e| format!("执行 `{program}` 失败: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "命令 `{} {}` 失败: {stderr}",
            program,
            args.join(" ")
        ));
    }
    String::from_utf8(output.stdout).map_err(|e| format!("输出非 UTF-8: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_semver_accepts_valid_and_rejects_invalid() {
        assert!(validate_semver("0.3.0").is_ok());
        assert!(validate_semver("1.2.3-alpha.1").is_ok());
        assert!(validate_semver("0.10.0-rc.2").is_ok());

        let err = validate_semver("v0.3.0").unwrap_err();
        assert!(err.contains("0.3.0"));
        assert!(validate_semver("0.3").is_err());
        assert!(validate_semver("0.3.x").is_err());
        assert!(validate_semver("0.3.0-").is_err());
        assert!(validate_semver("").is_err());
    }

    #[test]
    fn parse_args_handles_help_flags_and_conflicts() {
        assert_eq!(parse_args(&[]), Ok(CliCommand::Help));
        assert_eq!(
            parse_args(&["release".into(), "0.3.0".into(), "--dry-run".into()]),
            Ok(CliCommand::Release(ReleaseArgs {
                version: "0.3.0".into(),
                dry_run: true,
                push: false,
            }))
        );
        assert_eq!(
            parse_args(&["release".into(), "0.3.0-alpha.1".into(), "--push".into()]),
            Ok(CliCommand::Release(ReleaseArgs {
                version: "0.3.0-alpha.1".into(),
                dry_run: false,
                push: true,
            }))
        );
        assert!(
            parse_args(&[
                "release".into(),
                "0.3.0".into(),
                "--dry-run".into(),
                "--push".into()
            ])
            .is_err()
        );
        assert!(parse_args(&["unknown".into()]).is_err());
    }

    #[test]
    fn bump_workspace_cargo_toml_updates_only_workspace_and_ironside_deps() {
        let sample = "\
[workspace]
resolver = \"3\"

[workspace.package]
version = \"0.2.0\"
edition = \"2024\"
rust-version = \"1.85\"

[workspace.dependencies]
# Internal
ironside-types = { path = \"crates/foundation/ironside-types\", version = \"0.2.0\" }
ironside-runtime = { path = \"crates/runtime/ironside-runtime\", version = \"0.2.0\" }

# External (must stay untouched)
winit = \"0.30\"
some-dep = { version = \"1.2.3\" }
";

        let (updated, count) = bump_workspace_cargo_toml(sample, "0.3.0").unwrap();
        assert_eq!(count, 2);
        assert!(updated.contains("version = \"0.3.0\"\nedition = \"2024\""));
        assert!(updated.contains(
            "ironside-types = { path = \"crates/foundation/ironside-types\", version = \"0.3.0\" }"
        ));
        assert!(updated.contains(
            "ironside-runtime = { path = \"crates/runtime/ironside-runtime\", version = \"0.3.0\" }"
        ));
        // 第三方依赖版本号与注释原封不动
        assert!(updated.contains("winit = \"0.30\""));
        assert!(updated.contains("some-dep = { version = \"1.2.3\" }"));
        assert!(updated.contains("# External (must stay untouched)"));
    }
}
