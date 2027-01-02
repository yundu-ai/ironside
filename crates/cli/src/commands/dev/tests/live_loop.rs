use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use clap::CommandFactory;
use ironside_core::geometry::{Point, Rect};
use ironside_core::scene::{DrawCall, RenderScene};
use ironside_core::style::Color;
use ironside_devtools::preview::{
    AppToRelayMsg, ENV_PREVIEW_IPC_ADDR, ENV_PREVIEW_IPC_SECRET, PreviewClient,
    PreviewClientConfig, PreviewHostMsg, PreviewInputEvent, PreviewIpcClient, PreviewPointerKind,
    PreviewUri, RelayToAppMsg, ViewportMetrics,
};
use ironside_protocol::cli::{EXIT_OK, EXIT_USAGE_OR_CONTRACT};

use crate::cli::args::{CliArgs, DevTarget};
use crate::cli::output::IoContext;

use super::super::adapter::{
    CommandStep, DoctorCheck, RunPlanOptions, RunningChildProcess, SystemToolchainAdapter,
    TargetDoctorReport, TargetToolchainAdapter,
};
use super::super::{DevCommandOptions, HONEST_DEV_RELOAD_MODE, dev_app_with};

struct ThreadChild {
    done: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

impl RunningChildProcess for ThreadChild {
    fn try_wait(&mut self) -> Result<Option<i32>, String> {
        if self.done.load(Ordering::SeqCst) {
            if let Some(h) = self.handle.take() {
                let _ = h.join();
            }
            Ok(Some(0))
        } else {
            Ok(None)
        }
    }

