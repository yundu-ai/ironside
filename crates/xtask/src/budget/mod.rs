//! Six-metric performance & binary-size budget audit command (`cargo xtask budget`, ADR-0037 §4).

mod slice;

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::package::workspace_root;

use slice::{
    MinimalSliceDepAudit, format_minimal_slice_json, measure_minimal_slice_deps,
    report_minimal_slice_deps,
};

/// Target stripped arm64 minimal native core staticlib size budget (`<= 8 MB`).
pub(crate) const ARM64_STATICLIB_BUDGET_BYTES: u64 = 8 * 1024 * 1024;

const METRIC_PREFIX: &str = "IRONSIDE_BUDGET_METRIC ";

#[derive(Debug, Clone, PartialEq, Eq)]
struct BudgetOptions {
    json_mode: bool,
    strict_size: bool,
    allow_size_overrun: bool,
    release_profile: bool,
    show_help: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum MetricValue {
    Int(u64),
    Float(String),
    Text(String),
}

type ParsedMetrics = BTreeMap<String, Vec<(String, MetricValue)>>;

#[derive(Debug, Clone, PartialEq, Eq)]
struct StaticlibAudit {
    status: &'static str,
    artifact_kind: &'static str,
    path: Option<PathBuf>,
    bytes: Option<u64>,
    budget_bytes: u64,
    within_budget: Option<bool>,
    strict_enforced: bool,
    overrun_allowed: bool,
}

impl StaticlibAudit {
    fn failed_gate(&self) -> bool {
        self.within_budget == Some(false) && self.strict_enforced && !self.overrun_allowed
    }
}

pub(crate) fn print_budget_help() {
    println!(
        "Ironside 6-Metric Performance & Binary Size Budget Audit (ADR-0037 §4)\n\n\
         用法:\n  \
           cargo run -p ironside-xtask --locked -- budget [--json] [--strict-size] [--allow-size-overrun] [--debug]\n\n\
         说明:\n  \
           1. 默认以 --release 模式执行 5 项确定性性能预算测试（10k 变高列表、千节点全管线、静态 5s 0 帧、86 图元 GPU 冷启动与稳态帧）并采集结构化实测指标\n  \
           2. 如实核验并上报移动端 arm64 静态库体积（目标 stripped <= 8.00 MB）；传入 --strict-size 时若超限则直接失败退出（除非同时显式传入 --allow-size-overrun）"
    );
}

fn parse_budget_args(args: &[String]) -> Result<BudgetOptions, String> {
    let mut opts = BudgetOptions {
        json_mode: false,
        strict_size: false,
        allow_size_overrun: false,
        release_profile: true,
        show_help: false,
    };
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => opts.show_help = true,
            "--json" => opts.json_mode = true,
            "--strict-size" => opts.strict_size = true,
            "--allow-size-overrun" => opts.allow_size_overrun = true,
            "--release" => opts.release_profile = true,
            "--debug" => opts.release_profile = false,
            other => return Err(format!("未知的 budget 参数: `{other}`")),
        }
    }
    Ok(opts)
}

