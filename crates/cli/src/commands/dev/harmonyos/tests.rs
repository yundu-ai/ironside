use std::path::{Path, PathBuf};

use clap::Parser;
use ironside_protocol::cli::EXIT_OK;

use crate::cli::args::{CliArgs, CliCommand, DevTarget};
use crate::cli::output::IoContext;
use crate::commands::dev::adapter::{
    CommandStep, DoctorCheck, RunPlanOptions, SystemToolchainAdapter, TargetDoctorReport,
    TargetToolchainAdapter,
};
use crate::commands::dev::harmonyos::{
    DeviceProbe, HarmonyosProbe, HdcTarget, SigningProbe, detect_signing, doctor_checks_from_probe,
    parse_hdc_targets_verbose, plan_harmonyos_run_from_probe, resolve_harmonyos_run_device,
};
use crate::commands::dev::{execute_plan_with, run_target_doctor_with};

struct HarmonyosMockAdapter {
    probe: HarmonyosProbe,
}

impl TargetToolchainAdapter for HarmonyosMockAdapter {
    fn probe_doctor(&self, target: DevTarget, _root: &Path) -> TargetDoctorReport {
        let checks = doctor_checks_from_probe(&self.probe);
        TargetDoctorReport {
            target: target.as_str().into(),
            ready: checks.iter().all(|check| check.ok),
            checks,
            detected_devices: self
                .probe
                .devices
                .targets
                .iter()
                .filter(|target| target.is_online())
                .map(HdcTarget::label)
                .collect(),
        }
    }

    fn plan_run(&self, opts: &RunPlanOptions, root: &Path) -> Result<Vec<CommandStep>, String> {
        plan_harmonyos_run_from_probe(opts, root, &self.probe)
    }

    fn plan_package(&self, target: DevTarget, root: &Path) -> Result<Vec<CommandStep>, String> {
        SystemToolchainAdapter.plan_package(target, root)
    }

    fn execute_step(&self, _step: &CommandStep, _root: &Path) -> Result<i32, String> {
        Ok(0)
    }
}

fn ready_probe() -> HarmonyosProbe {
    HarmonyosProbe {
        deveco_sdk_home: Some(PathBuf::from(
            "/Applications/DevEco-Studio.app/Contents/sdk",
        )),
        ohos_ndk_home: Some(PathBuf::from(
            "/Applications/DevEco-Studio.app/Contents/sdk/default/openharmony/native",
        )),
        hvigorw: Some(PathBuf::from(
            "/Applications/DevEco-Studio.app/Contents/tools/hvigor/bin/hvigorw",
        )),
        hdc: Some(PathBuf::from(
            "/Applications/DevEco-Studio.app/Contents/sdk/default/openharmony/toolchains/hdc",
        )),
        rust_target_installed: true,
        signing: SigningProbe {
            ok: true,
            detail: "signingConfig `default` ready (storeFile, profile, certpath present)".into(),
            fix_hint: None,
        },
        devices: DeviceProbe {
            targets: vec![HdcTarget {
                serial: "88Z9K26525025969".into(),
                transport: Some("USB".into()),
                status: Some("Connected".into()),
            }],
            error: None,
        },
    }
}

fn missing_probe() -> HarmonyosProbe {
    HarmonyosProbe {
        deveco_sdk_home: None,
        ohos_ndk_home: None,
        hvigorw: None,
        hdc: None,
        rust_target_installed: false,
        signing: SigningProbe {
            ok: false,
            detail: "no signingConfigs in platform-shells/harmonyos/build-profile.json5".into(),
            fix_hint: Some(
                "Open platform-shells/harmonyos in DevEco Studio > Project Structure > Signing Configs"
                    .into(),
            ),
        },
        devices: DeviceProbe {
            targets: Vec::new(),
            error: Some("hdc not found".into()),
        },
    }
}

fn run_opts(device: Option<&str>, release: bool) -> RunPlanOptions {
    RunPlanOptions {
        target: DevTarget::Harmonyos,
        device: device.map(str::to_string),
        release,
        dev_reload_state: None,
        swift_only_fast_path: false,
        package: None,
        bin: None,
        example: None,
    }
}

