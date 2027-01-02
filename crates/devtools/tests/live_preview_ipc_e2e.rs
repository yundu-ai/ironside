//! End-to-end loopback integration test for Ticket 03 & Ticket 04:
//! - Long-lived `PreviewServer` + `PreviewIpcHost` + stable `DebugModeGuard`
//! - Child app reconnection across simulated rebuild while mobile TCP stays connected
//! - Stable `LocalAttachSession` querying both remote client `DebugEvent`s and forwarded
//!   Agent Kernel MCP semantic methods (`observe` / `invoke`).

use std::time::Duration;

use ironside_core::geometry::Point;
use ironside_core::scene::{Color, RenderScene};
use ironside_core::style::TextModifiers;
use ironside_devtools::attach::{DebugModeConfig, DebugModeGuard, LocalAttachSession};
use ironside_devtools::preview::{
    AppToRelayMsg, PreviewClient, PreviewClientConfig, PreviewClientDebugEvent, PreviewClientEvent,
    PreviewInputEvent, PreviewIpcClient, PreviewIpcHost, PreviewPointerKind, PreviewServer,
    PreviewServerConfig, RelayToAppMsg, ViewportMetrics,
};
use serde_json::json;

#[test]
fn persistent_relay_ipc_and_discovery_survive_child_rebuild_and_forward_kernel_mcp() {
    let dir = std::env::temp_dir().join(format!("ironside-t03-ipc-{}", std::process::id()));
    let mut ipc = PreviewIpcHost::start().expect("start preview ipc host");

    let mut dbg_cfg = DebugModeConfig::new("live-preview-e2e");
    dbg_cfg.discovery_dir = Some(dir.clone());
    dbg_cfg.pretty_stderr = false;
    dbg_cfg.kernel_forwarder = Some(ipc.kernel_rpc_forwarder(Duration::from_secs(2)));
    let guard = DebugModeGuard::start(dbg_cfg).expect("start stable debug guard");

    let mut server =
        PreviewServer::start_with_trace_sink(PreviewServerConfig::default(), guard.live_buffer())
            .expect("start preview server");

    // 1. Mobile client connects to the long-lived PreviewServer.
    let mut mobile = PreviewClient::connect(PreviewClientConfig {
        addr: server.local_addr().to_string(),
        token: server.token().to_string(),
        viewport: ViewportMetrics::default(),
        asset_cache_capacity: 16,
    })
    .expect("connect mobile client");

    // 2. First child business process attaches over loopback TCP IPC.
    let mut child1 = PreviewIpcClient::connect(&ipc.local_addr().to_string(), ipc.secret())
        .expect("connect child1 ipc");
    for _ in 0..40 {
        if ipc.has_active_app() && server.connected_client_count() == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(ipc.has_active_app());

    // Forward mobile Connected event to child1 and have child1 publish frame #1.
    for ev in server.drain_events() {
        if let PreviewClientEvent::Connected {
            session_id,
            viewport,
        } = ev
        {
            ipc.send_to_app(&RelayToAppMsg::SessionConnected {
                session_id,
                viewport,
            })
            .expect("send connected to child1");
        }
    }
    let msg = child1
        .recv_timeout(Duration::from_secs(1))
        .expect("recv child1")
        .expect("connected msg");
    let session_id = match msg {
        RelayToAppMsg::SessionConnected { session_id, .. } => session_id,
        other => panic!("unexpected ipc msg: {other:?}"),
    };

    let mut scene_v1 = RenderScene::new();
    scene_v1.add_styled_text(
        Point::new(16.0, 24.0),
        "Build V1",
        Color::rgb(255, 255, 255),
        16.0,
        TextModifiers::NONE,
    );
    child1
        .send(&AppToRelayMsg::SessionFrame {
            session_id,
            kernel_revision: 1,
            scene: Box::new(scene_v1),
            native_controls: vec![],
        })
        .expect("child1 send frame");

    for _ in 0..40 {
        let inbound = ipc.drain_inbound();
        if let Some(AppToRelayMsg::SessionFrame {
            session_id,
            kernel_revision,
            scene,
            native_controls,
        }) = inbound.into_iter().next()
        {
            server
                .send_frame_to_session(session_id, kernel_revision, &scene, &native_controls)
                .expect("deliver frame v1");
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = mobile.recv_next().expect("mobile recv v1");
    let f1 = mobile.take_latest_frame().expect("mobile frame v1");
    assert_eq!(f1.kernel_revision, 1);

    // 3. Mobile sends input + debug event; Inspector & forwarded Agent Kernel MCP both work on
    // the SAME stable LocalAttachSession endpoint!
    mobile
        .send_inputs(&[PreviewInputEvent::Pointer {
            pointer_id: 1,
            kind: PreviewPointerKind::Down,
            position: Point::new(50.0, 50.0),
        }])
        .expect("send mobile input");
    mobile
        .send_debug_events(vec![PreviewClientDebugEvent {
            timestamp_micros: 42_000,
            frame_seq: f1.frame_seq,
            gpu_frame_us: 61,
            dropped_frames: 0,
            rtt_us: 900,
            message: "mobile-metal-61us".to_string(),
        }])
        .expect("send mobile debug event");

    // Spawn a helper thread on child1 to answer one forwarded Agent Kernel `observe` RPC.
    let child1_handle = std::thread::spawn(move || {
        if let Ok(Some(RelayToAppMsg::KernelRpcRequest {
            request_id,
            request_json,
        })) = child1.recv_timeout(Duration::from_secs(2))
        {
            assert!(request_json.contains("\"observe\""));
            let resp = json!({
                "jsonrpc": "2.0",
                "id": 1,
                "result": { "revision": 1, "nodes": [{ "key": "root/v1" }] }
            });
            let _ = child1.send(&AppToRelayMsg::KernelRpcResponse {
                request_id,
                response_json: resp.to_string(),
            });
        }
        // Drop child1 to simulate incremental rebuild exit!
    });

    let mut attach = LocalAttachSession::connect(guard.endpoint()).expect("attach stable endpoint");
    let obs = attach
        .query("observe", json!({}))
        .expect("forwarded observe RPC");
    assert_eq!(obs["revision"], 1);
    assert_eq!(obs["nodes"][0]["key"], "root/v1");

    let dbg_events = attach
        .query("resources/read", json!({"uri": "ironside://debug/events"}))
        .expect("read live debug events");
    assert!(dbg_events.to_string().contains("mobile-metal-61us"));

    child1_handle.join().expect("child1 exited");

    // 4. Simulate rebuild: broadcast Rebuilding while mobile TCP stays connected, then connect child2.
    assert_eq!(server.broadcast_rebuilding("recompiling after edit"), 1);
    let _ = mobile.recv_next().expect("mobile recv rebuilding");
    assert_eq!(mobile.rebuilding_reason(), Some("recompiling after edit"));
    assert_eq!(server.connected_client_count(), 1);

    let mut child2 = PreviewIpcClient::connect(&ipc.local_addr().to_string(), ipc.secret())
        .expect("connect child2 ipc after rebuild");
    let mut scene_v2 = RenderScene::new();
    scene_v2.add_styled_text(
        Point::new(16.0, 24.0),
        "Build V2 Restored",
        Color::rgb(255, 255, 255),
        16.0,
        TextModifiers::NONE,
    );
    child2
        .send(&AppToRelayMsg::SessionFrame {
            session_id,
            kernel_revision: 2,
            scene: Box::new(scene_v2),
            native_controls: vec![],
        })
        .expect("child2 send frame");

    for _ in 0..40 {
        let inbound = ipc.drain_inbound();
        if let Some(AppToRelayMsg::SessionFrame {
            session_id,
            kernel_revision,
            scene,
            native_controls,
        }) = inbound.into_iter().next()
        {
            server
                .send_frame_to_session(session_id, kernel_revision, &scene, &native_controls)
                .expect("deliver frame v2");
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let _ = mobile.recv_next().expect("mobile recv v2");
    let f2 = mobile.take_latest_frame().expect("mobile frame v2");
    assert_eq!(f2.kernel_revision, 2);
    assert_eq!(mobile.rebuilding_reason(), None);

    server.stop();
    ipc.stop();
    drop(guard);
    let _ = std::fs::remove_dir_all(&dir);
}
