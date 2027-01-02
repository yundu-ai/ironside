use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::Duration;

use ironside_core::geometry::Point;
use ironside_core::scene::{DrawCall, RenderScene};
use ironside_core::style::Color;
use ironside_devtools::preview::{
    AppToRelayMsg, ENV_PREVIEW_IPC_ADDR, ENV_PREVIEW_IPC_SECRET, PreviewClient,
    PreviewClientConfig, PreviewHostMsg, PreviewInputEvent, PreviewIpcClient, PreviewPointerKind,
    PreviewUri, RelayToAppMsg, ViewportMetrics,
};
use ironside_protocol::cli::EXIT_OK;

use crate::cli::args::DevTarget;
use crate::cli::output::IoContext;

use super::super::adapter::{
    CommandStep, DoctorCheck, RunPlanOptions, RunningChildProcess, SystemToolchainAdapter,
    TargetDoctorReport, TargetToolchainAdapter,
};
use super::super::reload::{
    DevReloadSnapshot, clear_reload_snapshot, load_reload_snapshot, reset_reload_snapshot,
    save_reload_snapshot,
};
use super::super::{DevCommandOptions, dev_app_with, dev_app_with_control};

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

struct DelayedRestartAdapter {
    spawn_count: Arc<AtomicUsize>,
    connect_delay: Duration,
    received_inputs_on_gen2: Arc<AtomicUsize>,
}

impl TargetToolchainAdapter for DelayedRestartAdapter {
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
        let addr = step
            .env
            .iter()
            .find(|(k, _)| k == ENV_PREVIEW_IPC_ADDR)
            .map(|(_, v)| v.clone())
            .ok_or_else(|| "missing IRONSIDE_PREVIEW_IPC_ADDR".to_string())?;
        let secret = step
            .env
            .iter()
            .find(|(k, _)| k == ENV_PREVIEW_IPC_SECRET)
            .map(|(_, v)| v.clone())
            .ok_or_else(|| "missing IRONSIDE_PREVIEW_IPC_SECRET".to_string())?;
        let generation = self.spawn_count.fetch_add(1, Ordering::SeqCst) + 1;
        let delay = self.connect_delay;
        let inputs_gen2 = Arc::clone(&self.received_inputs_on_gen2);
        let done = Arc::new(AtomicBool::new(false));
        let done_bg = Arc::clone(&done);

