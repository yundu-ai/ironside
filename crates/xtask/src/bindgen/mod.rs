//! Zero-dependency declarative cross-language ABI binding generator (`cargo xtask bindgen`).
//!
//! Reads the Rust single source of truth (`crates/ui/src/mobile_bridge/abi_schema.rs`) and
//! deterministically generates or drift-checks Layer B control-plane bindings for:
//! - iOS Swift (`platform-shells/ios/Generated/IronsideControlPlane.swift`)
//! - Android Kotlin + UTF-8-safe JNI (`IronsideControlPlane.kt` + `ironside_control_jni_gen.c`)
//! - HarmonyOS ArkTS + TypeScript defs + N-API (`IronsideControlPlane.ets` + `index.d.ts` + `ironside_control_napi_gen.c`)

pub(crate) mod arkts;
pub(crate) mod jni;
pub(crate) mod kotlin;
pub(crate) mod napi;
pub(crate) mod parser;
pub(crate) mod schema;
pub(crate) mod swift;

#[cfg(test)]
mod tests;

use std::fs;
use std::path::{Path, PathBuf};

use crate::package::workspace_root;

pub(crate) const SCHEMA_REL_PATH: &str = "crates/ui/src/mobile_bridge/abi_schema.rs";

pub(crate) const SWIFT_OUT_REL: &str = "platform-shells/ios/Generated/IronsideControlPlane.swift";
pub(crate) const KOTLIN_OUT_REL: &str = "platform-shells/android/ironside-shell/src/main/java/ai/yundu/ironside/generated/IronsideControlPlane.kt";
pub(crate) const JNI_C_OUT_REL: &str =
    "platform-shells/android/ironside-shell/src/main/cpp/ironside_control_jni_gen.c";
pub(crate) const ARKTS_OUT_REL: &str =
    "platform-shells/harmonyos/ironside/src/main/ets/generated/IronsideControlPlane.ets";
pub(crate) const ARKTS_DTS_OUT_REL: &str =
    "platform-shells/harmonyos/ironside/src/main/ets/generated/index.d.ts";
pub(crate) const NAPI_C_OUT_REL: &str =
    "platform-shells/harmonyos/ironside/src/main/cpp/ironside_control_napi_gen.c";

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct BindgenArgs {
    pub(crate) check: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum BindgenCommand {
    Help,
    Run(BindgenArgs),
}

pub(crate) fn print_bindgen_help() {
    println!(
        "Ironside 声明式跨语言 ABI 绑定生成器 (ADR-0030)\n\n\
         用法:\n\
         \x20 cargo run -p ironside-xtask -- bindgen           # 从 abi_schema.rs 重新生成三端 Layer B 控制面绑定\n\
         \x20 cargo run -p ironside-xtask -- bindgen --check   # 零漂移校验（任何差异立即以非零状态码退出）\n\n\
         单一真源:\n\
         \x20 {SCHEMA_REL_PATH}\n\n\
         生成目标:\n\
         \x20 - {SWIFT_OUT_REL}\n\
         \x20 - {KOTLIN_OUT_REL}\n\
         \x20 - {JNI_C_OUT_REL}\n\
         \x20 - {ARKTS_OUT_REL}\n\
         \x20 - {ARKTS_DTS_OUT_REL}\n\
         \x20 - {NAPI_C_OUT_REL}"
    );
}

pub(crate) fn parse_bindgen_args(args: &[String]) -> Result<BindgenCommand, String> {
    let mut check = false;
    for arg in args {
        match arg.as_str() {
            "-h" | "--help" => return Ok(BindgenCommand::Help),
            "--check" => check = true,
            other => return Err(format!("未知 bindgen 选项 `{other}`")),
        }
    }
    Ok(BindgenCommand::Run(BindgenArgs { check }))
}

/// Generates all 6 target outputs in memory from `abi_schema.rs` under `root`.
pub(crate) fn render_all_bindings(root: &Path) -> Result<Vec<(String, String)>, String> {
    let schema_path = root.join(SCHEMA_REL_PATH);
    let src = fs::read_to_string(&schema_path)
        .map_err(|e| format!("读取单一真源 `{}` 失败: {e}", schema_path.display()))?;
    let doc = parser::parse_abi_schema(&src)?;
    Ok(vec![
        (SWIFT_OUT_REL.to_string(), swift::render_swift(&doc)),
        (KOTLIN_OUT_REL.to_string(), kotlin::render_kotlin(&doc)),
        (JNI_C_OUT_REL.to_string(), jni::render_jni_c(&doc)),
        (ARKTS_OUT_REL.to_string(), arkts::render_harmonyos_ets(&doc)),
        (
            ARKTS_DTS_OUT_REL.to_string(),
            arkts::render_harmonyos_dts(&doc),
        ),
        (NAPI_C_OUT_REL.to_string(), napi::render_napi_c(&doc)),
    ])
}

fn first_diff_line(expected: &str, actual: &str) -> usize {
    let mut exp_lines = expected.lines();
    let mut act_lines = actual.lines();
    let mut line_no = 1usize;
    loop {
        match (exp_lines.next(), act_lines.next()) {
            (Some(e), Some(a)) if e == a => line_no += 1,
            (None, None) => return line_no,
            _ => return line_no,
        }
    }
}

pub(crate) fn execute_bindgen(root: &Path, args: &BindgenArgs) -> Result<Vec<PathBuf>, String> {
    let outputs = render_all_bindings(root)?;
    let mut touched = Vec::with_capacity(outputs.len());
    let mut drifted = Vec::new();

    for (rel, expected) in outputs {
        let abs = root.join(&rel);
        if args.check {
            match fs::read_to_string(&abs) {
                Ok(actual) if actual == expected => {}
                Ok(actual) => {
                    let line = first_diff_line(&expected, &actual);
                    drifted.push(format!(
                        "{rel} (内容与 abi_schema.rs 漂移, first diff at line {line})"
                    ));
                }
                Err(_) => drifted.push(format!("{rel} (文件缺失)")),
            }
        } else {
            if let Some(parent) = abs.parent() {
                fs::create_dir_all(parent)
                    .map_err(|e| format!("创建目录 `{}` 失败: {e}", parent.display()))?;
            }
            fs::write(&abs, expected)
                .map_err(|e| format!("写入生成文件 `{}` 失败: {e}", abs.display()))?;
        }
        touched.push(abs);
    }

    if !drifted.is_empty() {
        return Err(format!(
            "跨语言 ABI 绑定零漂移校验失败，请运行 `cargo run -p ironside-xtask -- bindgen` 刷新:\n  - {}",
            drifted.join("\n  - ")
        ));
    }

    Ok(touched)
}

pub(crate) fn run_bindgen(args: &BindgenArgs) -> Result<(), String> {
    let root = workspace_root()?;
    let paths = execute_bindgen(&root, args)?;
    if args.check {
        println!(
            "[OK] 声明式 ABI 绑定零漂移校验通过（{} 个三端生成文件与 {SCHEMA_REL_PATH} 100% 一致）",
            paths.len()
        );
    } else {
        println!(
            "=== Ironside 声明式跨语言 ABI 绑定已生成 ({} 个文件) ===",
            paths.len()
        );
        for p in &paths {
            println!("  - {}", p.display());
        }
    }
    Ok(())
}