fn find_check<'a>(checks: &'a [DoctorCheck], name: &str) -> &'a DoctorCheck {
    checks
        .iter()
        .find(|check| check.name == name)
        .unwrap_or_else(|| panic!("missing doctor check `{name}`"))
}

#[test]
fn harmony_doctor_missing_tools_reports_actionable_fix_hints() {
    let probe = missing_probe();
    let checks = doctor_checks_from_probe(&probe);
    assert!(
        find_check(&checks, "deveco_sdk_home")
            .fix_hint
            .as_deref()
            .unwrap()
            .contains("DevEco Studio")
    );
    assert!(
        find_check(&checks, "ohos_ndk_home")
            .fix_hint
            .as_deref()
            .unwrap()
            .contains("OHOS_NDK_HOME")
    );
    assert!(
        find_check(&checks, "harmonyos_hvigorw")
            .fix_hint
            .as_deref()
            .unwrap()
            .contains("hvigorw")
    );
    assert!(
        find_check(&checks, "harmonyos_hdc")
            .fix_hint
            .as_deref()
            .unwrap()
            .contains("hdc")
    );
    assert!(
        find_check(&checks, "rust_target_aarch64_unknown_linux_ohos")
            .fix_hint
            .as_deref()
            .unwrap()
            .contains("rustup target add aarch64-unknown-linux-ohos")
    );
    assert!(
        find_check(&checks, "harmonyos_signing")
            .fix_hint
            .as_deref()
            .unwrap()
            .contains("Signing Configs")
    );

    let mut human_out = Vec::new();
    let mut human_err = Vec::new();
    let mut human_ctx = IoContext::new(false, &mut human_out, &mut human_err);
    let human_code = run_target_doctor_with(
        &mut human_ctx,
        DevTarget::Harmonyos,
        &HarmonyosMockAdapter {
            probe: probe.clone(),
        },
        Path::new("."),
    );
    assert_eq!(human_code, 1);
    let text = String::from_utf8(human_out).unwrap();
    assert!(text.contains("[FAIL] deveco_sdk_home"));
    assert!(text.contains("Fix: Install DevEco Studio"));
    assert!(text.contains("Fix: Install HarmonyOS SDK NDK"));
    assert!(text.contains("[FAIL] harmonyos_signing"));

    let mut json_out = Vec::new();
    let mut json_err = Vec::new();
    let mut json_ctx = IoContext::new(true, &mut json_out, &mut json_err);
    let json_code = run_target_doctor_with(
        &mut json_ctx,
        DevTarget::Harmonyos,
        &HarmonyosMockAdapter { probe },
        Path::new("."),
    );
    assert_eq!(json_code, 1);
    let envelope: serde_json::Value =
        serde_json::from_slice(&json_out).expect("doctor --json failure must emit pure JSON");
    assert_eq!(envelope["ok"], serde_json::json!(false));
    assert_eq!(
        envelope["error"]["details"]["ready"],
        serde_json::json!(false)
    );
}

#[test]
fn harmony_doctor_distinguishes_buildable_no_device_state() {
    let mut probe = ready_probe();
    probe.devices = DeviceProbe {
        targets: Vec::new(),
        error: None,
    };
    let checks = doctor_checks_from_probe(&probe);
    for name in [
        "deveco_sdk_home",
        "ohos_ndk_home",
        "harmonyos_hvigorw",
        "harmonyos_hdc",
        "harmonyos_signing",
        "rust_target_aarch64_unknown_linux_ohos",
    ] {
        assert!(find_check(&checks, name).ok, "{name} should pass");
    }
    let device = find_check(&checks, "harmonyos_device");
    assert!(!device.ok);
    assert!(device.detail.contains("buildable"));
    assert!(device.detail.contains("no connected HarmonyOS device"));
    assert!(
        device
            .fix_hint
            .as_deref()
            .unwrap()
            .contains("Connect a HarmonyOS device")
    );

    let report = TargetDoctorReport::from_checks(DevTarget::Harmonyos, checks, Vec::new());
    let readiness = report.readiness();
    assert!(!report.ready);
    assert!(readiness.buildable);
    assert!(readiness.packageable);
    assert!(!readiness.device_ready);
    assert_eq!(readiness.missing_for_device, vec!["harmonyos_device"]);
}

