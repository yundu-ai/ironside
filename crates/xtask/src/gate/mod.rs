mod crates;
mod runner;
mod targets;
#[cfg(test)]
mod tests;

use std::path::PathBuf;
use std::time::Instant;

pub use runner::{GateOptions, GateRunner, GateTarget, TargetSummary, format_summary_json};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateCommand {
    Help,
    Run(GateOptions),
}

pub fn print_gate_help() {
    println!(
        "\
用法:
  cargo gate [target]... [选项]
  cargo gate:<target> [选项]

说明:
  一键在本地运行与 .github/workflows/ci.yml 及 .github/workflows/web.yml 完全对齐的质量门禁，
  自动注入 CARGO_INCREMENTAL=0 与 CARGO_PROFILE_DEV_DEBUG=0，尊重 NO_COLOR / 非 TTY 环境，
  并自动探测本机 Android SDK/NDK。

可用 target:
  crates      对应 ci.yml `check`（fmt / xtask audit / macOS+Linux+Windows+WASM Clippy / 最小依赖树 / WASM+全工作区+可选特性测试 / 示例 / bindgen / 移动离线契约）
  web         对应 web.yml `web`（apps/web: pnpm typecheck / test / build / oxlint）
  docs        对应 ci.yml `docs-check`（check-quickstart / test_check_quickstart / native_validation）
  native      对应 ci.yml `native-desktop`（平台全特性 / GPU+Software / 核心套件 / budget / debug_mode_e2e / macOS iOS Sim 静态库）
  android     对应 ci.yml `android-check`（bindgen --check + build-android.sh --all --debug --aar）
  ci          完整复刻 ci.yml（docs + crates + native + android，默认）
  all         完整全仓门禁（docs + crates + native + android + web）

常用选项:
  --json              子命令与进度日志走 stderr，stdout 仅输出一行紧凑 JSON 汇总
  --skip-android      从展开后的目标列表中跳过 android
  --run-hello-world   在图形桌面会话也启动 hello-world 示例窗口
  --dry-run           仅打印将要执行的命令清单，不实际运行
  -h, --help          显示此帮助信息

退出码:
  0  全部选定门禁通过
  1  门禁失败或前置环境缺失
  2  命令行参数错误

快捷示例:
  cargo gate:crates
  cargo gate:web
  cargo gate:docs --json
  cargo gate:native
  cargo gate:android
  cargo gate:all
  cargo gate crates web --dry-run"
    );
}

pub fn parse_gate_args(first: &str, rest: &[String]) -> Result<GateCommand, String> {
    let mut raw_tokens = Vec::with_capacity(rest.len() + 1);
    if let Some(suffix) = first.strip_prefix("gate:") {
        if suffix.is_empty() {
            return Err(
                "`gate:` 后缺少 target 名称（例如 `gate:crates` 或 `gate:web`）".to_string(),
            );
        }
        raw_tokens.push(suffix.to_string());
    } else if first != "gate" {
        return Err(format!("未知 gate 入口: {first}"));
    }
    raw_tokens.extend(rest.iter().cloned());

    let mut targets = Vec::new();
    let mut dry_run = false;
    let mut skip_android = false;
    let mut run_hello_world = false;
    let mut json = false;

    for token in raw_tokens {
        match token.as_str() {
            "-h" | "--help" => return Ok(GateCommand::Help),
            "--dry-run" => dry_run = true,
            "--skip-android" => skip_android = true,
            "--run-hello-world" => run_hello_world = true,
            "--json" => json = true,
            name => push_named_targets(name, &mut targets)?,
        }
    }

    if targets.is_empty() {
        push_named_targets("ci", &mut targets)?;
    }

    if skip_android {
        targets.retain(|t| *t != GateTarget::Android);
    }

    Ok(GateCommand::Run(GateOptions {
        targets,
        dry_run,
        run_hello_world,
        json,
    }))
}

