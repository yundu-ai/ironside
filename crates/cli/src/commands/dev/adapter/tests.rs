use std::path::PathBuf;

use serde_json::Value;

use crate::cli::args::DevTarget;

use super::android::{
    APP_ID, AdbDevice, AndroidDeviceProbe, AndroidProbe, BUILD_SCRIPT, DEBUG_APK, MAIN_ACTIVITY,
    RELEASE_APK, detect_android_ndk, doctor_report_from_probe as android_report_from_probe,
    parse_adb_devices, plan_android_run_from_probe,
};
use super::desktop::{DesktopProbe, doctor_report_from_probe as desktop_report_from_probe};
use super::ios::{IosProbe, doctor_report_from_probe as ios_report_from_probe};
use super::{RunPlanOptions, TargetDoctorReport};

fn android_run_opts(device: Option<&str>, release: bool) -> RunPlanOptions {
    RunPlanOptions {
        target: DevTarget::Android,
        device: device.map(str::to_string),
        release,
        dev_reload_state: None,
        swift_only_fast_path: false,
        package: None,
        bin: None,
        example: None,
    }
}

fn ready_android_probe() -> AndroidProbe {
    AndroidProbe {
        cargo_ok: true,
        rust_target_arm64_installed: true,
        rust_target_x86_64_installed: true,
        ndk_home: Some(PathBuf::from("/sdk/ndk/27.0.12077973")),
        cargo_ndk: Some(PathBuf::from("/usr/local/bin/cargo-ndk")),
        sdk_home: Some(PathBuf::from("/sdk")),
        gradle: Some(PathBuf::from("platform-shells/android/gradlew")),
        adb: Some(PathBuf::from("/sdk/platform-tools/adb")),
        release_signing_configured: true,
        devices: AndroidDeviceProbe {
            devices: vec![AdbDevice {
                serial: "R5CX12345AB".into(),
                state: "device".into(),
                model: Some("SM_S918B".into()),
                product: Some("dm3q".into()),
                abi: Some("arm64-v8a".into()),
                is_emulator: false,
                is_usb: true,
            }],
            error: None,
        },
    }
}

fn empty_android_probe() -> AndroidProbe {
    AndroidProbe {
        cargo_ok: true,
        rust_target_arm64_installed: false,
        rust_target_x86_64_installed: false,
        ndk_home: None,
        cargo_ndk: None,
        sdk_home: None,
        gradle: None,
        adb: None,
        release_signing_configured: false,
        devices: AndroidDeviceProbe {
            devices: Vec::new(),
            error: Some("adb not found".into()),
        },
    }
}

#[test]
fn android_doctor_missing_toolchain_is_not_ready_and_lists_all_stage_gaps() {
    let report = android_report_from_probe(&empty_android_probe());
    assert!(!report.ready);
    let r = report.readiness();
    assert!(!r.buildable);
    assert!(!r.packageable);
    assert!(!r.device_ready);
    assert!(
        r.missing_for_build
            .contains(&"rust_target_aarch64_linux_android".to_string())
    );
    assert!(r.missing_for_build.contains(&"android_ndk".to_string()));
    assert!(
        r.missing_for_build
            .contains(&"android_cargo_ndk".to_string())
    );
    assert!(r.missing_for_package.contains(&"android_sdk".to_string()));
    assert!(
        r.missing_for_package
            .contains(&"android_gradle".to_string())
    );
    assert!(r.missing_for_device.contains(&"android_adb".to_string()));
    assert!(r.missing_for_device.contains(&"android_device".to_string()));

    let json: Value = serde_json::to_value(&report).expect("serialize report");
    assert_eq!(json["ready"], false);
    assert_eq!(json["readiness"]["buildable"], false);
    assert_eq!(json["readiness"]["packageable"], false);
    assert_eq!(json["readiness"]["device_ready"], false);
    let roundtrip: TargetDoctorReport =
        serde_json::from_value(json).expect("deserialize report roundtrip");
    assert_eq!(roundtrip, report);
}