#[test]
fn harmony_run_plan_includes_compile_sign_install_and_launch_steps() {
    let opts = run_opts(None, false);
    let probe = ready_probe();
    let steps =
        plan_harmonyos_run_from_probe(&opts, Path::new("."), &probe).expect("harmonyos run plan");
    assert_eq!(steps.len(), 3);
    assert_eq!(steps[0].program, "bash");
    assert_eq!(
        steps[0].args[0],
        "platform-shells/scripts/build-harmonyos.sh"
    );
    assert!(steps[0].args.contains(&"--hap".to_string()));
    assert!(steps[0].args.contains(&"--debug".to_string()));
    assert!(steps[0].env.iter().any(|(key, _)| key == "OHOS_NDK_HOME"));
    assert_eq!(steps[1].args[0..2], ["-t", "88Z9K26525025969"]);
    assert!(steps[1].args.contains(&"install".to_string()));
    assert!(steps[1].args.contains(&"-r".to_string()));
    assert!(
        steps[1]
            .args
            .last()
            .unwrap()
            .ends_with("entry-default-signed.hap")
    );
    assert!(steps[2].args.contains(&"shell".to_string()));
    assert!(steps[2].args.contains(&"aa".to_string()));
    assert!(steps[2].args.contains(&"start".to_string()));
    assert!(steps[2].args.contains(&"EntryAbility".to_string()));
    assert!(steps[2].args.contains(&"com.yonjay.ironside".to_string()));

    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut ctx = IoContext::new(false, &mut out, &mut err);
    let code = execute_plan_with(
        &mut ctx,
        "run",
        &run_opts(None, true),
        true,
        &HarmonyosMockAdapter { probe },
        Path::new("."),
    );
    assert_eq!(code, EXIT_OK);
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("[1/3]"));
    assert!(text.contains("build-harmonyos.sh --hap --device --flagship --release"));
    assert!(text.contains("install -r"));
    assert!(text.contains("aa start -a EntryAbility -b com.yonjay.ironside"));
}

#[test]
fn harmony_run_without_device_reports_buildable_error_with_fix() {
    let mut probe = ready_probe();
    probe.devices = DeviceProbe {
        targets: Vec::new(),
        error: None,
    };
    let err = plan_harmonyos_run_from_probe(&run_opts(None, false), Path::new("."), &probe)
        .expect_err("no-device plan should explain buildability");
    assert!(err.contains("HarmonyOS app is buildable"));
    assert!(err.contains("no connected HarmonyOS device"));
    assert!(err.contains("Fix: Connect a USB device"));
    assert!(err.contains("--device <serial>"));

    let mut out = Vec::new();
    let mut stderr = Vec::new();
    let mut ctx = IoContext::new(false, &mut out, &mut stderr);
    let code = execute_plan_with(
        &mut ctx,
        "run",
        &run_opts(None, false),
        true,
        &HarmonyosMockAdapter { probe },
        Path::new("."),
    );
    assert_eq!(code, 1);
    let text = String::from_utf8(stderr).unwrap();
    assert!(text.contains("buildable"));
    assert!(text.contains("Fix: Connect a USB device"));

    let mut missing = missing_probe();
    missing.devices.error = None;
    let err = plan_harmonyos_run_from_probe(&run_opts(None, false), Path::new("."), &missing)
        .expect_err("missing toolchain must fail before device resolution");
    assert!(err.contains("HarmonyOS build toolchain is not ready"));
    assert!(err.contains("Fix: Install DevEco Studio"));
    assert!(!err.contains("no connected HarmonyOS device"));
}

