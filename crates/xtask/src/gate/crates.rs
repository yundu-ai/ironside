use std::env;

use super::runner::{GateRunner, ensure_binary, ensure_rust_targets};

const WASM_TIER_A_CLIPPY_PKGS: &[&str] = &[
    "ironside-reactivity",
    "ironside-debug",
    "ironside-core",
    "ironside-kernel",
    "ironside-engine",
    "ironside-widget",
    "ironside-widget-macros",
    "ironside-protocol",
];

const WASM_TIER_A_TEST_PKGS: &[&str] = &[
    "ironside-reactivity",
    "ironside-core",
    "ironside-kernel",
    "ironside-engine",
    "ironside-widget",
    "ironside-protocol",
];

pub fn run_crates(runner: &GateRunner) -> Result<(), String> {
    runner.step("crates", "检查前置 Rust targets 与 wasmtime");
    if !runner.dry_run {
        let mut required = vec![
            "x86_64-pc-windows-msvc",
            "wasm32-unknown-unknown",
            "wasm32-wasip2",
        ];
        if cfg!(target_os = "macos") {
            required.push("x86_64-unknown-linux-gnu");
        }
        ensure_rust_targets(&required)?;
        ensure_binary("wasmtime", "wasm32-wasip2 测试运行器")?;
    }

    runner.step("crates", "格式检查与 xtask audit (8/8)");
    runner.cargo(&["fmt", "--all", "--", "--check"])?;
    runner.cargo(&["run", "-p", "ironside-xtask", "--locked", "--", "audit"])?;

    run_clippy_matrix(runner)?;
    run_minimal_and_tree_checks(runner)?;
    run_wasm_and_workspace_tests(runner)?;
    run_examples_and_mobile_contract(runner)
}

fn run_clippy_matrix(runner: &GateRunner) -> Result<(), String> {
    runner.step("crates", "Clippy（本机 / Linux / Windows 交叉检查）");
    runner.cargo(&[
        "clippy",
        "--workspace",
        "--all-targets",
        "--locked",
        "--",
        "-D",
        "warnings",
    ])?;
    if cfg!(target_os = "macos") {
        runner.cargo(&[
            "clippy",
            "--workspace",
            "--all-targets",
            "--locked",
            "--target",
            "x86_64-unknown-linux-gnu",
            "--",
            "-D",
            "warnings",
        ])?;
    }
    runner.cargo(&[
        "clippy",
        "--workspace",
        "--all-targets",
        "--locked",
        "--target",
        "x86_64-pc-windows-msvc",
        "--",
        "-D",
        "warnings",
    ])?;

    runner.step(
        "crates",
        "Clippy（WebAssembly Tier A 无头与 wasm-debug-host）",
    );
    run_pkg_target_clippy(runner, WASM_TIER_A_CLIPPY_PKGS, "wasm32-unknown-unknown")?;
    run_pkg_target_clippy(runner, WASM_TIER_A_CLIPPY_PKGS, "wasm32-wasip2")?;
    run_pkg_target_clippy(
        runner,
        &["ironside-render-software"],
        "wasm32-unknown-unknown",
    )?;
    run_pkg_target_clippy(
        runner,
        &["ironside-render-terminal"],
        "wasm32-unknown-unknown",
    )?;
    run_pkg_target_clippy(runner, &["ironside-render-terminal"], "wasm32-wasip2")?;
    run_pkg_target_clippy(runner, &["ironside-ui"], "wasm32-unknown-unknown")?;
    runner.cargo(&[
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
    ])
}

fn run_pkg_target_clippy(runner: &GateRunner, pkgs: &[&str], target: &str) -> Result<(), String> {
    let mut args = vec!["clippy"];
    for &pkg in pkgs {
        args.push("-p");
        args.push(pkg);
    }
    args.extend(["--target", target, "--locked", "--", "-D", "warnings"]);
    runner.cargo(&args)
}