#[test]
fn android_doctor_distinguishes_buildable_packageable_and_no_device() {
    let mut probe = ready_android_probe();
    probe.devices = AndroidDeviceProbe {
        devices: Vec::new(),
        error: None,
    };
    let report = android_report_from_probe(&probe);
    assert!(!report.ready);
    let r = report.readiness();
    assert!(r.buildable);
    assert!(r.packageable);
    assert!(!r.device_ready);
    assert!(r.missing_for_build.is_empty());
    assert!(r.missing_for_package.is_empty());
    assert_eq!(r.missing_for_device, vec!["android_device"]);
}

#[test]
fn android_doctor_reports_ready_when_toolchain_and_device_are_present() {
    let report = android_report_from_probe(&ready_android_probe());
    assert!(report.ready);
    let r = report.readiness();
    assert!(r.buildable);
    assert!(r.packageable);
    assert!(r.device_ready);
    assert_eq!(report.detected_devices.len(), 1);
    assert!(report.detected_devices[0].contains("R5CX12345AB"));
}

#[test]
fn android_run_selects_physical_arm64_device_automatically_and_via_flag() {
    let probe = ready_android_probe();
    let auto_steps = plan_android_run_from_probe(&android_run_opts(None, false), &probe)
        .expect("auto-select physical arm64");
    assert_eq!(auto_steps.len(), 3);
    assert_eq!(auto_steps[0].program, "bash");
    assert_eq!(auto_steps[0].args, [BUILD_SCRIPT, "--device", "--debug"]);
    assert!(!auto_steps[0].args.contains(&"--sim".to_string()));
    assert_eq!(
        auto_steps[1].args,
        ["-s", "R5CX12345AB", "install", "-r", DEBUG_APK]
    );
    assert_eq!(
        auto_steps[2].args,
        [
            "-s",
            "R5CX12345AB",
            "shell",
            "am",
            "start",
            "-n",
            &format!("{APP_ID}/{MAIN_ACTIVITY}")
        ]
    );

    let explicit_steps = plan_android_run_from_probe(
        &android_run_opts(Some("PIXEL9PRO-XYZ"), false),
        &empty_android_probe(),
    )
    .expect("explicit physical serial plans arm64 deploy with stage notes");
    assert_eq!(explicit_steps.len(), 3);
    assert_eq!(
        explicit_steps[0].args,
        [BUILD_SCRIPT, "--device", "--debug"]
    );
    assert!(explicit_steps[0].label.contains("affected stages"));
    assert!(explicit_steps[0].label.contains("android_ndk"));
    assert_eq!(explicit_steps[1].args[0..2], ["-s", "PIXEL9PRO-XYZ"]);
}

#[test]
fn android_run_respects_emulator_abi_and_surfaces_signing_and_device_errors() {
    let mut probe = ready_android_probe();
    probe.devices.devices = vec![AdbDevice {
        serial: "emulator-5554".into(),
        state: "device".into(),
        model: Some("sdk_gphone64_arm64".into()),
        product: Some("sdk_gphone64_arm64".into()),
        abi: Some("arm64-v8a".into()),
        is_emulator: true,
        is_usb: false,
    }];
    let arm64_emu = plan_android_run_from_probe(&android_run_opts(None, false), &probe)
        .expect("arm64 emulator selects --device");
    assert_eq!(arm64_emu[0].args, [BUILD_SCRIPT, "--device", "--debug"]);
    assert_eq!(arm64_emu[1].args[1], "emulator-5554");

    probe.devices.devices[0].abi = Some("x86_64".into());
    probe.devices.devices[0].model = Some("sdk_gphone64_x86_64".into());
    probe.devices.devices[0].product = Some("sdk_gphone64_x86_64".into());
    let x86_emu = plan_android_run_from_probe(&android_run_opts(None, false), &probe)
        .expect("x86_64 emulator selects --sim");
    assert_eq!(x86_emu[0].args, [BUILD_SCRIPT, "--sim", "--debug"]);

    probe.release_signing_configured = false;
    let rel = plan_android_run_from_probe(&android_run_opts(Some("emulator-5554"), true), &probe)
        .expect("release plan with missing signing annotates signing stage");
    assert_eq!(rel[0].args, [BUILD_SCRIPT, "--sim", "--release"]);
    assert!(rel[0].label.contains("signing:"));
    assert_eq!(rel[1].args.last().unwrap(), RELEASE_APK);
    assert!(rel[1].label.contains("affected stage: signing"));

    probe.devices.devices = vec![AdbDevice {
        serial: "R5CX12345AB".into(),
        state: "unauthorized".into(),
        model: None,
        product: None,
        abi: None,
        is_emulator: false,
        is_usb: true,
    }];
    let err = plan_android_run_from_probe(&android_run_opts(Some("R5CX12345AB"), false), &probe)
        .expect_err("unauthorized device must fail loudly");
    assert!(err.contains("affected stage: device"));
    assert!(err.contains("unauthorized"));
}

