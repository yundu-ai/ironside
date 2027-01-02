//! Single source of truth for release verification gates shared by:
//! - Local `cargo release <ver> [--dry-run]`
//! - Local/CI `cargo xtask verify-release [--allow-dirty]`
//! - GitHub Actions `.github/workflows/release.yml`

use std::path::Path;

use crate::bindgen::{BindgenArgs, run_bindgen};

use super::{capture_stdout, run_audit_at, run_cmd, workspace_root};

const WASM_TARGETS: &[&str] = &["wasm32-unknown-unknown", "wasm32-wasip2"];

const WASM_TIER_A_PACKAGES: &[&str] = &[
    "-p",
    "ironside-reactivity",
    "-p",
    "ironside-debug",
    "-p",
    "ironside-core",
    "-p",
    "ironside-kernel",
    "-p",
    "ironside-engine",
    "-p",
    "ironside-widget",
    "-p",
    "ironside-widget-macros",
    "-p",
    "ironside-protocol",
];

const WASM_WASIP2_TEST_PACKAGES: &[&str] = &[
    "-p",
    "ironside-reactivity",
    "-p",
    "ironside-core",
    "-p",
    "ironside-kernel",
    "-p",
    "ironside-engine",
    "-p",
    "ironside-widget",
    "-p",
    "ironside-protocol",
];

const FORBIDDEN_MINIMAL_DEPS: &[&str] = &["winit ", "web-sys ", "wasm-bindgen ", "js-sys ", "wry "];
const FORBIDDEN_DEFAULT_WEB_DEPS: &[&str] = &["web-sys ", "wasm-bindgen ", "js-sys ", "wry "];

pub(crate) fn print_verify_release_help() {
    println!(
        "Ironside 统一发版门禁校验 CLI（本地 release --dry-run 与 GitHub Actions release.yml 单一真源）\n\n\
         用法:\n\
         \x20 cargo xtask verify-release                  # 严格模式（要求工作区干净，GitHub Actions release.yml 默认）\n\
         \x20 cargo xtask verify-release --allow-dirty    # 允许脏工作区执行 crates.io publish --dry-run"
    );
}

pub(crate) fn run_verify_release_cli(raw_args: &[String]) -> Result<(), String> {
    let mut allow_dirty = false;
    for arg in raw_args {
        match arg.as_str() {
            "-h" | "--help" => {
                print_verify_release_help();
                return Ok(());
            }
            "--allow-dirty" => allow_dirty = true,
            other => {
                return Err(format!(
                    "未知参数 `{other}`（仅支持 `--allow-dirty` / `--help`）"
                ));
            }
        }
    }

    let root = workspace_root()?;
    run_verify_release(&root, allow_dirty)
}

/// Runs the complete release verification pipeline shared by local `cargo release` and CI.
pub(crate) fn run_verify_release(root: &Path, allow_dirty: bool) -> Result<(), String> {
    println!("\n[Gate 1/7] 代码格式校验 (cargo fmt)...");
    run_cmd(root, "cargo", &["fmt", "--all", "--", "--check"])?;

    println!("\n[Gate 2/7] 架构、零残留、治理与源码结构审计 (8/8) + 文档元数据一致性...");
    run_audit_at(root)?;
    run_docs_metadata_gates(root)?;

    println!("\n[Gate 3/7] 全量 Clippy（宿主 + 跨平台 + WebAssembly）...");
    run_clippy_gates(root)?;

    println!("\n[Gate 4/7] 最小 no-default-features 构建与零 winit / 零 Web DOM 校验...");
    run_minimal_slice_gates(root)?;

    println!("\n[Gate 5/7] 全量测试（Workspace + wasm32-wasip2 + Optional Features）...");
    run_test_gates(root)?;

    println!("\n[Gate 6/7] Facade 示例构建运行与声明式 ABI 绑定零漂移校验...");
    run_cmd(
        root,
        "cargo",
        &["build", "-p", "ironside-ui", "--examples", "--locked"],
    )?;
    run_cmd(
        root,
        "cargo",
        &[
            "run",
            "-p",
            "ironside-ui",
            "--example",
            "hello-world",
            "--locked",
        ],
    )?;
    run_bindgen(&BindgenArgs { check: true })?;

    println!("\n[Gate 7/7] crates.io 打包干跑（不上传）...");
    let mut publish_args = vec!["publish", "--workspace", "--dry-run", "--locked"];
    if allow_dirty {
        publish_args.push("--allow-dirty");
    }
    run_cmd(root, "cargo", &publish_args)
}

fn run_docs_metadata_gates(root: &Path) -> Result<(), String> {
    run_cmd(root, "python3", &["scripts/check-quickstart.py"])?;
    run_cmd(root, "python3", &["-B", "scripts/test_check_quickstart.py"])?;
    run_cmd(
        root,
        "python3",
        &[
            "-B",
            "-m",
            "unittest",
            "discover",
            "-s",
            "scripts/native_validation",
        ],
    )
}

fn cross_clippy_targets() -> &'static [&'static str] {
    if cfg!(target_os = "linux") {
        &["x86_64-pc-windows-msvc"]
    } else if cfg!(target_os = "windows") {
        &["x86_64-unknown-linux-gnu"]
    } else {
        &["x86_64-unknown-linux-gnu", "x86_64-pc-windows-msvc"]
    }
}

