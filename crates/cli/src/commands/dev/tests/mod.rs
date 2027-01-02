mod live_loop;
mod session_replay;
mod usb_forward;

use std::path::Path;
use std::time::Duration;

use clap::Parser;
use ironside_core::scene::RenderScene;
use ironside_devtools::preview::{
    PreviewClient, PreviewClientConfig, PreviewHostMsg, PreviewUri, ViewportMetrics,
};
use ironside_protocol::cli::EXIT_OK;
use serde_json::json;

use crate::cli::args::{CliArgs, CliCommand, DevTarget};
use crate::cli::output::IoContext;

use super::adapter::{
    CommandStep, DoctorCheck, RunPlanOptions, SystemToolchainAdapter, TargetDoctorReport,
    TargetToolchainAdapter,
};
use super::preview_relay::{
    PreviewRelayConfig, PreviewRelayHandle, detect_custom_native_bridges, detect_lan_ip,
    format_custom_bridge_fallback_notice, format_usb_forwarding_hints,
};
use super::qr::{
    QrCode, compute_format_bits, compute_version_bits, rs_compute_remainder, rs_generator_poly,
};
use super::reload::{DevReloadSnapshot, load_reload_snapshot, save_reload_snapshot};
use super::{
    DevCommandOptions, dev_app_with, execute_plan_with, package_app_with, run_target_doctor_with,
};

struct MockToolchainAdapter {
    ready: bool,
}

impl TargetToolchainAdapter for MockToolchainAdapter {
    fn probe_doctor(&self, target: DevTarget, _root: &Path) -> TargetDoctorReport {
        TargetDoctorReport {
            target: target.as_str().into(),
            ready: self.ready,
            checks: vec![DoctorCheck {
                name: "ios_local_signing_xcconfig".into(),
                ok: self.ready,
                detail: if self.ready {
                    "LocalSigning.xcconfig ok".into()
                } else {
                    "missing LocalSigning.xcconfig".into()
                },
                fix_hint: (!self.ready).then(|| "create LocalSigning.xcconfig".into()),
            }],
            detected_devices: vec!["iPhone 17 Pro".into()],
        }
    }

    fn plan_run(&self, opts: &RunPlanOptions, root: &Path) -> Result<Vec<CommandStep>, String> {
        SystemToolchainAdapter.plan_run(opts, root)
    }

    fn plan_package(&self, target: DevTarget, root: &Path) -> Result<Vec<CommandStep>, String> {
        SystemToolchainAdapter.plan_package(target, root)
    }

    fn execute_step(&self, _step: &CommandStep, _root: &Path) -> Result<i32, String> {
        Ok(0)
    }
}

#[test]
fn doctor_reports_actionable_fix_when_signing_missing() {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut ctx = IoContext::new(true, &mut out, &mut err);
    let code = run_target_doctor_with(
        &mut ctx,
        DevTarget::Ios,
        &MockToolchainAdapter { ready: false },
        Path::new("."),
    );
    assert_eq!(code, 1);
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("create LocalSigning.xcconfig"));
}

#[test]
fn ios_run_plan_includes_zero_web_dom_build_sign_install_and_launch() {
    let opts = RunPlanOptions {
        target: DevTarget::Ios,
        device: Some("00008150-001870C80CA1401C".into()),
        release: false,
        dev_reload_state: None,
        swift_only_fast_path: false,
        package: None,
        bin: None,
        example: None,
    };
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut ctx = IoContext::new(true, &mut out, &mut err);
    let code = execute_plan_with(
        &mut ctx,
        "run",
        &opts,
        true,
        &MockToolchainAdapter { ready: true },
        Path::new("."),
    );
    assert_eq!(code, EXIT_OK);
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("build-ios.sh"));
    assert!(text.contains("xcodebuild"));
    assert!(text.contains("devicectl"));
}

