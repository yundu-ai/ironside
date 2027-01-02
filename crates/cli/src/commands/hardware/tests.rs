use std::path::PathBuf;

use ironside_protocol::cli::EXIT_OK;
use serde_json::Value;

use crate::cli::args::{
    DevTarget, HardwareBoardArg, HardwareBridgeTransportArg, HardwareCommand,
    HardwareDisplayPresetArg, HardwareFrameOpArg, HardwareInputKindArg, HardwareTransportFilterArg,
};
use crate::cli::output::IoContext;
use crate::commands::dev::DevCommandOptions;

use super::discovery::{HardwareUserConfig, parse_hardware_toml, resolve_device};
use super::run;
use super::toolchain::{probe_embedded_doctor, run_hardware_dev_session};

#[test]
fn hardware_list_resolve_inspect_and_input_work_offline_on_simulated_boards() {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut ctx = IoContext::new(true, &mut out, &mut err);
    assert_eq!(
        run(
            &mut ctx,
            HardwareCommand::List {
                transport: HardwareTransportFilterArg::Sim,
                limit: 10,
            }
        ),
        EXIT_OK
    );
    let env: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(env["ok"], true);
    assert_eq!(env["data"]["count"], 2);

    out.clear();
    let mut ctx = IoContext::new(true, &mut out, &mut err);
    assert_eq!(
        run(
            &mut ctx,
            HardwareCommand::Inspect {
                device: "sim-st7789".into(),
                baud: None,
            }
        ),
        EXIT_OK
    );
    let insp: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(insp["data"]["status"]["connected"], true);
    assert_eq!(insp["data"]["status"]["display"]["width"], 240);

    out.clear();
    let mut ctx = IoContext::new(true, &mut out, &mut err);
    assert_eq!(
        run(
            &mut ctx,
            HardwareCommand::SendInput {
                device: "sim-st7789".into(),
                kind: HardwareInputKindArg::Encoder,
                params: r#"{"id":0,"delta":3,"pressed":false}"#.into(),
                dry_run: false,
            }
        ),
        EXIT_OK
    );
    let sent: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(sent["data"]["delivered"], 1);
    assert_eq!(sent["data"]["schema_valid"], true);

    out.clear();
    let mut ctx = IoContext::new(true, &mut out, &mut err);
    assert_eq!(
        run(
            &mut ctx,
            HardwareCommand::Frame {
                device: "sim-ssd1306".into(),
                op: HardwareFrameOpArg::Ping,
                payload: Some(r#"{"nonce":77}"#.into()),
                baud: None,
            }
        ),
        EXIT_OK
    );
    let frame: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(frame["data"]["nonce"], 77);
}

#[test]
fn hardware_init_and_flash_bridge_support_dry_run_and_disk_generation() {
    let tmp = std::env::temp_dir().join(format!("ironside-hw-bridge-test-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);

    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut ctx = IoContext::new(true, &mut out, &mut err);
    assert_eq!(
        run(
            &mut ctx,
            HardwareCommand::InitBridge {
                dir: tmp.clone(),
                board: HardwareBoardArg::Esp32s3,
                display: HardwareDisplayPresetArg::St7789Rgb565,
                transport: HardwareBridgeTransportArg::UsbCdc,
                dry_run: true,
            }
        ),
        EXIT_OK
    );
    assert!(!tmp.exists(), "dry-run must not write files");

    out.clear();
    let mut ctx = IoContext::new(true, &mut out, &mut err);
    assert_eq!(
        run(
            &mut ctx,
            HardwareCommand::InitBridge {
                dir: tmp.clone(),
                board: HardwareBoardArg::Esp32c3,
                display: HardwareDisplayPresetArg::Ssd1306Mono1,
                transport: HardwareBridgeTransportArg::Uart,
                dry_run: false,
            }
        ),
        EXIT_OK
    );
    assert!(tmp.join("Cargo.toml").is_file());
    assert!(tmp.join("src/lib.rs").is_file());

    out.clear();
    let mut ctx = IoContext::new(true, &mut out, &mut err);
    assert_eq!(
        run(
            &mut ctx,
            HardwareCommand::FlashBridge {
                dir: tmp.clone(),
                device: "sim-ssd1306".into(),
                baud: Some(460_800),
                dry_run: true,
            }
        ),
        EXIT_OK
    );
    let flash: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(flash["data"]["dry_run"], true);
    assert_eq!(flash["data"]["command"]["program"], "espflash");

    let _ = std::fs::remove_dir_all(&tmp);
}

#[test]
fn hardware_dev_session_and_config_parser_work_end_to_end() {
    let cfg = parse_hardware_toml(
        "default_device = \"sim-ssd1306\"\nbaud = 460800\ndisplay = \"ssd1306\"\n",
        Some(PathBuf::from("/tmp/hardware.toml")),
    );
    assert_eq!(cfg.default_baud, Some(460_800));
    assert_eq!(
        resolve_device("127.0.0.1:7789", &cfg).unwrap().endpoint,
        "127.0.0.1:7789"
    );
    assert_eq!(
        resolve_device("/dev/cu.usbmodem101", &HardwareUserConfig::default())
            .unwrap()
            .endpoint,
        "/dev/cu.usbmodem101"
    );

    let report = probe_embedded_doctor(DevTarget::Esp32, std::path::Path::new("."));
    assert!(report.ready);
    assert!(!report.detected_devices.is_empty());

    let state =
        std::env::temp_dir().join(format!("ironside-hw-dev-state-{}.json", std::process::id()));
    let _ = std::fs::remove_file(&state);
    let opts = DevCommandOptions {
        target: DevTarget::Esp32,
        device: Some("sim-st7789".into()),
        state_file: Some(state.clone()),
        once: true,
        qr: false,
        host: None,
        port: 0,
        usb: false,
        hotpatch: false,
        package: None,
        bin: None,
        example: None,
        allow_wildcard_bind: false,
        transport: None,
        baud: Some(921_600),
        display: Some("st7789".into()),
        watch: None,
        devtools: false,
        devtools_port: 0,
    };
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut ctx = IoContext::new(true, &mut out, &mut err);
    assert_eq!(
        run_hardware_dev_session(&mut ctx, &opts, std::path::Path::new(".")),
        EXIT_OK
    );
    let env: Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(env["data"]["zero_reflash"], true);
    assert_eq!(env["data"]["bridge_status"]["frames_acked"], 1);
    let _ = std::fs::remove_file(&state);
}