fn push_named_targets(name: &str, out: &mut Vec<GateTarget>) -> Result<(), String> {
    let group: &[GateTarget] = match name {
        "docs" | "docs-check" => &[GateTarget::Docs],
        "crates" | "rust" | "check" => &[GateTarget::Crates],
        "native" | "native-desktop" => &[GateTarget::Native],
        "android" | "android-check" => &[GateTarget::Android],
        "web" => &[GateTarget::Web],
        "ci" => &[
            GateTarget::Docs,
            GateTarget::Crates,
            GateTarget::Native,
            GateTarget::Android,
        ],
        "all" => &[
            GateTarget::Docs,
            GateTarget::Crates,
            GateTarget::Native,
            GateTarget::Android,
            GateTarget::Web,
        ],
        other => {
            return Err(format!(
                "不支持的门禁目标 `{other}`（可选: crates, web, docs, native, android, ci, all）"
            ));
        }
    };
    for &t in group {
        if !out.contains(&t) {
            out.push(t);
        }
    }
    Ok(())
}

pub fn run_gate(opts: &GateOptions) -> Result<(), String> {
    let root = workspace_root()?;
    let names: Vec<&str> = opts.targets.iter().map(|t| t.as_str()).collect();
    let runner = GateRunner::new(root, opts.dry_run, opts.run_hello_world, opts.json);
    let total_start = Instant::now();

    runner.log_line("=== Ironside Cargo Gate ===");
    runner.log_line(&format!("Targets: {}", names.join(" ")));
    if opts.dry_run {
        runner.log_line("Mode:    dry-run");
    }

    let mut summaries = Vec::with_capacity(opts.targets.len());
    for &target in &opts.targets {
        runner.reset_step_counter();
        let started = Instant::now();
        let outcome = match target {
            GateTarget::Docs => targets::run_docs(&runner),
            GateTarget::Crates => crates::run_crates(&runner),
            GateTarget::Native => targets::run_native(&runner),
            GateTarget::Android => targets::run_android(&runner),
            GateTarget::Web => targets::run_web(&runner),
        };
        let duration_ms = started.elapsed().as_millis();
        let steps = runner.steps_run();

        match outcome {
            Ok(()) => {
                summaries.push(TargetSummary {
                    target,
                    ok: true,
                    duration_ms,
                    steps,
                    error: None,
                });
            }
            Err(err) => {
                summaries.push(TargetSummary {
                    target,
                    ok: false,
                    duration_ms,
                    steps,
                    error: Some(err.clone()),
                });
                let total_ms = total_start.elapsed().as_millis();
                if opts.json {
                    println!(
                        "{}",
                        format_summary_json(
                            false,
                            opts.dry_run,
                            total_ms,
                            &summaries,
                            Some(target),
                            Some(&err),
                        )
                    );
                } else {
                    print_human_summary(&runner, &summaries, total_ms);
                }
                return Err(format!(
                    "[{}] {}（局部复跑: `{}`）",
                    target.as_str(),
                    err,
                    target.rerun_command()
                ));
            }
        }
    }

    let total_ms = total_start.elapsed().as_millis();
    if opts.json {
        println!(
            "{}",
            format_summary_json(true, opts.dry_run, total_ms, &summaries, None, None)
        );
    } else {
        print_human_summary(&runner, &summaries, total_ms);
        runner.log_line(&format!(
            "\n=== 全部选定门禁通过 ({}, 总耗时 {}) ===",
            names.join(" "),
            format_duration(total_ms)
        ));
    }
    Ok(())
}

fn print_human_summary(runner: &GateRunner, summaries: &[TargetSummary], total_ms: u128) {
    runner.log_line("\n--- 门禁耗时汇总 ---");
    for item in summaries {
        let badge = if item.ok { "PASS" } else { "FAIL" };
        runner.log_line(&format!(
            "  [{badge}] {:<8} {:>8} ({} steps)",
            item.target.as_str(),
            format_duration(item.duration_ms),
            item.steps
        ));
    }
    runner.log_line(&format!("  [TOTAL] {}", format_duration(total_ms)));
}

fn format_duration(ms: u128) -> String {
    if ms < 1_000 {
        format!("{ms}ms")
    } else {
        format!("{:.2}s", ms as f64 / 1_000.0)
    }
}

fn workspace_root() -> Result<PathBuf, String> {
    let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .map(PathBuf::from)
        .ok_or_else(|| format!("无法从 {} 定位仓库根目录", manifest_dir.display()))
}
