use std::env;
use std::io::{self, IsTerminal};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GateTarget {
    Docs,
    Crates,
    Native,
    Android,
    Web,
}

impl GateTarget {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Docs => "docs",
            Self::Crates => "crates",
            Self::Native => "native",
            Self::Android => "android",
            Self::Web => "web",
        }
    }

    pub fn rerun_command(self) -> String {
        format!("cargo gate:{}", self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GateOptions {
    pub targets: Vec<GateTarget>,
    pub dry_run: bool,
    pub run_hello_world: bool,
    pub json: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetSummary {
    pub target: GateTarget,
    pub ok: bool,
    pub duration_ms: u128,
    pub steps: usize,
    pub error: Option<String>,
}

#[derive(Debug)]
pub struct GateRunner {
    pub root: PathBuf,
    pub dry_run: bool,
    pub run_hello_world: bool,
    pub json: bool,
    color_mode: String,
    step_counter: AtomicUsize,
}

impl GateRunner {
    pub fn new(root: PathBuf, dry_run: bool, run_hello_world: bool, json: bool) -> Self {
        let color_mode = resolve_cargo_term_color(
            env::var("CARGO_TERM_COLOR").ok().as_deref(),
            env::var_os("NO_COLOR").is_some(),
            io::stdout().is_terminal() && !json,
        );
        Self {
            root,
            dry_run,
            run_hello_world,
            json,
            color_mode,
            step_counter: AtomicUsize::new(0),
        }
    }

    pub fn reset_step_counter(&self) {
        self.step_counter.store(0, Ordering::Relaxed);
    }

    pub fn steps_run(&self) -> usize {
        self.step_counter.load(Ordering::Relaxed)
    }

    pub fn log_line(&self, msg: &str) {
        if self.json {
            eprintln!("{msg}");
        } else {
            println!("{msg}");
        }
    }

    pub fn step(&self, target: &str, title: &str) {
        self.step_counter.fetch_add(1, Ordering::Relaxed);
        self.log_line(&format!("\n==> [{target}] {title}"));
    }

    pub fn cargo(&self, args: &[&str]) -> Result<(), String> {
        self.exec("cargo", args, &[])
    }

    pub fn exec(
        &self,
        program: &str,
        args: &[&str],
        extra_env: &[(&str, &str)],
    ) -> Result<(), String> {
        self.exec_in(&self.root, program, args, extra_env)
    }

    pub fn exec_in(
        &self,
        dir: &Path,
        program: &str,
        args: &[&str],
        extra_env: &[(&str, &str)],
    ) -> Result<(), String> {
        if self.dry_run {
            if dir == self.root {
                self.log_line(&format!("  [dry-run] {program} {}", args.join(" ")));
            } else {
                self.log_line(&format!(
                    "  [dry-run] (cd {} && {program} {})",
                    dir.display(),
                    args.join(" ")
                ));
            }
            return Ok(());
        }

        let mut cmd = Command::new(program);
        cmd.current_dir(dir)
            .args(args)
            .env("CARGO_TERM_COLOR", &self.color_mode)
            .env("CARGO_INCREMENTAL", env_or("CARGO_INCREMENTAL", "0"))
            .env(
                "CARGO_PROFILE_DEV_DEBUG",
                env_or("CARGO_PROFILE_DEV_DEBUG", "0"),
            );
        if self.json {
            cmd.stdout(Stdio::from(io::stderr()));
        }
        for &(k, v) in extra_env {
            cmd.env(k, v);
        }

        let status = cmd
            .status()
            .map_err(|e| format!("无法启动 `{program} {}`: {e}", args.join(" ")))?;
        if !status.success() {
            return Err(format!(
                "命令失败（exit {:?}）: {program} {}",
                status.code(),
                args.join(" ")
            ));
        }
        Ok(())
    }

    pub fn assert_tree_excludes(&self, args: &[&str], forbidden: &[&str]) -> Result<(), String> {
        if self.dry_run {
            self.log_line(&format!(
                "  [dry-run] cargo {} (禁止出现: {})",
                args.join(" "),
                forbidden.join(", ")
            ));
            return Ok(());
        }
        let output = Command::new("cargo")
            .current_dir(&self.root)
            .args(args)
            .output()
            .map_err(|e| format!("无法执行 `cargo {}`: {e}", args.join(" ")))?;
        if !output.status.success() {
            return Err(format!(
                "`cargo {}` 失败:\n{}",
                args.join(" "),
                String::from_utf8_lossy(&output.stderr)
            ));
        }
        let stdout = String::from_utf8_lossy(&output.stdout);
        for token in forbidden {
            if stdout.contains(token) {
                return Err(format!(
                    "依赖树审计失败：`cargo {}` 检测到禁止依赖 `{}`",
                    args.join(" "),
                    token.trim()
                ));
            }
        }
        Ok(())
    }
}

pub fn resolve_cargo_term_color(
    explicit: Option<&str>,
    no_color: bool,
    interactive_tty: bool,
) -> String {
    if let Some(val) = explicit.filter(|v| !v.is_empty()) {
        return val.to_string();
    }
    if no_color || !interactive_tty {
        "never".to_string()
    } else {
        "always".to_string()
    }
}

pub fn format_summary_json(
    ok: bool,
    dry_run: bool,
    duration_ms: u128,
    summaries: &[TargetSummary],
    failed_target: Option<GateTarget>,
    error: Option<&str>,
) -> String {
    let mut out = String::from("{");
    out.push_str(&format!(
        "\"ok\":{ok},\"dry_run\":{dry_run},\"duration_ms\":{duration_ms},\"targets\":["
    ));
    for (idx, item) in summaries.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str(&format!(
            "{{\"target\":\"{}\",\"ok\":{},\"duration_ms\":{},\"steps\":{}",
            item.target.as_str(),
            item.ok,
            item.duration_ms,
            item.steps
        ));
        if let Some(ref err) = item.error {
            out.push_str(&format!(",\"error\":\"{}\"", escape_json(err)));
        }
        out.push('}');
    }
    out.push(']');
    match failed_target {
        Some(t) => {
            out.push_str(&format!(
                ",\"failed_target\":\"{}\",\"rerun\":\"{}\"",
                t.as_str(),
                t.rerun_command()
            ));
        }
        None => {
            out.push_str(",\"failed_target\":null,\"rerun\":null");
        }
    }
    match error {
        Some(err) => out.push_str(&format!(",\"error\":\"{}\"", escape_json(err))),
        None => out.push_str(",\"error\":null"),
    }
    out.push('}');
    out
}

pub fn escape_json(input: &str) -> String {
    let mut escaped = String::with_capacity(input.len());
    for ch in input.chars() {
        match ch {
            '"' => escaped.push_str("\\\""),
            '\\' => escaped.push_str("\\\\"),
            '\n' => escaped.push_str("\\n"),
            '\r' => escaped.push_str("\\r"),
            '\t' => escaped.push_str("\\t"),
            c if (c as u32) < 0x20 => escaped.push_str(&format!("\\u{:04x}", c as u32)),
            c => escaped.push(c),
        }
    }
    escaped
}

pub fn binary_exists(name: &str) -> bool {
    let checker = if cfg!(windows) { "where" } else { "which" };
    Command::new(checker)
        .arg(name)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .map(|s| s.success())
        .unwrap_or(false)
}

pub fn ensure_binary(name: &str, desc: &str) -> Result<(), String> {
    if binary_exists(name) {
        Ok(())
    } else {
        Err(format!("缺少 `{name}`（{desc}），请先安装后再运行门禁"))
    }
}

pub fn ensure_rust_targets(required: &[&str]) -> Result<(), String> {
    let output = Command::new("rustup")
        .args(["target", "list", "--installed"])
        .output()
        .map_err(|e| format!("无法执行 `rustup target list --installed`: {e}"))?;
    if !output.status.success() {
        return Err("`rustup target list --installed` 执行失败".to_string());
    }
    let installed = String::from_utf8_lossy(&output.stdout);
    let missing: Vec<&str> = required
        .iter()
        .copied()
        .filter(|t| !installed.lines().any(|line| line.trim() == *t))
        .collect();
    if missing.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "缺少 Rust target: {}（请运行: rustup target add {}）",
            missing.join(", "),
            missing.join(" ")
        ))
    }
}

