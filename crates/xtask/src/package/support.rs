//! Shared packaging helpers: XML escaping, script/file staging, binary residue audit, and tool probes.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::release::residue::verify_binary_no_debug_residue;

pub(crate) fn xml_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            other => out.push(other),
        }
    }
    out
}

pub(crate) fn write_text_file(
    path: &Path,
    content: &str,
    dry_run: bool,
    out: &mut Vec<PathBuf>,
) -> Result<(), String> {
    if !dry_run {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)
                .map_err(|e| format!("创建目录 `{}` 失败: {e}", parent.display()))?;
        }
        fs::write(path, content).map_err(|e| format!("写入 `{}` 失败: {e}", path.display()))?;
    }
    out.push(path.to_path_buf());
    Ok(())
}

pub(crate) fn write_exec_script(
    path: &Path,
    content: &str,
    dry_run: bool,
    out: &mut Vec<PathBuf>,
) -> Result<(), String> {
    write_text_file(path, content, dry_run, out)?;
    if !dry_run {
        set_executable_mode(path)?;
    }
    Ok(())
}

/// Copies a compiled release binary if present, sets permissions, and audits zero debug residue.
pub(crate) fn stage_release_binary(
    src: &Path,
    dst: &Path,
    executable: bool,
    out: &mut Vec<PathBuf>,
) -> Result<bool, String> {
    if !src.is_file() {
        return Ok(false);
    }
    if let Some(parent) = dst.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("创建目录 `{}` 失败: {e}", parent.display()))?;
    }
    fs::copy(src, dst).map_err(|e| format!("复制可执行文件 `{}` 失败: {e}", src.display()))?;
    if executable {
        set_executable_mode(dst)?;
    }
    verify_binary_no_debug_residue(dst)?;
    out.push(dst.to_path_buf());
    Ok(true)
}

#[cfg(unix)]
pub(crate) fn set_executable_mode(path: &Path) -> Result<(), String> {
    use std::os::unix::fs::PermissionsExt;
    let perms = fs::Permissions::from_mode(0o755);
    fs::set_permissions(path, perms)
        .map_err(|e| format!("设置可执行权限 `{}` 失败: {e}", path.display()))
}

#[cfg(not(unix))]
pub(crate) fn set_executable_mode(_path: &Path) -> Result<(), String> {
    Ok(())
}

pub(crate) fn probe_command_exists(program: &str, version_arg: &str) -> (bool, String) {
    probe_command_args(program, &[version_arg])
}

pub(crate) fn probe_command_args(program: &str, args: &[&str]) -> (bool, String) {
    match Command::new(program)
        .args(args)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .output()
    {
        Ok(out) if out.status.success() => {
            let first_line = String::from_utf8_lossy(&out.stdout)
                .lines()
                .next()
                .unwrap_or("available")
                .trim()
                .to_string();
            let detail = if first_line.is_empty() {
                "available".to_string()
            } else {
                first_line
            };
            (true, detail)
        }
        Ok(out) => (false, format!("exited with status {:?}", out.status.code())),
        Err(_) => (false, "not found in PATH".to_string()),
    }
}

/// Checks whether an executable exists in `PATH` without relying on tool-specific `--version` flags.
pub(crate) fn probe_in_path(program: &str) -> (bool, String) {
    let Some(paths) = env::var_os("PATH") else {
        return (false, "PATH is not set".to_string());
    };
    let candidates: Vec<String> = if cfg!(windows) {
        vec![
            program.to_string(),
            format!("{program}.exe"),
            format!("{program}.cmd"),
            format!("{program}.bat"),
        ]
    } else {
        vec![program.to_string()]
    };
    for dir in env::split_paths(&paths) {
        for cand in &candidates {
            let full = dir.join(cand);
            if full.is_file() {
                return (true, full.display().to_string());
            }
        }
    }
    (false, "not found in PATH".to_string())
}

pub(crate) fn run_checked_command(
    program: &str,
    args: &[&str],
    cwd: Option<&Path>,
) -> Result<(), String> {
    let mut cmd = Command::new(program);
    cmd.args(args).stdout(Stdio::piped()).stderr(Stdio::piped());
    if let Some(dir) = cwd {
        cmd.current_dir(dir);
    }
    let output = cmd
        .output()
        .map_err(|e| format!("执行 `{program} {}` 失败: {e}", args.join(" ")))?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let stdout = String::from_utf8_lossy(&output.stdout);
        return Err(format!(
            "`{program} {}` 执行失败 (status {:?}):\nstdout: {}\nstderr: {}",
            args.join(" "),
            output.status.code(),
            stdout.trim(),
            stderr.trim()
        ));
    }
    Ok(())
}