fn run_minimal_and_tree_checks(runner: &GateRunner) -> Result<(), String> {
    runner.step(
        "crates",
        "最小 no-default-features 与零 Web DOM / 零 winit 依赖树校验",
    );
    runner.cargo(&[
        "check",
        "-p",
        "ironside-platform",
        "--no-default-features",
        "--locked",
    ])?;
    runner.cargo(&[
        "check",
        "-p",
        "ironside-ui",
        "--no-default-features",
        "--features",
        "bitmap",
        "--locked",
    ])?;
    runner.assert_tree_excludes(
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
        &["winit ", "web-sys ", "wasm-bindgen ", "js-sys ", "wry "],
    )?;
    runner.assert_tree_excludes(
        &["tree", "-p", "ironside-ui", "--edges", "normal", "--locked"],
        &["web-sys ", "wasm-bindgen ", "js-sys ", "wry "],
    )
}

fn run_wasm_and_workspace_tests(runner: &GateRunner) -> Result<(), String> {
    runner.step(
        "crates",
        "WebAssembly Tier A 测试（wasm32-wasip2 via wasmtime）",
    );
    let mut wasm_args = vec!["test"];
    for &pkg in WASM_TIER_A_TEST_PKGS {
        wasm_args.push("-p");
        wasm_args.push(pkg);
    }
    wasm_args.extend(["--target", "wasm32-wasip2", "--locked"]);
    runner.cargo(&wasm_args)?;
    runner.cargo(&[
        "test",
        "-p",
        "ironside-kernel",
        "--features",
        "async-handle",
        "--target",
        "wasm32-wasip2",
        "--locked",
    ])?;

    runner.step(
        "crates",
        "全工作区测试（GPU 测试单线程串行以避免 Lavapipe 并发 SIGSEGV）",
    );
    runner.cargo(&[
        "test",
        "--workspace",
        "--exclude",
        "ironside-render-gpu",
        "--locked",
    ])?;
    runner.cargo(&[
        "test",
        "-p",
        "ironside-render-gpu",
        "--locked",
        "--",
        "--test-threads=1",
    ])?;

    runner.step("crates", "7 项可选特性测试集");
    let optional_suites: &[(&str, &str)] = &[
        ("ironside-reactivity", "debug"),
        ("ironside-ui", "debug"),
        ("ironside-kernel", "sqlite-store,async-handle"),
        ("ironside-protocol", "http,otel,otel-otlp"),
        ("ironside-plugins", "wasm-sandbox"),
        ("ironside-platform", "a11y-accesskit,desktop-services"),
        (
            "ironside-ui",
            "a11y-accesskit,http,wasm-sandbox,desktop-services",
        ),
    ];
    for &(pkg, features) in optional_suites {
        runner.cargo(&["test", "-p", pkg, "--features", features, "--locked"])?;
    }
    Ok(())
}

fn run_examples_and_mobile_contract(runner: &GateRunner) -> Result<(), String> {
    runner.step("crates", "示例编译与 hello-world 验证");
    runner.cargo(&["build", "-p", "ironside-ui", "--examples", "--locked"])?;
    let headless_linux = !cfg!(target_os = "macos")
        && !cfg!(target_os = "windows")
        && env::var_os("DISPLAY").is_none()
        && env::var_os("WAYLAND_DISPLAY").is_none();
    if runner.run_hello_world || headless_linux {
        runner.cargo(&[
            "run",
            "-p",
            "ironside-ui",
            "--example",
            "hello-world",
            "--locked",
        ])?;
    } else {
        runner.log_line(
            "  [info] 桌面图形会话默认跳过阻塞弹窗运行 hello-world（如需启动请追加 --run-hello-world）",
        );
    }

    runner.step("crates", "声明式 ABI 零漂移与移动端离线契约");
    runner.cargo(&[
        "run",
        "-p",
        "ironside-xtask",
        "--locked",
        "--",
        "bindgen",
        "--check",
    ])?;
    runner.exec(
        "bash",
        &[
            "platform-shells/scripts/check-mobile-env.sh",
            "--skip-cargo",
        ],
        &[],
    )
}