#[test]
fn dev_reload_snapshot_roundtrips_action_log_and_view_state() {
    let dir = std::env::temp_dir().join("ironside-dev-reload-test");
    let path = dir.join("state.json");
    let snap = DevReloadSnapshot {
        schema_version: 1,
        kernel_revision: 42,
        active_route: "my_shelf".into(),
        scroll_offset_y: 312.5,
        draft_text: "Piranesi 阅读笔记".into(),
        action_log_tail: vec![json!({ "action": "daypulse.log_session", "rev": 42 })],
    };
    save_reload_snapshot(&path, &snap).expect("save snapshot");
    let loaded = load_reload_snapshot(&path)
        .expect("load snapshot")
        .expect("snapshot exists");
    assert_eq!(loaded, snap);
    let _ = std::fs::remove_file(&path);
}

#[test]
fn package_plan_delegates_to_xtask_zero_residue_audit() {
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut ctx = IoContext::new(true, &mut out, &mut err);
    let code = package_app_with(
        &mut ctx,
        DevTarget::Macos,
        true,
        &MockToolchainAdapter { ready: true },
        Path::new("."),
    );
    assert_eq!(code, EXIT_OK);
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("ironside-xtask"));
    assert!(text.contains("macos-app"));
}

#[test]
fn cli_dev_parses_qr_host_port_and_usb_flags() {
    let parsed = CliArgs::try_parse_from([
        "is",
        "dev",
        "--qr",
        "--host",
        "192.168.1.42",
        "--port",
        "9450",
        "--usb",
        "--once",
    ])
    .expect("parse is dev flags");

    match parsed.command {
        CliCommand::Dev {
            qr,
            host,
            port,
            usb,
            once,
            ..
        } => {
            assert!(qr);
            assert_eq!(host.as_deref(), Some("192.168.1.42"));
            assert_eq!(port, 9450);
            assert!(usb);
            assert!(once);
        }
        other => panic!("expected Dev subcommand, got {other:?}"),
    }

    let defaults = CliArgs::try_parse_from(["is", "dev"]).expect("parse defaults");
    match defaults.command {
        CliCommand::Dev {
            qr,
            host,
            port,
            usb,
            ..
        } => {
            assert!(!qr);
            assert!(host.is_none());
            assert_eq!(port, 0);
            assert!(!usb);
        }
        other => panic!("expected Dev subcommand, got {other:?}"),
    }
}

#[test]
fn qr_encoder_validates_versions_finders_bch_rs_and_roundtrips_preview_uri() {
    // Verify ISO/IEC 18004 standard Version 7 & 8 BCH(18, 6) words.
    assert_eq!(compute_version_bits(7), 0x07C94);
    assert_eq!(compute_version_bits(8), 0x085BC);

    // Verify ISO/IEC 18004 standard Format Info word for ECC L (01), mask 0 -> 0x77C4.
    assert_eq!(compute_format_bits(0), 0x77C4);

    // Verify Reed-Solomon remainder on known ISO/IEC 18004 V1-M/L example polynomial properties.
    let poly = rs_generator_poly(7);
    assert_eq!(poly.len(), 7);
    let rem = rs_compute_remainder(&[0x10, 0x20, 0x0C, 0x56, 0x61], &poly);
    assert_eq!(rem.len(), 7);

    // Version 1 (<= 17 bytes)
    let v1 = QrCode::encode(b"ironside").expect("encode v1");
    assert_eq!(v1.version(), 1);
    assert_eq!(v1.size(), 21);
    assert_eq!(v1.verify_and_decode_payload().unwrap(), b"ironside");

    // Typical `ironside-dev://...` URI (~75 bytes -> Version 4)
    let uri = "ironside-dev://192.168.1.88:54321?token=0123456789abcdef0123456789abcdef&v=1";
    let qr = QrCode::encode(uri.as_bytes()).expect("encode preview uri");
    assert_eq!(qr.version(), 4);
    assert_eq!(qr.size(), 33);
    assert_eq!(qr.to_matrix().len(), 33);

    // Verify all 3 finder patterns (7x7 outer dark border + inner 3x3 dark core).
    let size = qr.size();
    for (ox, oy) in [(0, 0), (size - 7, 0), (0, size - 7)] {
        for x in 0..7 {
            assert!(qr.get(ox + x, oy));
            assert!(qr.get(ox + x, oy + 6));
        }
        for y in 0..7 {
            assert!(qr.get(ox, oy + y));
            assert!(qr.get(ox + 6, oy + y));
        }
        for dy in 2..=4 {
            for dx in 2..=4 {
                assert!(qr.get(ox + dx, oy + dy));
            }
        }
    }

    // Verify full matrix decode back to exact URI (checks format bits, mask, RS ECC, byte stream).
    let decoded = qr.verify_and_decode_payload().expect("decode matrix");
    assert_eq!(String::from_utf8(decoded).unwrap(), uri);

    // Verify terminal Unicode half-block rendering.
    let rendered = qr.render_terminal();
    assert!(!rendered.is_empty());
    assert!(
        rendered
            .chars()
            .all(|c| matches!(c, '▀' | '▄' | '█' | ' ' | '\n'))
    );
    assert!(rendered.contains('▀') || rendered.contains('▄') || rendered.contains('█'));

    // Multi-block Version 7 (145 bytes) roundtrip
    let long_uri = format!(
        "ironside-dev://192.168.100.200:49152?token={}&v=1&session={}",
        "a".repeat(48),
        "b".repeat(48)
    );
    let qr_v7 = QrCode::encode(long_uri.as_bytes()).expect("encode v7");
    assert_eq!(qr_v7.version(), 7);
    assert_eq!(
        qr_v7.verify_and_decode_payload().unwrap(),
        long_uri.as_bytes()
    );
}