#[test]
fn parse_adb_devices_and_ndk_version_selection_match_build_script() {
    let raw = "* daemon started successfully\n\
               List of devices attached\n\
               R5CX12345AB            device usb:1-1 product:dm3q model:SM_S918B transport_id:2\n\
               emulator-5554          device product:sdk_gphone64_arm64 model:sdk_gphone64_arm64 transport_id:1\n\
               UNAUTH-01              unauthorized usb:1-2 transport_id:3\n";
    let parsed = parse_adb_devices(raw);
    assert_eq!(parsed.len(), 3);
    assert!(parsed[0].is_online() && !parsed[0].is_emulator && parsed[0].is_usb);
    assert_eq!(parsed[0].effective_abi(), "arm64-v8a");
    assert!(parsed[1].is_online() && parsed[1].is_emulator);
    assert_eq!(parsed[1].effective_abi(), "arm64-v8a");
    assert!(!parsed[2].is_online());

    let tmp = std::env::temp_dir().join(format!("ironside-ndk-detect-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    std::fs::create_dir_all(tmp.join("ndk/26.1.10909125/toolchains/llvm/prebuilt")).unwrap();
    std::fs::create_dir_all(tmp.join("ndk/27.2.12479018/toolchains/llvm/prebuilt")).unwrap();
    std::fs::create_dir_all(tmp.join("ndk/99.0.0-invalid-empty")).unwrap();
    let picked = detect_android_ndk(Some(&tmp)).expect("pick latest valid ndk");
    assert!(
        picked.ends_with("27.2.12479018"),
        "expected 27.2.12479018, got {}",
        picked.display()
    );
    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn desktop_and_ios_reports_separate_build_package_and_device_readiness() {
    let desk_mismatch = desktop_report_from_probe(
        DevTarget::Windows,
        &DesktopProbe {
            cargo_ok: true,
            linker: Some(PathBuf::from("/usr/bin/cc")),
            host_os: "macos",
            host_arch: "aarch64",
        },
    );
    let dr = desk_mismatch.readiness();
    assert!(dr.buildable);
    assert!(!dr.packageable);
    assert!(!dr.device_ready);

    let ios_no_device = ios_report_from_probe(&IosProbe {
        cargo_ok: true,
        xcode_dev_dir: Some("/Applications/Xcode.app/Contents/Developer".into()),
        rust_target_device_installed: true,
        rust_target_sim_installed: true,
        local_signing_ok: false,
        detected_devices: Vec::new(),
    });
    let ir = ios_no_device.readiness();
    assert!(ir.buildable);
    assert!(!ir.packageable);
    assert!(!ir.device_ready);
    assert_eq!(ir.missing_for_package, vec!["ios_local_signing_xcconfig"]);
    assert_eq!(ir.missing_for_device, vec!["ios_device"]);
}
