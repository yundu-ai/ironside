//! Project task auto-discovery (`Cargo.toml`, `package.json`, `.git`) and JSON pipeline recipe
//! import/export for `task-runner`.

use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JobGroup {
    Build,
    Check,
    Test,
    Git,
    Custom,
}

impl JobGroup {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Build => "build",
            Self::Check => "check",
            Self::Test => "test",
            Self::Git => "git",
            Self::Custom => "custom",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Build => "构建",
            Self::Check => "校验",
            Self::Test => "测试",
            Self::Git => "Git",
            Self::Custom => "自定义",
        }
    }

    pub fn parse(raw: &str) -> Self {
        match raw {
            "build" => Self::Build,
            "check" => Self::Check,
            "test" => Self::Test,
            "git" => Self::Git,
            _ => Self::Custom,
        }
    }
}

/// Declarative definition of a single runnable local command job.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JobSpec {
    pub id: String,
    pub name: String,
    pub group: JobGroup,
    pub program: String,
    pub args: Vec<String>,
    pub working_dir: String,
    pub enabled: bool,
}

impl JobSpec {
    pub fn command_line(&self) -> String {
        if self.args.is_empty() {
            self.program.clone()
        } else {
            format!("{} {}", self.program, self.args.join(" "))
        }
    }
}

/// Serializable pipeline recipe saved to / loaded from `.json` files.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PipelineRecipe {
    pub name: String,
    pub max_concurrency: usize,
    pub skip_succeeded: bool,
    pub jobs: Vec<JobSpec>,
}

impl PipelineRecipe {
    pub fn to_pretty_json(&self) -> Result<String, String> {
        serde_json::to_string_pretty(self).map_err(|e| format!("serialize recipe: {e}"))
    }

    pub fn from_json(raw: &str) -> Result<Self, String> {
        serde_json::from_str(raw).map_err(|e| format!("parse recipe json: {e}"))
    }
}

/// Auto-discovers runnable local tasks from `Cargo.toml`, `package.json`, and `.git` under `root`.
pub fn discover_project_jobs(root: &Path) -> Vec<JobSpec> {
    let dir = fs::canonicalize(root)
        .unwrap_or_else(|_| root.to_path_buf())
        .display()
        .to_string();
    let mut jobs = Vec::new();

    if root.join(".git").exists() {
        jobs.push(JobSpec {
            id: "git-status".into(),
            name: "Git 工作树状态".into(),
            group: JobGroup::Git,
            program: "git".into(),
            args: vec!["status".into(), "--short".into(), "--branch".into()],
            working_dir: dir.clone(),
            enabled: true,
        });
        jobs.push(JobSpec {
            id: "git-log".into(),
            name: "Git 最近 10 条提交".into(),
            group: JobGroup::Git,
            program: "git".into(),
            args: vec!["log".into(), "-n".into(), "10".into(), "--oneline".into()],
            working_dir: dir.clone(),
            enabled: true,
        });
        jobs.push(JobSpec {
            id: "git-diff-stat".into(),
            name: "Git 变更统计".into(),
            group: JobGroup::Git,
            program: "git".into(),
            args: vec!["diff".into(), "--stat".into()],
            working_dir: dir.clone(),
            enabled: true,
        });
    }

    if root.join("Cargo.toml").exists() {
        jobs.push(JobSpec {
            id: "cargo-fmt".into(),
            name: "Cargo 格式检查".into(),
            group: JobGroup::Check,
            program: "cargo".into(),
            args: vec!["fmt".into(), "--all".into(), "--".into(), "--check".into()],
            working_dir: dir.clone(),
            enabled: true,
        });
        jobs.push(JobSpec {
            id: "cargo-metadata".into(),
            name: "Cargo 依赖拓扑校验".into(),
            group: JobGroup::Check,
            program: "cargo".into(),
            args: vec![
                "metadata".into(),
                "--format-version".into(),
                "1".into(),
                "--no-deps".into(),
            ],
            working_dir: dir.clone(),
            enabled: true,
        });
        jobs.push(JobSpec {
            id: "cargo-check".into(),
            name: "Cargo Workspace 编译检查".into(),
            group: JobGroup::Build,
            program: "cargo".into(),
            args: vec!["check".into(), "--workspace".into(), "--locked".into()],
            working_dir: dir.clone(),
            enabled: false,
        });
        jobs.push(JobSpec {
            id: "cargo-test-reactivity".into(),
            name: "Cargo 快速单元测试 (reactivity)".into(),
            group: JobGroup::Test,
            program: "cargo".into(),
            args: vec![
                "test".into(),
                "-p".into(),
                "ironside-reactivity".into(),
                "--locked".into(),
            ],
            working_dir: dir.clone(),
            enabled: false,
        });
    }

    let pkg_json = root.join("package.json");
    if let Ok(raw) = fs::read_to_string(&pkg_json)
        && let Ok(val) = serde_json::from_str::<Value>(&raw)
        && let Some(scripts) = val.get("scripts").and_then(Value::as_object)
    {
        for (idx, (script_name, _)) in scripts.iter().take(4).enumerate() {
            jobs.push(JobSpec {
                id: format!("pkg-script-{idx}"),
                name: format!("Package 脚本：{script_name}"),
                group: JobGroup::Build,
                program: "pnpm".into(),
                args: vec!["run".into(), script_name.clone()],
                working_dir: dir.clone(),
                enabled: false,
            });
        }
    }

    // Always include portable quick diagnostic jobs so even an empty directory has real runnable jobs.
    jobs.push(JobSpec {
        id: "diag-rustc".into(),
        name: "Rust 工具链版本".into(),
        group: JobGroup::Check,
        program: "rustc".into(),
        args: vec!["--version".into()],
        working_dir: dir.clone(),
        enabled: true,
    });
    jobs.push(JobSpec {
        id: "diag-cargo".into(),
        name: "Cargo 版本信息".into(),
        group: JobGroup::Check,
        program: "cargo".into(),
        args: vec!["--version".into()],
        working_dir: dir,
        enabled: true,
    });

    jobs
}

/// Splits a simple whitespace-separated argument string respecting single/double quotes.
pub fn split_args(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut cur = String::new();
    let mut quote: Option<char> = None;
    for ch in raw.chars() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => cur.push(ch),
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch.is_whitespace() => {
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
            }
            None => cur.push(ch),
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}