#[test]
fn preview_relay_keeps_client_tcp_alive_across_rebuild_and_delivers_new_frame() {
    let mut relay = PreviewRelayHandle::start(PreviewRelayConfig {
        host: Some("127.0.0.1".into()),
        port: 0,
        usb: true,
        allow_wildcard_bind: false,
        token: Some("relay-test-token-1234567890abcdef".into()),
        discovery_dir: None,
        app_name: None,
    })
    .expect("start preview relay");

    let uri_str = relay.uri_string();
    let parsed_uri = PreviewUri::parse(&uri_str).expect("parse relay uri");
    assert_eq!(parsed_uri.host, "127.0.0.1");
    assert_eq!(parsed_uri.port, relay.local_port());
    assert_eq!(parsed_uri.token, "relay-test-token-1234567890abcdef");
    assert_eq!(
        String::from_utf8(relay.qr_code().verify_and_decode_payload().unwrap()).unwrap(),
        uri_str
    );

    let banner = relay.format_banner();
    assert!(banner.contains(&uri_str));
    assert!(banner.contains(&format!(
        "iproxy {} {}",
        relay.local_port(),
        relay.local_port()
    )));
    assert!(banner.contains(&format!(
        "adb reverse tcp:{} tcp:{}",
        relay.local_port(),
        relay.local_port()
    )));
    assert!(!detect_lan_ip().is_empty());
    assert!(format_usb_forwarding_hints(8080).contains("iproxy 8080 8080"));

    // Connect a real PreviewClient over TCP.
    let mut client = PreviewClient::connect(PreviewClientConfig {
        addr: format!("127.0.0.1:{}", relay.local_port()),
        token: parsed_uri.token,
        viewport: ViewportMetrics::default(),
        asset_cache_capacity: 32,
    })
    .expect("connect preview client");

    // Wait briefly for server session registration.
    for _ in 0..20 {
        if relay.connected_client_count() == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(relay.connected_client_count(), 1);

    // 1. Initial frame before reload
    let (seq1, delivered1) = relay.publish_frame(1, &RenderScene::default(), &[]);
    assert_eq!(seq1, 1);
    assert_eq!(delivered1, 1);
    match client.recv_next().expect("recv initial frame") {
        PreviewHostMsg::Frame {
            frame_seq,
            kernel_revision,
            ..
        } => {
            assert_eq!(frame_seq, 1);
            assert_eq!(kernel_revision, 1);
        }
        other => panic!("expected Frame, got {other:?}"),
    }

    // 2. Simulate hot reload: relay sends Rebuilding while keeping TCP connection alive.
    let notified = relay.notify_rebuilding("incremental rust rebuild");
    assert_eq!(notified, 1);
    match client.recv_next().expect("recv rebuilding notice") {
        PreviewHostMsg::Rebuilding { reason } => {
            assert_eq!(reason, "incremental rust rebuild");
        }
        other => panic!("expected Rebuilding, got {other:?}"),
    }
    assert_eq!(client.rebuilding_reason(), Some("incremental rust rebuild"));
    assert_eq!(relay.connected_client_count(), 1);

    // 3. After rebuild completes, push fresh first frame on the SAME TCP connection.
    let (seq2, delivered2) = relay.publish_frame(2, &RenderScene::default(), &[]);
    assert_eq!(seq2, 2);
    assert_eq!(delivered2, 1);
    match client.recv_next().expect("recv post-rebuild frame") {
        PreviewHostMsg::Frame {
            frame_seq,
            kernel_revision,
            ..
        } => {
            assert_eq!(frame_seq, 2);
            assert_eq!(kernel_revision, 2);
        }
        other => panic!("expected post-rebuild Frame, got {other:?}"),
    }
    assert_eq!(client.rebuilding_reason(), None);

    relay.stop();
}

#[test]
fn custom_native_bridge_detection_and_fallback_notice() {
    let root = std::env::temp_dir().join(format!(
        "ironside-custom-bridge-test-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("native/ios")).unwrap();
    std::fs::create_dir_all(root.join("native/android")).unwrap();
    std::fs::create_dir_all(root.join("native/harmony")).unwrap();
    std::fs::create_dir_all(root.join("platform-shells/ios")).unwrap();
    std::fs::create_dir_all(root.join("target/debug")).unwrap();

    // User custom native bridges (must be detected)
    std::fs::write(root.join("native/ios/CameraBridge.swift"), "// swift").unwrap();
    std::fs::write(root.join("native/android/NfcPlugin.kt"), "// kt").unwrap();
    std::fs::write(root.join("native/harmony/SensorBridge.ets"), "// ets").unwrap();
    // Framework & build dirs (must be ignored)
    std::fs::write(root.join("platform-shells/ios/BuiltIn.swift"), "// ignored").unwrap();
    std::fs::write(root.join("target/debug/Generated.swift"), "// ignored").unwrap();

    let report = detect_custom_native_bridges(&root);
    assert!(report.has_custom_bridges());
    assert_eq!(report.files.len(), 3);
    assert_eq!(report.targets, vec!["ios", "android", "harmonyos"]);

    let notice = format_custom_bridge_fallback_notice(&report).expect("fallback notice");
    assert!(notice.contains("CameraBridge.swift"));
    assert!(notice.contains("is run --target ios"));
    assert!(notice.contains("is run --target android"));
    assert!(notice.contains("is run --target harmonyos"));

    // Verify `dev_app_with --qr --once` emits both banner/QR and fallback notice.
    let mut out = Vec::new();
    let mut err = Vec::new();
    let mut ctx = IoContext::new(false, &mut out, &mut err);
    let code = dev_app_with(
        &mut ctx,
        DevCommandOptions {
            target: DevTarget::Desktop,
            device: None,
            state_file: Some(root.join("state.json")),
            once: true,
            qr: true,
            host: Some("127.0.0.1".into()),
            port: 0,
            usb: true,
            hotpatch: false,
            package: None,
            bin: None,
            example: Some("daypulse".into()),
            allow_wildcard_bind: false,
            transport: None,
            baud: None,
            display: None,
            watch: None,
            devtools: true,
            devtools_port: 0,
        },
        &MockToolchainAdapter { ready: true },
        &root,
    );
    assert_eq!(code, EXIT_OK);
    let text = String::from_utf8(out).unwrap();
    assert!(text.contains("ironside-dev://127.0.0.1:"));
    assert!(text.contains("Ironside Web DevTools"));
    assert!(text.contains("http://127.0.0.1:"));
    assert!(text.contains("iproxy"));
    assert!(text.contains("adb reverse"));
    assert!(text.contains("is run --target ios"));

    let _ = std::fs::remove_dir_all(&root);
}