    fn kill_and_wait(&mut self) -> Result<(), String> {
        self.done.store(true, Ordering::SeqCst);
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum LoopChildMode {
    InputRoundtrip,
    Level1AssetReload,
}

struct LiveLoopAdapter {
    mode: LoopChildMode,
    spawn_count: Arc<AtomicUsize>,
    received_inputs: Arc<AtomicUsize>,
    reloaded_paths: Arc<Mutex<Vec<Vec<String>>>>,
}

impl TargetToolchainAdapter for LiveLoopAdapter {
    fn probe_doctor(&self, target: DevTarget, _root: &Path) -> TargetDoctorReport {
        TargetDoctorReport {
            target: target.as_str().into(),
            ready: true,
            checks: vec![DoctorCheck {
                name: "ok".into(),
                ok: true,
                detail: "ok".into(),
                fix_hint: None,
            }],
            detected_devices: Vec::new(),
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

    fn spawn_step(
        &self,
        step: &CommandStep,
        _workspace_root: &Path,
    ) -> Result<Box<dyn RunningChildProcess>, String> {
        self.spawn_count.fetch_add(1, Ordering::SeqCst);
        let addr = step_env(step, ENV_PREVIEW_IPC_ADDR)?;
        let secret = step_env(step, ENV_PREVIEW_IPC_SECRET)?;
        let done = Arc::new(AtomicBool::new(false));
        let done_bg = Arc::clone(&done);
        let received_inputs = Arc::clone(&self.received_inputs);
        let reloaded_paths = Arc::clone(&self.reloaded_paths);
        let mode = self.mode;

        let handle = std::thread::spawn(move || {
            let mut ipc = PreviewIpcClient::connect(&addr, &secret).expect("child connect IPC");
            let mut clicks = 0usize;
            let mut active_session = None;
            while !done_bg.load(Ordering::SeqCst) {
                match ipc.recv_timeout(Duration::from_millis(35)) {
                    Ok(Some(RelayToAppMsg::SessionConnected { session_id, .. })) => {
                        active_session = Some(session_id);
                        let label = match mode {
                            LoopChildMode::InputRoundtrip => "live-initial",
                            LoopChildMode::Level1AssetReload => "asset-v1",
                        };
                        let mut scene = text_scene(label);
                        if matches!(mode, LoopChildMode::InputRoundtrip) {
                            scene.draw_calls.insert(
                                0,
                                DrawCall::Rectangle {
                                    rect: Rect::new(0.0, 0.0, 393.0, 852.0),
                                    color: Color::rgb(20, 24, 34),
                                    corner_radius: 0.0,
                                    border: None,
                                },
                            );
                        }
                        let _ = ipc.send(&AppToRelayMsg::SessionFrame {
                            session_id,
                            kernel_revision: 1,
                            scene: Box::new(scene),
                            native_controls: Vec::new(),
                        });
                    }
                    Ok(Some(RelayToAppMsg::InputBatch { session_id, events }))
                        if matches!(mode, LoopChildMode::InputRoundtrip) =>
                    {
                        clicks += events.len();
                        received_inputs.fetch_add(events.len(), Ordering::SeqCst);
                        let _ = ipc.send(&AppToRelayMsg::SessionFrame {
                            session_id,
                            kernel_revision: 2,
                            scene: Box::new(text_scene(&format!("live-clicked-{clicks}"))),
                            native_controls: Vec::new(),
                        });
                        done_bg.store(true, Ordering::SeqCst);
                        break;
                    }
                    Ok(Some(RelayToAppMsg::ReloadAssets { paths }))
                        if matches!(mode, LoopChildMode::Level1AssetReload) =>
                    {
                        reloaded_paths.lock().unwrap().push(paths);
                        if let Some(session_id) = active_session {
                            let _ = ipc.send(&AppToRelayMsg::SessionFrame {
                                session_id,
                                kernel_revision: 1,
                                scene: Box::new(text_scene("asset-v2-no-restart")),
                                native_controls: Vec::new(),
                            });
                        }
                        done_bg.store(true, Ordering::SeqCst);
                        break;
                    }
                    Ok(Some(RelayToAppMsg::Shutdown)) => {
                        done_bg.store(true, Ordering::SeqCst);
                        break;
                    }
                    Ok(Some(_)) | Ok(None) => {}
                    Err(_) => break,
                }
            }
            done_bg.store(true, Ordering::SeqCst);
        });

        Ok(Box::new(ThreadChild {
            done,
            handle: Some(handle),
        }))
    }
}

fn step_env(step: &CommandStep, key: &str) -> Result<String, String> {
    step.env
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.clone())
        .ok_or_else(|| format!("missing {key}"))
}

fn text_scene(label: &str) -> RenderScene {
    let mut scene = RenderScene::new();
    scene.draw_calls.push(DrawCall::Text {
        position: Point::new(16.0, 20.0),
        text: label.into(),
        color: Color::white(),
        font_size: 16.0,
    });
    scene
}

fn qr_dev_opts(root: &Path, once: bool, qr: bool, hotpatch: bool) -> DevCommandOptions {
    DevCommandOptions {
        target: DevTarget::Desktop,
        device: None,
        state_file: Some(root.join("state.json")),
        once,
        qr,
        host: Some("127.0.0.1".into()),
        port: 0,
        usb: qr,
        hotpatch,
        package: None,
        bin: None,
        example: Some("daypulse".into()),
        allow_wildcard_bind: false,
        transport: None,
        baud: None,
        display: None,
        watch: qr.then(|| root.to_path_buf()),
        devtools: false,
        devtools_port: 0,
    }
}

fn wait_for_live_uri(out_buf: &Arc<Mutex<Vec<u8>>>) -> PreviewUri {
    for _ in 0..100 {
        let text = String::from_utf8_lossy(&out_buf.lock().unwrap()).to_string();
        if let Some(line) = text.lines().find(|l| l.contains("ironside-dev://"))
            && let Some(idx) = line.find("ironside-dev://")
        {
            return PreviewUri::parse(line[idx..].trim()).expect("parse live relay URI");
        }
        std::thread::sleep(Duration::from_millis(15));
    }
    panic!("relay did not print ironside-dev:// URI while child was running");
}

#[derive(Clone)]
struct SharedVecWriter(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for SharedVecWriter {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[test]
fn qr_dev_loop_streams_non_empty_scene_and_routes_remote_input_while_child_runs() {
    let root =
        std::env::temp_dir().join(format!("ironside-dev-qr-live-loop-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();

    let out_buf = Arc::new(Mutex::new(Vec::<u8>::new()));
    let out_writer = SharedVecWriter(Arc::clone(&out_buf));
    let received_inputs = Arc::new(AtomicUsize::new(0));
    let inputs_bg = Arc::clone(&received_inputs);
    let root_bg = root.clone();

    let dev_thread = std::thread::spawn(move || {
        let mut out = out_writer;
        let mut err = Vec::new();
        let mut ctx = IoContext::new(false, &mut out, &mut err);
        let adapter = LiveLoopAdapter {
            mode: LoopChildMode::InputRoundtrip,
            spawn_count: Arc::new(AtomicUsize::new(0)),
            received_inputs: inputs_bg,
            reloaded_paths: Arc::new(Mutex::new(Vec::new())),
        };
        dev_app_with(
            &mut ctx,
            qr_dev_opts(&root_bg, false, true, false),
            &adapter,
            &root_bg,
        )
    });

    let parsed = wait_for_live_uri(&out_buf);
    let mut client = PreviewClient::connect(PreviewClientConfig {
        addr: format!("{}:{}", parsed.host, parsed.port),
        token: parsed.token,
        viewport: ViewportMetrics::default(),
        asset_cache_capacity: 16,
    })
    .expect("connect mobile preview client");

    let mut got_initial = false;
    for _ in 0..5 {
        match client.recv_next().expect("recv message from live relay") {
            PreviewHostMsg::Rebuilding { .. } => continue,
            PreviewHostMsg::Frame { scene, .. } => {
                assert!(!scene.draw_calls.is_empty());
                assert!(
                    scene.draw_calls.iter().any(
                        |dc| matches!(dc, DrawCall::Text { text, .. } if text == "live-initial")
                    )
                );
                got_initial = true;
                break;
            }
            other => panic!("unexpected preview message: {other:?}"),
        }
    }
    assert!(got_initial, "did not receive live initial frame");

    client
        .send_inputs(&[PreviewInputEvent::Pointer {
            pointer_id: 1,
            kind: PreviewPointerKind::Down,
            position: Point::new(40.0, 40.0),
        }])
        .expect("send remote pointer input");

    match client.recv_next().expect("recv post-input live frame") {
        PreviewHostMsg::Frame {
            kernel_revision,
            scene,
            ..
        } => {
            assert_eq!(kernel_revision, 2);
            assert!(
                scene.draw_calls.iter().any(
                    |dc| matches!(dc, DrawCall::Text { text, .. } if text == "live-clicked-1")
                )
            );
        }
        other => panic!("expected updated Frame after input, got {other:?}"),
    }

    assert_eq!(dev_thread.join().expect("dev loop finished"), EXIT_OK);
    assert_eq!(received_inputs.load(Ordering::SeqCst), 1);
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn qr_dev_loop_routes_external_asset_edit_to_level1_without_restarting_child() {
    let root =
        std::env::temp_dir().join(format!("ironside-dev-qr-l1-asset-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("assets")).unwrap();
    std::fs::write(
        root.join("assets/theme.tokens.json"),
        r##"{"accent_primary":"#22C55E"}"##,
    )
    .unwrap();

    let out_buf = Arc::new(Mutex::new(Vec::<u8>::new()));
    let out_writer = SharedVecWriter(Arc::clone(&out_buf));
    let spawn_count = Arc::new(AtomicUsize::new(0));
    let reloaded_paths = Arc::new(Mutex::new(Vec::<Vec<String>>::new()));
    let spawn_bg = Arc::clone(&spawn_count);
    let reloaded_bg = Arc::clone(&reloaded_paths);
    let root_bg = root.clone();

    let dev_thread = std::thread::spawn(move || {
        let mut out = out_writer;
        let mut err = Vec::new();
        let mut ctx = IoContext::new(false, &mut out, &mut err);
        let adapter = LiveLoopAdapter {
            mode: LoopChildMode::Level1AssetReload,
            spawn_count: spawn_bg,
            received_inputs: Arc::new(AtomicUsize::new(0)),
            reloaded_paths: reloaded_bg,
        };
        dev_app_with(
            &mut ctx,
            qr_dev_opts(&root_bg, false, true, false),
            &adapter,
            &root_bg,
        )
    });

    let parsed = wait_for_live_uri(&out_buf);
    let mut client = PreviewClient::connect(PreviewClientConfig {
        addr: format!("{}:{}", parsed.host, parsed.port),
        token: parsed.token,
        viewport: ViewportMetrics::default(),
        asset_cache_capacity: 16,
    })
    .expect("connect preview client");

    let mut got_v1 = false;
    for _ in 0..6 {
        if let PreviewHostMsg::Frame { scene, .. } = client.recv_next().expect("recv v1")
            && scene
                .draw_calls
                .iter()
                .any(|dc| matches!(dc, DrawCall::Text { text, .. } if text == "asset-v1"))
        {
            got_v1 = true;
            break;
        }
    }
    assert!(got_v1, "expected initial asset-v1 frame");

    std::thread::sleep(Duration::from_millis(30));
    std::fs::write(
        root.join("assets/theme.tokens.json"),
        r##"{"accent_primary":"#F97316"}"##,
    )
    .unwrap();

    let mut got_v2 = false;
    for _ in 0..6 {
        match client.recv_next().expect("recv asset reload frame") {
            PreviewHostMsg::Frame { scene, .. } => {
                if scene.draw_calls.iter().any(
                    |dc| matches!(dc, DrawCall::Text { text, .. } if text == "asset-v2-no-restart"),
                ) {
                    got_v2 = true;
                    break;
                }
            }
            PreviewHostMsg::Rebuilding { reason } => {
                panic!("Level 1 asset edit must NOT trigger rebuild/restart, got: {reason}");
            }
            other => panic!("unexpected preview msg: {other:?}"),
        }
    }
    assert!(got_v2, "expected asset-v2-no-restart frame");

    assert_eq!(dev_thread.join().expect("dev loop finished"), EXIT_OK);
    assert_eq!(spawn_count.load(Ordering::SeqCst), 1);
    let events = reloaded_paths.lock().unwrap();
    assert_eq!(events.len(), 1);
    assert!(events[0].iter().any(|p| p.contains("theme.tokens.json")));
    let output = String::from_utf8_lossy(&out_buf.lock().unwrap()).to_string();
    assert!(output.contains(HONEST_DEV_RELOAD_MODE));
    assert!(output.contains("1 Level 1 asset reload(s), 0 state-preserving restart(s)"));

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn dev_hides_and_rejects_withdrawn_hotpatch_flag_and_reports_honest_mode() {
    let mut cmd = CliArgs::command();
    let dev_help = cmd
        .find_subcommand_mut("dev")
        .expect("dev subcommand exists")
        .render_help()
        .to_string();
    assert!(!dev_help.contains("--hotpatch"));
    assert!(!dev_help.contains("<500ms"));
    assert!(!dev_help.contains("Level 2"));

    let root = std::env::temp_dir().join(format!("ironside-honest-dev-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let adapter = LiveLoopAdapter {
        mode: LoopChildMode::InputRoundtrip,
        spawn_count: Arc::new(AtomicUsize::new(0)),
        received_inputs: Arc::new(AtomicUsize::new(0)),
        reloaded_paths: Arc::new(Mutex::new(Vec::new())),
    };

    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut ctx = IoContext::new(true, &mut out, &mut err);
    let rc = dev_app_with(
        &mut ctx,
        qr_dev_opts(&root, true, false, true),
        &adapter,
        &root,
    );
    assert_eq!(rc, EXIT_USAGE_OR_CONTRACT);
    let fail_env: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(fail_env["ok"], false);
    assert_eq!(fail_env["error"]["code"], "hotpatch_withdrawn");
    assert!(
        fail_env["error"]["message"]
            .as_str()
            .unwrap()
            .contains("ADR-0053")
    );

    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut ctx = IoContext::new(true, &mut out, &mut err);
    let rc = dev_app_with(
        &mut ctx,
        qr_dev_opts(&root, true, false, false),
        &adapter,
        &root,
    );
    assert_eq!(rc, EXIT_OK);
    let ok_env: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(ok_env["data"]["hot_reload_mode"], HONEST_DEV_RELOAD_MODE);
    assert_eq!(ok_env["data"]["level1_asset_hot_reload"], true);
    assert_eq!(ok_env["data"]["action_log_state_preserving_restart"], true);
    let raw = String::from_utf8(out).unwrap();
    assert!(!raw.contains("level2-hotpatch"));
    assert!(!raw.contains("<500ms"));

    let _ = std::fs::remove_dir_all(&root);
}
