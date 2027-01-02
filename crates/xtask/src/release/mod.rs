pub(crate) mod gates;
pub(crate) mod governance;
pub(crate) mod layering;
pub(crate) mod preview_guard;
pub(crate) mod residue;
pub(crate) mod slice_guard;
pub(crate) mod structure;
pub(crate) mod version;
pub(crate) mod web_guard;

#[cfg(test)]
mod tests;

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use version::{ReleaseArgs, bump_workspace_cargo_toml};

pub(crate) fn print_audit_help() {
    println!(
        "Ironside 生产架构与零残留审计 CLI\n\n\
         用法:\n\
         \x20 cargo xtask audit    # 运行五层单向依赖、零 Debug/Preview 残留、零 Web DOM 与空壳零容忍/元数据治理门禁"
    );
}

pub(crate) fn run_audit() -> Result<(), String> {
    let root = workspace_root()?;
    run_audit_at(&root)
}

pub(crate) fn run_audit_at(root: &Path) -> Result<(), String> {
    println!("=== Ironside 生产零残留与架构门禁审计 ===");
    println!("  [1/8] 五层单向依赖与发布边界校验...");
    layering::verify_layer4_no_lateral_deps(root)?;
    println!("  [2/8] 生产构建零 Debug 残留校验...");
    residue::verify_workspace_release_residue(root)?;
    println!("  [3/8] 生产构建零 Web DOM / 移动端零 winit 校验...");
    web_guard::verify_workspace_no_web_dom_deps(root)?;
    println!("  [4/8] 生产构建零 Preview / DevTools 残留校验...");
    preview_guard::audit_preview_zero_residue(root)?;
    println!("  [5/8] 生产构建零 Hot-Reload 残留校验...");
    residue::verify_hot_reload_opt_in_only(root)?;
    println!("  [6/8] 六端编译期 Platform Slice 零串台审计...");
    slice_guard::audit_six_platform_slices(root)?;
    println!("  [7/8] 空壳零容忍、工作区依赖卫生与单源元数据校验...");
    governance::audit_governance_and_no_stub(root)?;
    println!("  [8/8] 源码结构红线校验（<=500 行、零 A/A.rs、零 #[path]、测试归位）...");
    structure::verify_workspace_structure(root)?;
    println!("=== 全部审计门禁通过 ===");
    Ok(())
}

pub(crate) fn print_help() {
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

pub(crate) fn workspace_root() -> Result<PathBuf, String> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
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

fn run_quality_gates(root: &Path) -> Result<(), String> {
    println!("\n[3/6] 同步更新 Cargo.lock...");
    run_cmd(root, "cargo", &["check", "--workspace"])?;

    println!("\n[4/6] 运行统一发版质量门禁（与 GitHub Actions release.yml 同源）...");
    gates::run_verify_release(root, true)
}

pub(crate) fn run_release(args: &ReleaseArgs) -> Result<(), String> {
    let root = workspace_root()?;
    let tag = format!("v{}", args.version);

    println!(
        "=== Ironside 发布流程 ({}{}) ===",
        tag,
        if args.dry_run { " [DRY-RUN]" } else { "" }
    );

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

    if let Err(err) = run_quality_gates(&root) {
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

pub(crate) fn run_cmd(cwd: &Path, program: &str, args: &[&str]) -> Result<(), String> {
    println!("  $ {program} {}", args.join(" "));
    let status = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .status()
        .map_err(|e| format!("执行 `{program}` 失败: {e}"))?;
    if !status.success() {
        return Err(format!(
            "命令 `{program} {}` 失败（退出码: {:?}）",
            args.join(" "),
            status.code()
        ));
    }
    Ok(())
}

pub(crate) fn capture_stdout(cwd: &Path, program: &str, args: &[&str]) -> Result<String, String> {
    let output = Command::new(program)
        .args(args)
        .current_dir(cwd)
        .output()
        .map_err(|e| format!("执行 `{program}` 失败: {e}"))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!(
            "命令 `{program} {}` 失败: {stderr}",
            args.join(" ")
        ));
    }
    String::from_utf8(output.stdout).map_err(|e| format!("输出非 UTF-8: {e}"))
}