        let handle = std::thread::spawn(move || {
            // Simulate cargo compilation delay so mobile client connects BEFORE child attaches.
            if !delay.is_zero() {
                std::thread::sleep(delay);
            }
            if done_bg.load(Ordering::SeqCst) {
                return;
            }
            let Ok(mut ipc) = PreviewIpcClient::connect(&addr, &secret) else {
                done_bg.store(true, Ordering::SeqCst);
                return;
            };
            // Track sessions locally just like `PreviewIpcBridge` does.
            let mut known_sessions = std::collections::BTreeSet::<u64>::new();
            while !done_bg.load(Ordering::SeqCst) {
                match ipc.recv_timeout(Duration::from_millis(25)) {
                    Ok(Some(RelayToAppMsg::SessionConnected { session_id, .. })) => {
                        known_sessions.insert(session_id);
                        let mut scene = RenderScene::new();
                        scene.draw_calls.push(DrawCall::Text {
                            position: Point::new(10.0, 12.0),
                            text: format!("child-gen-{generation}"),
                            color: Color::white(),
                            font_size: 16.0,
                        });
                        let _ = ipc.send(&AppToRelayMsg::SessionFrame {
                            session_id,
                            kernel_revision: generation as u64,
                            scene: Box::new(scene),
                            native_controls: Vec::new(),
                        });
                    }
                    Ok(Some(RelayToAppMsg::InputBatch { session_id, events })) => {
                        if !known_sessions.contains(&session_id) {
                            continue;
                        }
                        if generation >= 2 {
                            inputs_gen2.fetch_add(events.len(), Ordering::SeqCst);
                            let mut scene = RenderScene::new();
                            scene.draw_calls.push(DrawCall::Text {
                                position: Point::new(10.0, 12.0),
                                text: format!("child-gen-{generation}-clicked"),
                                color: Color::white(),
                                font_size: 16.0,
                            });
                            let _ = ipc.send(&AppToRelayMsg::SessionFrame {
                                session_id,
                                kernel_revision: 99,
                                scene: Box::new(scene),
                                native_controls: Vec::new(),
                            });
                            done_bg.store(true, Ordering::SeqCst);
                            break;
                        }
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

#[test]
fn qr_dev_loop_replays_sessions_for_delayed_child_and_across_watch_restart() {
    let root = std::env::temp_dir().join(format!(
        "ironside-dev-qr-replay-restart-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("src")).unwrap();
    std::fs::write(root.join("src/app.rs"), "pub fn v() -> u32 { 1 }\n").unwrap();

    let out_buf = Arc::new(Mutex::new(Vec::<u8>::new()));
    let out_writer = SharedVecWriter(Arc::clone(&out_buf));
    let spawn_count = Arc::new(AtomicUsize::new(0));
    let inputs_gen2 = Arc::new(AtomicUsize::new(0));
    let spawn_bg = Arc::clone(&spawn_count);
    let inputs_bg = Arc::clone(&inputs_gen2);
    let root_bg = root.clone();

    let dev_thread = std::thread::spawn(move || {
        let mut out = out_writer;
        let mut err = Vec::new();
        let mut ctx = IoContext::new(false, &mut out, &mut err);
        let adapter = DelayedRestartAdapter {
            spawn_count: spawn_bg,
            connect_delay: Duration::from_millis(180),
            received_inputs_on_gen2: inputs_bg,
        };
        dev_app_with(
            &mut ctx,
            DevCommandOptions {
                target: DevTarget::Desktop,
                device: None,
                state_file: Some(root_bg.join("state.json")),
                once: false,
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
                watch: Some(root_bg.clone()),
                devtools: false,
                devtools_port: 0,
            },
            &adapter,
            &root_bg,
        )
    });

    // 1. Parse live URI immediately and connect mobile client BEFORE delayed child attaches.
    let mut uri_str = None;
    for _ in 0..100 {
        let text = String::from_utf8_lossy(&out_buf.lock().unwrap()).to_string();
        if let Some(line) = text.lines().find(|l| l.contains("ironside-dev://"))
            && let Some(idx) = line.find("ironside-dev://")
        {
            uri_str = Some(line[idx..].trim().to_string());
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let parsed = PreviewUri::parse(&uri_str.expect("live URI printed")).expect("parse URI");
    let mut client = PreviewClient::connect(PreviewClientConfig {
        addr: format!("{}:{}", parsed.host, parsed.port),
        token: parsed.token,
        viewport: ViewportMetrics::default(),
        asset_cache_capacity: 16,
    })
    .expect("connect mobile client before child attaches");

    // Child #1 attaches after 180ms delay -> relay MUST replay SessionConnected so gen-1 arrives.
    let mut got_gen1 = false;
    for _ in 0..8 {
        match client.recv_next().expect("recv gen-1 message") {
            PreviewHostMsg::Rebuilding { .. } => continue,
            PreviewHostMsg::Frame { scene, .. } => {
                if scene
                    .draw_calls
                    .iter()
                    .any(|dc| matches!(dc, DrawCall::Text { text, .. } if text == "child-gen-1"))
                {
                    got_gen1 = true;
                    break;
                }
            }
            other => panic!("unexpected msg waiting for child-gen-1: {other:?}"),
        }
    }
    assert!(
        got_gen1,
        "delayed child #1 must receive replayed SessionConnected and emit child-gen-1"
    );

    // 2. Edit a Rust source file to trigger WorkspaceWatcher IncrementalRebuild restart while
    //    keeping the mobile TCP connection open.
    std::thread::sleep(Duration::from_millis(30));
    std::fs::write(root.join("src/app.rs"), "pub fn v() -> u32 { 2 }\n").unwrap();

    let mut saw_rebuilding = false;
    let mut rebuilding_reason = String::new();
    let mut got_gen2 = false;
    for _ in 0..12 {
        match client.recv_next().expect("recv post-restart message") {
            PreviewHostMsg::Rebuilding { reason } => {
                saw_rebuilding = true;
                rebuilding_reason = reason;
            }
            PreviewHostMsg::Frame { scene, .. } => {
                if scene
                    .draw_calls
                    .iter()
                    .any(|dc| matches!(dc, DrawCall::Text { text, .. } if text == "child-gen-2"))
                {
                    got_gen2 = true;
                    break;
                }
            }
            other => panic!("unexpected msg waiting for child-gen-2: {other:?}"),
        }
    }
    assert!(
        saw_rebuilding,
        "mobile client must receive Rebuilding notice"
    );
    assert!(
        rebuilding_reason.contains("Action-Log state-preserving restart")
            && !rebuilding_reason.contains("hotpatch")
            && !rebuilding_reason.contains("level-2"),
        "rebuilding notice must honestly describe incremental restart, got: {rebuilding_reason}"
    );
    assert!(
        got_gen2,
        "restarted child #2 must receive replayed SessionConnected and emit child-gen-2 without mobile reconnect"
    );

    // 3. Send remote pointer tap on the same persistent mobile TCP socket -> child #2 must process
    //    it (proving its session table was populated via replay) and return updated frame.
    client
        .send_inputs(&[PreviewInputEvent::Pointer {
            pointer_id: 1,
            kind: PreviewPointerKind::Down,
            position: Point::new(24.0, 24.0),
        }])
        .expect("send input to restarted child");

    let mut got_gen2_click = false;
    for _ in 0..6 {
        if let PreviewHostMsg::Frame { scene, .. } = client.recv_next().expect("recv gen-2 click")
            && scene.draw_calls.iter().any(
                |dc| matches!(dc, DrawCall::Text { text, .. } if text == "child-gen-2-clicked"),
            )
        {
            got_gen2_click = true;
            break;
        }
    }
    assert!(
        got_gen2_click,
        "restarted child #2 must process remote click and stream child-gen-2-clicked"
    );

    let exit_code = dev_thread.join().expect("dev loop exited cleanly");
    assert_eq!(exit_code, EXIT_OK);
    assert!(spawn_count.load(Ordering::SeqCst) >= 2);
    assert_eq!(inputs_gen2.load(Ordering::SeqCst), 1);

    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn dev_snapshot_cold_fallback_on_schema_mismatch_and_one_click_cold_reset() {
    let root = std::env::temp_dir().join(format!(
        "ironside-dev-cold-fallback-reset-{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).unwrap();
    let state_path = root.join("state.json");
    let adapter = DelayedRestartAdapter {
        spawn_count: Arc::new(AtomicUsize::new(0)),
        connect_delay: Duration::ZERO,
        received_inputs_on_gen2: Arc::new(AtomicUsize::new(0)),
    };
    let make_opts = || DevCommandOptions {
        target: DevTarget::Desktop,
        device: None,
        state_file: Some(state_path.clone()),
        once: true,
        qr: false,
        host: None,
        port: 0,
        usb: false,
        hotpatch: false,
        package: None,
        bin: None,
        example: Some("daypulse".into()),
        allow_wildcard_bind: false,
        transport: None,
        baud: None,
        display: None,
        watch: None,
        devtools: false,
        devtools_port: 0,
    };

    // 1. Incompatible Action-Log entry schema triggers diagnostic warning and safe cold fallback.
    std::fs::write(
        &state_path,
        r#"{"schema_version":1,"kernel_revision":9,"active_route":"archive","scroll_offset_y":40.0,"draft_text":"x","action_log_tail":[{"renamed_only":1}]}"#,
    )
    .unwrap();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut ctx = IoContext::new(true, &mut out, &mut err);
    let rc = dev_app_with(&mut ctx, make_opts(), &adapter, &root);
    assert_eq!(rc, EXIT_OK);
    let stderr_text = String::from_utf8(err).unwrap();
    assert!(stderr_text.contains("warning[dev_reload_cold_fallback]"));
    let env: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(env["data"]["cold_fallback"], true);
    assert_eq!(env["data"]["reload_revision"], 0);
    assert_eq!(env["data"]["reload_route"], "today");
    assert_eq!(
        load_reload_snapshot(&state_path).unwrap(),
        Some(DevReloadSnapshot::default())
    );

    // 2. Unsupported schema_version also cold-falls back cleanly without aborting startup.
    std::fs::write(&state_path, r#"{"schema_version":99,"kernel_revision":5,"active_route":"x","scroll_offset_y":0.0,"draft_text":"","action_log_tail":[]}"#).unwrap();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut ctx = IoContext::new(true, &mut out, &mut err);
    assert_eq!(
        dev_app_with(&mut ctx, make_opts(), &adapter, &root),
        EXIT_OK
    );
    assert!(
        String::from_utf8(err)
            .unwrap()
            .contains("schema_version: 99")
    );

    // 3. One-click cold reset clears persisted business Revision + route/scroll/draft cleanly.
    save_reload_snapshot(
        &state_path,
        &DevReloadSnapshot {
            schema_version: 1,
            kernel_revision: 17,
            active_route: "settings".into(),
            scroll_offset_y: 256.0,
            draft_text: "unsent draft".into(),
            action_log_tail: vec![
                serde_json::json!({ "action": "todo.add", "params": { "title": "a" } }),
            ],
        },
    )
    .unwrap();
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let mut ctx = IoContext::new(true, &mut out, &mut err);
    let rc = dev_app_with_control(&mut ctx, make_opts(), true, None, &adapter, &root);
    assert_eq!(rc, EXIT_OK);
    assert!(
        String::from_utf8(err)
            .unwrap()
            .contains("info[dev_reload_cold_reset]")
    );
    let env: serde_json::Value = serde_json::from_slice(&out).unwrap();
    assert_eq!(env["data"]["cold_reset"], true);
    assert_eq!(env["data"]["reload_revision"], 0);
    assert_eq!(env["data"]["reload_route"], "today");
    assert_eq!(
        reset_reload_snapshot(&state_path).unwrap(),
        DevReloadSnapshot::default()
    );
    clear_reload_snapshot(&state_path).unwrap();
    assert!(!state_path.exists());

    let _ = std::fs::remove_dir_all(&root);
}