pub(crate) fn run_budget(args: &[String]) -> Result<(), String> {
    let opts = parse_budget_args(args)?;
    if opts.show_help {
        print_budget_help();
        return Ok(());
    }

    let root = workspace_root()?;
    let profile = if opts.release_profile {
        "release"
    } else {
        "debug"
    };

    let mut cargo_args = vec!["test"];
    if opts.release_profile {
        cargo_args.push("--release");
    }
    cargo_args.extend([
        "-p",
        "ironside-testing",
        "--test",
        "perf_budgets",
        "--locked",
        "--",
        "--nocapture",
    ]);

    let output = Command::new("cargo")
        .current_dir(&root)
        .args(&cargo_args)
        .output()
        .map_err(|e| format!("启动 perf_budgets 测试失败: {e}"))?;

    let stdout = String::from_utf8_lossy(&output.stdout);
    let stderr = String::from_utf8_lossy(&output.stderr);
    let metrics = parse_budget_metrics(&stdout);
    let slice_deps = measure_minimal_slice_deps(&root);
    let staticlib = evaluate_staticlib_audit(
        find_arm64_staticlib(&root),
        ARM64_STATICLIB_BUDGET_BYTES,
        opts.strict_size,
        opts.allow_size_overrun,
    );

    if !output.status.success() {
        if !stdout.is_empty() {
            eprintln!("{stdout}");
        }
        if !stderr.is_empty() {
            eprintln!("{stderr}");
        }
        if opts.json_mode {
            println!(
                "{}",
                format_budget_json(false, profile, false, &metrics, &staticlib, &slice_deps)
            );
        }
        return Err(format!(
            "perf_budgets ({profile}) 性能预算测试未通过 (exit={:?})",
            output.status.code()
        ));
    }

    let ok = !staticlib.failed_gate();
    if opts.json_mode {
        println!(
            "{}",
            format_budget_json(ok, profile, true, &metrics, &staticlib, &slice_deps)
        );
    } else {
        println!("[OK] 确定性 5 项运行时性能预算测试全部通过 (profile={profile})");
        report_metrics(&metrics);
        report_minimal_slice_deps(&slice_deps);
        report_arm64_size(&root, &staticlib);
    }

    if staticlib.failed_gate() {
        let bytes = staticlib.bytes.unwrap_or(0);
        let mb = bytes as f64 / (1024.0 * 1024.0);
        let path_str = staticlib
            .path
            .as_deref()
            .map(|p| p.strip_prefix(&root).unwrap_or(p).display().to_string())
            .unwrap_or_else(|| "<unknown>".to_string());
        return Err(format!(
            "arm64 静态库 `{path_str}` 体积 {mb:.2} MB ({bytes} bytes) 超出 8.00 MB ({} bytes) 预算；若需临时放行请显式传 --allow-size-overrun",
            staticlib.budget_bytes
        ));
    }

    Ok(())
}

fn find_arm64_staticlib(root: &Path) -> Option<(PathBuf, u64)> {
    let candidates = [
        root.join("target/aarch64-apple-ios/release/libironside_ui.a"),
        root.join("platform-shells/ios/build/IronsideCore.xcframework/ios-arm64/libironside_ui.a"),
        root.join(
            "platform-shells/ios/build/IronsideCore.xcframework/ios-arm64/libironside_ui_dev.a",
        ),
    ];
    candidates
        .iter()
        .find_map(|p| fs::metadata(p).ok().map(|m| (p.clone(), m.len())))
}

fn evaluate_staticlib_audit(
    found: Option<(PathBuf, u64)>,
    budget_bytes: u64,
    strict_size: bool,
    allow_size_overrun: bool,
) -> StaticlibAudit {
    match found {
        Some((path, bytes)) => {
            let within = bytes <= budget_bytes;
            let is_unlinked_archive = path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("a"));
            let artifact_kind = if is_unlinked_archive {
                "unlinked_staticlib_archive"
            } else {
                "stripped_binary"
            };
            let status = if within {
                "within_budget"
            } else if is_unlinked_archive && !strict_size {
                "over_budget_unstripped_archive"
            } else {
                "over_budget"
            };
            // Unlinked `.a` archives carry unstripped object files before linker dead-stripping;
            // enforce hard failure automatically for linked binaries or whenever `--strict-size` is set.
            let strict_enforced = strict_size || !is_unlinked_archive;
            StaticlibAudit {
                status,
                artifact_kind,
                path: Some(path),
                bytes: Some(bytes),
                budget_bytes,
                within_budget: Some(within),
                strict_enforced,
                overrun_allowed: allow_size_overrun && !within,
            }
        }
        None => StaticlibAudit {
            status: "not_built",
            artifact_kind: "none",
            path: None,
            bytes: None,
            budget_bytes,
            within_budget: None,
            strict_enforced: strict_size,
            overrun_allowed: false,
        },
    }
}

fn parse_budget_metrics(stdout: &str) -> ParsedMetrics {
    let mut metrics = ParsedMetrics::new();
    for line in stdout.lines() {
        let Some(rest) = line.trim().strip_prefix(METRIC_PREFIX) else {
            continue;
        };
        let mut id: Option<String> = None;
        let mut fields = Vec::new();
        for token in rest.split_whitespace() {
            let Some((k, v)) = token.split_once('=') else {
                continue;
            };
            if k == "id" {
                id = Some(v.to_string());
                continue;
            }
            let value = if let Ok(n) = v.parse::<u64>() {
                MetricValue::Int(n)
            } else if v.parse::<f64>().is_ok() {
                MetricValue::Float(v.to_string())
            } else {
                MetricValue::Text(v.to_string())
            };
            fields.push((k.to_string(), value));
        }
        if let Some(metric_id) = id {
            metrics.insert(metric_id, fields);
        }
    }
    metrics
}