#[test]
fn harmony_run_device_selection_prefers_usb_and_rejects_unreachable_devices() {
    let mut probe = ready_probe();
    probe.devices.targets = vec![
        HdcTarget {
            serial: "127.0.0.1:5555".into(),
            transport: Some("TCP".into()),
            status: Some("Connected".into()),
        },
        HdcTarget {
            serial: "88Z9K26525025969".into(),
            transport: Some("USB".into()),
            status: Some("Connected".into()),
        },
    ];
    assert_eq!(
        resolve_harmonyos_run_device(None, &probe).unwrap(),
        "88Z9K26525025969"
    );
    assert_eq!(
        resolve_harmonyos_run_device(Some("127.0.0.1:5555"), &probe).unwrap(),
        "127.0.0.1:5555"
    );

    probe.devices.targets = vec![HdcTarget {
        serial: "88Z9K26525025969".into(),
        transport: Some("USB".into()),
        status: Some("Offline".into()),
    }];
    let unreachable = resolve_harmonyos_run_device(Some("88Z9K26525025969"), &probe)
        .expect_err("offline device must be rejected");
    assert!(unreachable.contains("not reachable"));
    assert!(unreachable.contains("Unlock the device"));
    let auto = resolve_harmonyos_run_device(None, &probe)
        .expect_err("offline-only device must be rejected");
    assert!(auto.contains("buildable"));
    assert!(auto.contains("unreachable"));
}

#[test]
fn harmony_signing_detection_prompts_when_material_is_missing() {
    let root = std::env::temp_dir().join(format!(
        "ironside-harmony-signing-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("platform-shells/harmonyos")).unwrap();

    let no_config = detect_signing(&root);
    assert!(!no_config.ok);
    assert!(
        no_config
            .fix_hint
            .as_deref()
            .unwrap()
            .contains("Signing Configs")
    );

    let profile = serde_json::json!({
        "app": {
            "signingConfigs": [{
                "name": "default",
                "material": {
                    "storeFile": "/nonexistent/default.p12",
                    "profile": "/nonexistent/default.p7b",
                    "certpath": "/nonexistent/default.cer"
                }
            }],
            "products": [{ "name": "default", "signingConfig": "default" }]
        }
    });
    std::fs::write(
        root.join("platform-shells/harmonyos/build-profile.json5"),
        serde_json::to_string_pretty(&profile).unwrap(),
    )
    .unwrap();
    let incomplete = detect_signing(&root);
    assert!(!incomplete.ok);
    assert!(
        incomplete
            .detail
            .contains("signingConfig `default` incomplete")
    );
    assert!(
        incomplete
            .fix_hint
            .as_deref()
            .unwrap()
            .contains("DevEco Studio")
    );

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn harmony_hdc_verbose_parser_tracks_transport_status_and_placeholders() {
    let sample = "[Empty]\n\
                  127.0.0.1:5555\t\tTCP\tConnected\tlocalhost\n\
                  88Z9K26525025969\t\tUSB\tConnected\tlocalhost\n\
                  OFFLINE-01\t\tUSB\tOffline\tlocalhost\n\
                  UNAUTH-02\t\tUSB\tUnauthorized\tlocalhost\n";
    let targets = parse_hdc_targets_verbose(sample);
    assert_eq!(targets.len(), 4);
    assert_eq!(targets[0].serial, "127.0.0.1:5555");
    assert_eq!(targets[0].transport.as_deref(), Some("TCP"));
    assert!(targets[0].is_online());
    assert!(!targets[0].is_usb());
    assert!(targets[1].is_usb());
    assert!(targets[1].is_online());
    assert!(!targets[2].is_online());
    assert!(!targets[3].is_online());
}

#[test]
fn harmony_cli_parses_doctor_and_run_flags() {
    let doctor = CliArgs::try_parse_from(["is", "doctor", "--target", "harmonyos"])
        .expect("parse harmonyos doctor");
    assert!(matches!(
        doctor.command,
        CliCommand::Doctor {
            target: Some(DevTarget::Harmonyos)
        }
    ));

    let run = CliArgs::try_parse_from([
        "is",
        "run",
        "--target",
        "harmonyos",
        "--device",
        "88Z9K26525025969",
        "--release",
        "--dry-run",
    ])
    .expect("parse harmonyos run");
    match run.command {
        CliCommand::Run {
            target,
            device,
            release,
            dry_run,
        } => {
            assert_eq!(target, DevTarget::Harmonyos);
            assert_eq!(device.as_deref(), Some("88Z9K26525025969"));
            assert!(release);
            assert!(dry_run);
        }
        other => panic!("expected Run subcommand, got {other:?}"),
    }
}
