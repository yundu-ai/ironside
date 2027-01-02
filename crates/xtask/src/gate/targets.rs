use super::runner::{
    GateRunner, binary_exists, detect_android_env, ensure_binary, ensure_rust_targets,
};

pub fn run_docs(runner: &GateRunner) -> Result<(), String> {
    runner.step(
        "docs",
        "文档示例、工作区元数据、SSOT 总指挥与平台状态一致性校验",
    );
    runner.exec("python3", &["scripts/check-quickstart.py"], &[])?;
    runner.exec("python3", &["-B", "scripts/test_check_quickstart.py"], &[])?;
    runner.exec("python3", &["scripts/check-docs-ssot.py"], &[])?;
    runner.exec("python3", &["-B", "scripts/test_check_docs_ssot.py"], &[])?;
    runner.exec(
        "python3",
        &[
            "-B",
            "-m",
            "unittest",
            "discover",
            "-s",
            "scripts/native_validation",
        ],
        &[],
    )
}

pub fn run_native(runner: &GateRunner) -> Result<(), String> {
    runner.step(
        "native",
        "平台全特性、GPU/Software、核心引擎、预算门禁与 debug_mode_e2e",
    );
    runner.cargo(&[
        "test",
        "-p",
        "ironside-platform",
        "--features",
        "a11y-accesskit,desktop-services,desktop-menus,desktop-tray",
        "--locked",
    ])?;
    runner.cargo(&[
        "test",
        "-p",
        "ironside-render-gpu",
        "-p",
        "ironside-render-software",
        "--locked",
    ])?;
    runner.cargo(&[
        "test",
        "-p",
        "ironside-engine",
        "-p",
        "ironside-widget",
        "-p",
        "ironside-render-terminal",
        "-p",
        "ironside-protocol",
        "-p",
        "ironside-devtools",
        "-p",
        "ironside-testing",
        "-p",
        "ironside-xtask",
        "--locked",
    ])?;
    runner.cargo(&[
        "run",
        "-p",
        "ironside-xtask",
        "--locked",
        "--",
        "budget",
        "--json",
    ])?;
    runner.cargo(&["test", "-p", "ironside-ui", "--lib", "--locked"])?;
    runner.cargo(&[
        "test",
        "-p",
        "ironside-ui",
        "--features",
        "debug",
        "--test",
        "debug_mode_e2e",
        "--locked",
    ])?;

    if cfg!(target_os = "macos") {
        runner.step(
            "native",
            "iOS Simulator 零 winit 静态库与 Swift ABI 检查（macOS）",
        );
        if !runner.dry_run {
            ensure_rust_targets(&["aarch64-apple-ios-sim"])?;
        }
        runner.cargo(&[
            "build",
            "-p",
            "ironside-ui",
            "--target",
            "aarch64-apple-ios-sim",
            "--no-default-features",
            "--features",
            "bitmap",
            "--locked",
        ])?;
        runner.exec(
            "bash",
            &[
                "platform-shells/scripts/check-mobile-env.sh",
                "--skip-cargo",
            ],
            &[],
        )?;
    }
    Ok(())
}

pub fn run_android(runner: &GateRunner) -> Result<(), String> {
    runner.step("android", "Android NDK 与多模块 Gradle (APK + AAR) 构建");
    let extra_env = detect_android_env();
    if !runner.dry_run {
        ensure_rust_targets(&["aarch64-linux-android", "x86_64-linux-android"])?;
        ensure_binary(
            "cargo-ndk",
            "Android Rust 交叉编译工具（cargo install cargo-ndk）",
        )?;
        let gradlew = runner.root.join("platform-shells/android/gradlew");
        if !gradlew.is_file() && !binary_exists("gradle") {
            return Err(
                "未检测到 platform-shells/android/gradlew 或系统 gradle（macOS 可运行: brew install gradle），无法执行 Kotlin/Gradle 编译；如暂跳过可追加 --skip-android".to_string(),
            );
        }
    }
    runner.cargo(&[
        "run",
        "-p",
        "ironside-xtask",
        "--locked",
        "--",
        "bindgen",
        "--check",
    ])?;
    let env_refs: Vec<(&str, &str)> = extra_env
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    runner.exec(
        "bash",
        &[
            "platform-shells/scripts/build-android.sh",
            "--all",
            "--debug",
            "--aar",
        ],
        &env_refs,
    )
}

pub fn run_web(runner: &GateRunner) -> Result<(), String> {
    runner.step(
        "web",
        "apps/web 前端门禁（typecheck / test / build / oxlint）",
    );
    let web_dir = runner.root.join("apps/web");
    if !runner.dry_run {
        ensure_binary("pnpm", "apps/web 前端包管理器")?;
    }
    runner.exec_in(&web_dir, "pnpm", &["typecheck"], &[])?;
    runner.exec_in(&web_dir, "pnpm", &["test"], &[])?;
    runner.exec_in(&web_dir, "pnpm", &["build"], &[])?;
    runner.exec_in(&web_dir, "pnpm", &["exec", "oxlint"], &[])
}