pub fn detect_android_env() -> Vec<(String, String)> {
    let mut vars = Vec::new();
    let android_home = env::var("ANDROID_HOME")
        .ok()
        .filter(|v| !v.is_empty())
        .or_else(|| {
            let home = env::var("HOME").ok()?;
            let candidates = [
                PathBuf::from(&home).join("Library/Android/sdk"),
                PathBuf::from(&home).join("Android/Sdk"),
            ];
            candidates
                .into_iter()
                .find(|p| p.is_dir())
                .map(|p| p.to_string_lossy().into_owned())
        });

    if let Some(ref sdk) = android_home {
        if env::var("ANDROID_HOME")
            .ok()
            .filter(|v| !v.is_empty())
            .is_none()
        {
            vars.push(("ANDROID_HOME".to_string(), sdk.clone()));
        }
        if env::var("ANDROID_NDK_HOME")
            .ok()
            .filter(|v| !v.is_empty())
            .is_none()
        {
            let ndk_dir = Path::new(sdk).join("ndk");
            if let Ok(entries) = std::fs::read_dir(&ndk_dir) {
                let mut versions: Vec<PathBuf> = entries
                    .filter_map(|e| e.ok().map(|e| e.path()))
                    .filter(|p| p.is_dir())
                    .collect();
                versions.sort();
                if let Some(latest) = versions.pop() {
                    vars.push((
                        "ANDROID_NDK_HOME".to_string(),
                        latest.to_string_lossy().into_owned(),
                    ));
                }
            }
        }
    }
    vars
}

fn env_or(key: &str, default: &str) -> String {
    env::var(key).unwrap_or_else(|_| default.to_string())
}