fn json_escape(input: &str) -> String {
    let mut out = String::with_capacity(input.len() + 2);
    out.push('"');
    for ch in input.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

fn format_metrics_json(metrics: &ParsedMetrics) -> String {
    let mut out = String::from("{");
    for (m_idx, (id, fields)) in metrics.iter().enumerate() {
        if m_idx > 0 {
            out.push(',');
        }
        out.push_str(&json_escape(id));
        out.push_str(":{");
        for (f_idx, (k, v)) in fields.iter().enumerate() {
            if f_idx > 0 {
                out.push(',');
            }
            out.push_str(&json_escape(k));
            out.push(':');
            match v {
                MetricValue::Int(n) => out.push_str(&n.to_string()),
                MetricValue::Float(raw) => out.push_str(raw),
                MetricValue::Text(s) => out.push_str(&json_escape(s)),
            }
        }
        out.push('}');
    }
    out.push('}');
    out
}

fn format_staticlib_json(audit: &StaticlibAudit) -> String {
    let path_json = audit
        .path
        .as_deref()
        .map(|p| json_escape(&p.display().to_string()))
        .unwrap_or_else(|| "null".to_string());
    let bytes_json = audit
        .bytes
        .map(|b| b.to_string())
        .unwrap_or_else(|| "null".to_string());
    let within_json = audit
        .within_budget
        .map(|w| w.to_string())
        .unwrap_or_else(|| "null".to_string());
    let extra = if audit.overrun_allowed {
        ",\"overrun_allowed\":true"
    } else {
        ""
    };
    format!(
        "{{\"status\":{},\"artifact_kind\":{},\"path\":{path_json},\"bytes\":{bytes_json},\"budget_bytes\":{},\"within_budget\":{within_json},\"strict_enforced\":{}{extra}}}",
        json_escape(audit.status),
        json_escape(audit.artifact_kind),
        audit.budget_bytes,
        audit.strict_enforced
    )
}

fn format_budget_json(
    ok: bool,
    profile: &str,
    perf_budgets_passed: bool,
    metrics: &ParsedMetrics,
    staticlib: &StaticlibAudit,
    slice_deps: &MinimalSliceDepAudit,
) -> String {
    format!(
        "{{\"ok\":{ok},\"profile\":{},\"perf_budgets_passed\":{perf_budgets_passed},\"metrics\":{},\"minimal_slice_deps\":{},\"arm64_staticlib\":{}}}",
        json_escape(profile),
        format_metrics_json(metrics),
        format_minimal_slice_json(slice_deps),
        format_staticlib_json(staticlib)
    )
}

fn report_metrics(metrics: &ParsedMetrics) {
    for (id, fields) in metrics {
        let summary: Vec<String> = fields
            .iter()
            .map(|(k, v)| match v {
                MetricValue::Int(n) => format!("{k}={n}"),
                MetricValue::Float(raw) => format!("{k}={raw}"),
                MetricValue::Text(s) => format!("{k}={s}"),
            })
            .collect();
        println!("  - {id}: {}", summary.join(", "));
    }
}

fn report_arm64_size(root: &Path, audit: &StaticlibAudit) {
    match (&audit.path, audit.bytes) {
        (Some(path), Some(bytes)) => {
            let rel = path.strip_prefix(root).unwrap_or(path);
            let mb = bytes as f64 / (1024.0 * 1024.0);
            let budget_mb = audit.budget_bytes as f64 / (1024.0 * 1024.0);
            let tag = match audit.within_budget {
                Some(true) => "PASS",
                Some(false) if !audit.failed_gate() => "WARN",
                _ => "FAIL",
            };
            if audit.within_budget == Some(false) {
                let over_mb = mb - budget_mb;
                println!(
                    "[{tag}] [OVER-BUDGET +{over_mb:.2} MB] arm64 静态库 `{}` = {mb:.2} MB ({bytes} bytes, 目标 <= {budget_mb:.2} MB, status={}, kind={})",
                    rel.display(),
                    audit.status,
                    audit.artifact_kind,
                );
            } else {
                println!(
                    "[{tag}] arm64 静态库 `{}` = {mb:.2} MB ({bytes} bytes, 目标 <= {budget_mb:.2} MB)",
                    rel.display(),
                );
            }
        }
        _ => {
            println!(
                "[INFO] 本机尚未生成 target/aarch64-apple-ios/release/libironside_ui.a（status=not_built，目标 <= 8.00 MB）"
            );
        }
    }
}

#[cfg(test)]
mod tests;
