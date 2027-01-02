use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicUsize, Ordering};

use ironside_protocol::cli::{EXIT_OK, cli_envelope_schema};
use ironside_protocol::schema::validate_instance;
use serde_json::Value;

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn fresh_temp_dir(prefix: &str) -> PathBuf {
    let id = COUNTER.fetch_add(1, Ordering::SeqCst);
    let dir =
        std::env::temp_dir().join(format!("ironside-cli-{prefix}-{}-{id}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .and_then(Path::parent)
        .expect("workspace root")
        .to_path_buf()
}

fn isolated_is(home: &Path, path_env: &Path, cwd: &Path) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_is"));
    cmd.current_dir(cwd)
        .env("NO_COLOR", "1")
        .env("HOME", home)
        .env("PATH", path_env)
        .env("DEVELOPER_DIR", "")
        .env("DEVECO_SDK_HOME", "")
        .env("OHOS_NDK_HOME", "")
        .env_remove("ANDROID_NDK_HOME")
        .env_remove("ANDROID_NDK_ROOT")
        .env_remove("ANDROID_HOME")
        .env_remove("ANDROID_SDK_ROOT")
        .env_remove("ANDROID_KEYSTORE_PATH")
        .env_remove("IRONSIDE_HW_DEVICE");
    cmd
}

fn parse_doctor_output(output: &Output) -> (Value, Value) {
    let stdout = String::from_utf8_lossy(&output.stdout);
    let env: Value = serde_json::from_str(stdout.trim()).unwrap_or_else(|_| {
        let json_line = stdout
            .lines()
            .rev()
            .find(|line| line.trim_start().starts_with('{'))
            .unwrap_or_else(|| panic!("expected JSON envelope in stdout:\n{stdout}"));
        serde_json::from_str(json_line).expect("parse trailing JSON envelope")
    });
    validate_instance(&cli_envelope_schema(), &env)
        .expect("doctor output matches CliJsonEnvelope Draft 2020-12");
    let report = if env["ok"] == true {
        env["data"].clone()
    } else {
        env["error"]["details"].clone()
    };
    (env, report)
}

fn assert_readiness(report: &Value, target: &str, build: bool, pkg: bool, dev: bool) {
    assert_eq!(report["target"].as_str(), Some(target));
    assert!(report["ready"].is_boolean());
    let r = &report["readiness"];
    assert_eq!(r["buildable"], build, "{target} buildable");
    assert_eq!(r["packageable"], pkg, "{target} packageable");
    assert_eq!(r["device_ready"], dev, "{target} device_ready");
    for k in [
        "missing_for_build",
        "missing_for_package",
        "missing_for_device",
    ] {
        assert!(r[k].is_array(), "{target} missing array {k}");
    }
    assert!(
        report["checks"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["name"] == "readiness_summary")
    );
}

fn missing_list(report: &Value, key: &str) -> Vec<String> {
    report["readiness"][key]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .map(str::to_string)
        .collect()
}

fn step_args(step: &Value) -> Vec<&str> {
    step["args"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect()
}

fn run_json_steps(cmd: &mut Command, args: &[&str]) -> Vec<Value> {
    let out = cmd.args(args).output().expect("run is command");
    assert_eq!(out.status.code(), Some(i32::from(EXIT_OK)));
    let env: Value = serde_json::from_slice(&out.stdout).expect("parse json envelope");
    validate_instance(&cli_envelope_schema(), &env).unwrap();
    env["data"]["steps"].as_array().unwrap().clone()
}

#[test]
fn android_doctor_fails_honestly_in_isolated_missing_env() {
    let tmp = fresh_temp_dir("android-missing");
    let (home, empty_bin) = (tmp.join("home"), tmp.join("empty-bin"));
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&empty_bin).unwrap();

    let output = isolated_is(&home, &empty_bin, &repo_root())
        .args(["--json", "doctor", "--target", "android"])
        .output()
        .unwrap();
    assert_ne!(output.status.code(), Some(i32::from(EXIT_OK)));

    let (env, report) = parse_doctor_output(&output);
    assert_eq!(env["ok"], false);
    assert_eq!(report["ready"], false);
    assert_readiness(&report, "android", false, false, false);

    let miss_build = missing_list(&report, "missing_for_build");
    for req in [
        "rust_cargo",
        "rust_target_aarch64_linux_android",
        "android_ndk",
        "android_cargo_ndk",
    ] {
        assert!(miss_build.iter().any(|m| m == req), "missing {req}");
    }
    let miss_pkg = missing_list(&report, "missing_for_package");
    for req in ["android_sdk", "android_gradle"] {
        assert!(miss_pkg.iter().any(|m| m == req), "missing {req}");
    }
    let miss_dev = missing_list(&report, "missing_for_device");
    for req in ["android_adb", "android_device"] {
        assert!(miss_dev.iter().any(|m| m == req), "missing {req}");
    }

    let checks = report["checks"].as_array().unwrap();
    for name in [
        "android_ndk",
        "android_sdk",
        "android_adb",
        "android_gradle",
    ] {
        let entry = checks.iter().find(|c| c["name"] == name).unwrap();
        assert_eq!(entry["ok"], false);
        assert!(entry["fix_hint"].as_str().is_some_and(|s| !s.is_empty()));
    }
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn all_five_targets_emit_valid_json_and_three_state_readiness_when_missing() {
    let tmp = fresh_temp_dir("five-missing");
    let (home, empty_bin, empty_ws) = (tmp.join("home"), tmp.join("bin"), tmp.join("ws"));
    for d in [&home, &empty_bin, &empty_ws] {
        fs::create_dir_all(d).unwrap();
    }

    for target in ["desktop", "ios", "android", "harmonyos", "esp32"] {
        let output = isolated_is(&home, &empty_bin, &empty_ws)
            .args(["--json", "doctor", "--target", target])
            .output()
            .unwrap();
        assert_ne!(output.status.code(), Some(i32::from(EXIT_OK)));
        let (env, report) = parse_doctor_output(&output);
        assert_eq!(env["ok"], false);
        assert_eq!(report["ready"], false);
        assert_readiness(&report, target, false, false, target == "desktop");
    }
    let _ = fs::remove_dir_all(&tmp);
}

#[test]
fn android_run_dry_run_distinguishes_physical_arm64_and_default_emulator() {
    let tmp = fresh_temp_dir("android-run-dry");
    let (home, empty_bin) = (tmp.join("home"), tmp.join("empty-bin"));
    fs::create_dir_all(&home).unwrap();
    fs::create_dir_all(&empty_bin).unwrap();

    // 1. Default run without device -> simulator plan with affected-stage notes.
    let sim_steps = run_json_steps(
        &mut isolated_is(&home, &empty_bin, &repo_root()),
        &["--json", "run", "--target", "android", "--dry-run"],
    );
    assert_eq!(sim_steps.len(), 1);
    assert_eq!(
        step_args(&sim_steps[0]),
        [
            "platform-shells/scripts/build-android.sh",
            "--sim",
            "--debug"
        ]
    );
    let sim_label = sim_steps[0]["label"].as_str().unwrap();
    assert!(sim_label.contains("affected stages") && sim_label.contains("android_ndk"));

    // 2. Physical ARM64 device (`--device <serial>`) -> `--device` + adb install + am start.
    let dev_steps = run_json_steps(
        &mut isolated_is(&home, &empty_bin, &repo_root()),
        &[
            "--json",
            "run",
            "--target",
            "android",
            "--device",
            "R5CX12345AB",
            "--dry-run",
        ],
    );
    assert_eq!(dev_steps.len(), 3);
    let build_args = step_args(&dev_steps[0]);
    assert_eq!(
        build_args,
        [
            "platform-shells/scripts/build-android.sh",
            "--device",
            "--debug"
        ]
    );
    assert!(!build_args.contains(&"--sim"));
    assert_eq!(dev_steps[1]["program"], "adb");
    assert_eq!(
        step_args(&dev_steps[1]),
        [
            "-s",
            "R5CX12345AB",
            "install",
            "-r",
            "platform-shells/android/app/build/outputs/apk/debug/app-debug.apk"
        ]
    );
    assert_eq!(
        step_args(&dev_steps[2]),
        [
            "-s",
            "R5CX12345AB",
            "shell",
            "am",
            "start",
            "-n",
            "ai.yundu.ironside.demo/ai.yundu.ironside.IronsideActivity"
        ]
    );

    // 3. Release without signing config explicitly notes the affected signing stage.
    let rel_steps = run_json_steps(
        &mut isolated_is(&home, &empty_bin, &repo_root()),
        &[
            "--json",
            "run",
            "--target",
            "android",
            "--device",
            "R5CX12345AB",
            "--release",
            "--dry-run",
        ],
    );
    assert!(rel_steps[0]["label"].as_str().unwrap().contains("signing:"));
    assert!(
        rel_steps[1]["label"]
            .as_str()
            .unwrap()
            .contains("affected stage: signing")
    );
    assert!(
        step_args(&rel_steps[1])
            .last()
            .unwrap()
            .ends_with("app-release.apk")
    );
    let _ = fs::remove_dir_all(&tmp);
}

#[cfg(unix)]
mod unix_fake_toolchain_tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    fn write_exec(path: &Path, body: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap();
        }
        fs::write(path, body).unwrap();
        let mut perms = fs::metadata(path).unwrap().permissions();
        perms.set_mode(0o755);
        fs::set_permissions(path, perms).unwrap();
    }

    fn setup_fake_workspace(root: &Path) {
        let write_file = |rel: &str, body: &str| {
            let p = root.join(rel);
            fs::create_dir_all(p.parent().unwrap()).unwrap();
            fs::write(p, body).unwrap();
        };
        write_exec(
            &root.join("platform-shells/android/gradlew"),
            "#!/bin/sh\nexit 0\n",
        );
        write_file(
            "platform-shells/android/app/build.gradle.kts",
            "android { signingConfigs { create(\"release\") {} } }\n",
        );
        write_file(
            "platform-shells/ios/LocalSigning.xcconfig",
            "DEVELOPMENT_TEAM = TESTTEAM12\n",
        );

        let certs = root.join("ohos-certs");
        for f in ["debug.p12", "debug.p7b", "debug.cer"] {
            write_file(&format!("ohos-certs/{f}"), f);
        }
        let profile = serde_json::json!({
            "app": {
                "signingConfigs": [{
                    "name": "default",
                    "material": {
                        "storeFile": certs.join("debug.p12").display().to_string(),
                        "profile": certs.join("debug.p7b").display().to_string(),
                        "certpath": certs.join("debug.cer").display().to_string(),
                    }
                }],
                "products": [{ "name": "default", "signingConfig": "default" }]
            }
        });
        write_file(
            "platform-shells/harmonyos/build-profile.json5",
            &serde_json::to_string_pretty(&profile).unwrap(),
        );
        write_exec(
            &root.join("platform-shells/harmonyos/hvigorw"),
            "#!/bin/sh\nexit 0\n",
        );
        write_file("crates/render/embedded/Cargo.toml", "[package]\n");
        write_file(
            "platform-shells/embedded/esp32/standalone-esp-idf/Cargo.toml",
            "[package]\n",
        );
    }

    fn run_doctor(cmd: &mut Command, target: &str) -> (Option<i32>, Value) {
        let out = cmd
            .args(["--json", "doctor", "--target", target])
            .output()
            .unwrap();
        (out.status.code(), parse_doctor_output(&out).1)
    }

    #[test]
    fn all_five_targets_report_accurate_ready_and_no_device_three_state() {
        let tmp = fresh_temp_dir("five-ready");
        let (home, bin, ws) = (tmp.join("home"), tmp.join("bin"), tmp.join("ws"));
        fs::create_dir_all(&home).unwrap();
        fs::create_dir_all(&bin).unwrap();
        setup_fake_workspace(&ws);

        write_exec(&bin.join("cargo"), "#!/bin/sh\necho 'cargo 1.88.0'\n");
        write_exec(&bin.join("cc"), "#!/bin/sh\necho 'cc 16.0'\n");
        write_exec(
            &bin.join("rustup"),
            "#!/bin/sh\nprintf 'aarch64-apple-ios\\naarch64-apple-ios-sim\\naarch64-linux-android\\nx86_64-linux-android\\naarch64-unknown-linux-ohos\\n'\n",
        );
        write_exec(
            &bin.join("cargo-ndk"),
            "#!/bin/sh\necho 'cargo-ndk 3.5.4'\n",
        );

        let android_sdk = tmp.join("android-sdk");
        let android_ndk = android_sdk.join("ndk/27.0.12077973");
        fs::create_dir_all(android_sdk.join("platforms")).unwrap();
        fs::create_dir_all(android_ndk.join("toolchains/llvm/prebuilt")).unwrap();

        let xcode_dir = tmp.join("Xcode.app/Contents/Developer");
        write_exec(
            &xcode_dir.join("usr/bin/xcodebuild"),
            "#!/bin/sh\necho 'Xcode 16.2'\n",
        );

        let deveco_sdk = tmp.join("deveco-sdk");
        let ohos_ndk = deveco_sdk.join("default/openharmony/native");
        fs::create_dir_all(ohos_ndk.join("llvm/bin")).unwrap();
        fs::create_dir_all(ohos_ndk.join("sysroot")).unwrap();

        let android_cmd = || {
            let mut c = isolated_is(&home, &bin, &ws);
            c.env("ANDROID_HOME", &android_sdk)
                .env("ANDROID_NDK_HOME", &android_ndk);
            c
        };

        // 1. Desktop ready
        let (code, rep) = run_doctor(&mut isolated_is(&home, &bin, &ws), "desktop");
        assert_eq!(code, Some(i32::from(EXIT_OK)));
        assert_eq!(rep["ready"], true);
        assert_readiness(&rep, "desktop", true, true, true);

        // 2. Android: no device -> device_ready=false; online ARM64 -> ready + auto `--device` run plan
        write_exec(
            &bin.join("adb"),
            "#!/bin/sh\necho 'List of devices attached'\n",
        );
        let (code, rep) = run_doctor(&mut android_cmd(), "android");
        assert_ne!(code, Some(i32::from(EXIT_OK)));
        assert_readiness(&rep, "android", true, true, false);
        assert_eq!(missing_list(&rep, "missing_for_device"), ["android_device"]);

        write_exec(
            &bin.join("adb"),
            "#!/bin/sh\nif [ \"$1\" = \"devices\" ]; then printf 'List of devices attached\\nR5CX12345AB\\tdevice usb:1-1 product:dm3q model:SM_S918B\\n'; elif [ \"$3\" = \"shell\" ]; then echo 'arm64-v8a'; fi\n",
        );
        let (code, rep) = run_doctor(&mut android_cmd(), "android");
        assert_eq!(code, Some(i32::from(EXIT_OK)));
        assert_eq!(rep["ready"], true);
        assert_readiness(&rep, "android", true, true, true);

        let auto_steps = run_json_steps(
            &mut android_cmd(),
            &["--json", "run", "--target", "android", "--dry-run"],
        );
        assert_eq!(auto_steps.len(), 3);
        assert!(step_args(&auto_steps[0]).contains(&"--device"));
        assert!(!step_args(&auto_steps[0]).contains(&"--sim"));
        assert_eq!(auto_steps[1]["args"][1], "R5CX12345AB");

        // 3. iOS: no device vs online iPhone
        write_exec(&xcode_dir.join("usr/bin/xcrun"), "#!/bin/sh\nexit 0\n");
        let (code, rep) = run_doctor(
            isolated_is(&home, &bin, &ws).env("DEVELOPER_DIR", &xcode_dir),
            "ios",
        );
        assert_ne!(code, Some(i32::from(EXIT_OK)));
        assert_readiness(&rep, "ios", true, true, false);

        write_exec(
            &xcode_dir.join("usr/bin/xcrun"),
            "#!/bin/sh\nif [ \"$1\" = \"devicectl\" ]; then echo 'iPhone 17 Pro 00008150-TEST connected'; fi\n",
        );
        let (code, rep) = run_doctor(
            isolated_is(&home, &bin, &ws).env("DEVELOPER_DIR", &xcode_dir),
            "ios",
        );
        assert_eq!(code, Some(i32::from(EXIT_OK)));
        assert_readiness(&rep, "ios", true, true, true);

        // 4. HarmonyOS: no device vs online USB device
        write_exec(&bin.join("hdc"), "#!/bin/sh\necho '[Empty]'\n");
        let (code, rep) = run_doctor(
            isolated_is(&home, &bin, &ws)
                .env("DEVECO_SDK_HOME", &deveco_sdk)
                .env("OHOS_NDK_HOME", &ohos_ndk),
            "harmonyos",
        );
        assert_ne!(code, Some(i32::from(EXIT_OK)));
        assert_readiness(&rep, "harmonyos", true, true, false);

        write_exec(
            &bin.join("hdc"),
            "#!/bin/sh\nprintf '88Z9K26525025969\\tUSB\\tConnected\\tlocalhost\\n'\n",
        );
        let (code, rep) = run_doctor(
            isolated_is(&home, &bin, &ws)
                .env("DEVECO_SDK_HOME", &deveco_sdk)
                .env("OHOS_NDK_HOME", &ohos_ndk),
            "harmonyos",
        );
        assert_eq!(code, Some(i32::from(EXIT_OK)));
        assert_readiness(&rep, "harmonyos", true, true, true);

        // 5. ESP32: buildable without espflash -> packageable=false; with espflash -> packageable=true
        let (_, esp1) = run_doctor(&mut isolated_is(&home, &bin, &ws), "esp32");
        let has_hw = missing_list(&esp1, "missing_for_device").is_empty();
        assert_readiness(&esp1, "esp32", true, false, has_hw);
        assert!(missing_list(&esp1, "missing_for_package").contains(&"espflash_cli".to_string()));

        write_exec(&bin.join("espflash"), "#!/bin/sh\necho 'espflash 3.3.0'\n");
        let (_, esp2) = run_doctor(&mut isolated_is(&home, &bin, &ws), "esp32");
        assert_readiness(&esp2, "esp32", true, true, has_hw);

        let _ = fs::remove_dir_all(&tmp);
    }
}