fn run_clippy_gates(root: &Path) -> Result<(), String> {
    run_cmd(
        root,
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

    for target in cross_clippy_targets() {
        run_cmd(
            root,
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

    for target in WASM_TARGETS {
        let mut args = vec!["clippy"];
        args.extend_from_slice(WASM_TIER_A_PACKAGES);
        args.extend_from_slice(&["--target", target, "--locked", "--", "-D", "warnings"]);
        run_cmd(root, "cargo", &args)?;

        run_cmd(
            root,
            "cargo",
            &[
                "clippy",
                "-p",
                "ironside-render-terminal",
                "--target",
                target,
                "--locked",
                "--",
                "-D",
                "warnings",
            ],
        )?;
    }

    run_cmd(
        root,
        "cargo",
        &[
            "clippy",
            "-p",
            "ironside-render-software",
            "--target",
            "wasm32-unknown-unknown",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
    )?;
    run_cmd(
        root,
        "cargo",
        &[
            "clippy",
            "-p",
            "ironside-ui",
            "--target",
            "wasm32-unknown-unknown",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
    )?;
    run_cmd(
        root,
        "cargo",
        &[
            "clippy",
            "-p",
            "ironside-ui",
            "--features",
            "wasm-debug-host",
            "--target",
            "wasm32-unknown-unknown",
            "--locked",
            "--",
            "-D",
            "warnings",
        ],
    )
}

fn run_minimal_slice_gates(root: &Path) -> Result<(), String> {
    run_cmd(
        root,
        "cargo",
        &[
            "check",
            "-p",
            "ironside-platform",
            "--no-default-features",
            "--locked",
        ],
    )?;
    run_cmd(
        root,
        "cargo",
        &[
            "check",
            "-p",
            "ironside-ui",
            "--no-default-features",
            "--features",
            "bitmap",
            "--locked",
        ],
    )?;

    assert_cargo_tree_excludes(
        root,
        &[
            "tree",
            "-p",
            "ironside-ui",
            "--no-default-features",
            "--features",
            "bitmap",
            "--edges",
            "normal",
            "--locked",
        ],
        FORBIDDEN_MINIMAL_DEPS,
        "minimal bitmap slice",
    )?;
    assert_cargo_tree_excludes(
        root,
        &["tree", "-p", "ironside-ui", "--edges", "normal", "--locked"],
        FORBIDDEN_DEFAULT_WEB_DEPS,
        "default native ironside-ui",
    )
}

fn assert_cargo_tree_excludes(
    root: &Path,
    args: &[&str],
    forbidden: &[&str],
    label: &str,
) -> Result<(), String> {
    let tree = capture_stdout(root, "cargo", args)?;
    for dep in forbidden {
        if tree.contains(dep) {
            return Err(format!(
                "{label} 依赖树违规引入了 `{}`（`cargo {}`）",
                dep.trim(),
                args.join(" ")
            ));
        }
    }
    Ok(())
}

fn run_test_gates(root: &Path) -> Result<(), String> {
    let mut wasip2_test_args = vec!["test"];
    wasip2_test_args.extend_from_slice(WASM_WASIP2_TEST_PACKAGES);
    wasip2_test_args.extend_from_slice(&["--target", "wasm32-wasip2", "--locked"]);
    run_cmd(root, "cargo", &wasip2_test_args)?;

    run_cmd(
        root,
        "cargo",
        &[
            "test",
            "-p",
            "ironside-kernel",
            "--features",
            "async-handle",
            "--target",
            "wasm32-wasip2",
            "--locked",
        ],
    )?;

    run_cmd(root, "cargo", &["test", "--workspace", "--locked"])?;

    run_cmd(
        root,
        "cargo",
        &[
            "test",
            "-p",
            "ironside-reactivity",
            "--features",
            "debug",
            "--locked",
        ],
    )?;
    run_cmd(
        root,
        "cargo",
        &[
            "test",
            "-p",
            "ironside-ui",
            "--features",
            "debug",
            "--locked",
        ],
    )?;
    run_cmd(
        root,
        "cargo",
        &[
            "test",
            "-p",
            "ironside-kernel",
            "--features",
            "sqlite-store,async-handle",
            "--locked",
        ],
    )?;
    run_cmd(
        root,
        "cargo",
        &[
            "test",
            "-p",
            "ironside-protocol",
            "--features",
            "http,otel,otel-otlp",
            "--locked",
        ],
    )?;
    run_cmd(
        root,
        "cargo",
        &[
            "test",
            "-p",
            "ironside-plugins",
            "--features",
            "wasm-sandbox",
            "--locked",
        ],
    )?;

    let platform_features = if cfg!(any(target_os = "macos", target_os = "windows")) {
        "a11y-accesskit,desktop-services,desktop-menus,desktop-tray"
    } else {
        "a11y-accesskit,desktop-services"
    };
    run_cmd(
        root,
        "cargo",
        &[
            "test",
            "-p",
            "ironside-platform",
            "--features",
            platform_features,
            "--locked",
        ],
    )?;

    run_cmd(
        root,
        "cargo",
        &[
            "test",
            "-p",
            "ironside-ui",
            "--features",
            "a11y-accesskit,http,wasm-sandbox,desktop-services",
            "--locked",
        ],
    )
}
