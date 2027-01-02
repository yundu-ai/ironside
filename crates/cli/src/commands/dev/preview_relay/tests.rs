//! Fail-Loud handshake enforcement and experimental platform gating tests for `PreviewRelayHandle`
//! (ADR-0042 / ADR-0053).

use std::time::Duration;

use ironside_core::geometry::Point;
use ironside_core::scene::{Color, DrawCall, RenderScene};
use ironside_devtools::preview::{
    AppToRelayMsg, ENV_PREVIEW_IPC_ADDR, ENV_PREVIEW_IPC_SECRET, PreviewClient,
    PreviewClientCapabilities, PreviewClientConfig, PreviewErrorCode, PreviewHostMsg,
    PreviewIpcClient, PreviewUri, RelayToAppMsg, ViewportMetrics,
};

use super::{PreviewRelayConfig, PreviewRelayHandle};

fn connect_child_ipc(relay: &PreviewRelayHandle) -> PreviewIpcClient {
    let env = relay.child_ipc_env();
    let addr = env
        .iter()
        .find(|(k, _)| k == ENV_PREVIEW_IPC_ADDR)
        .map(|(_, v)| v.as_str())
        .expect("ipc addr");
    let secret = env
        .iter()
        .find(|(k, _)| k == ENV_PREVIEW_IPC_SECRET)
        .map(|(_, v)| v.as_str())
        .expect("ipc secret");
    PreviewIpcClient::connect(addr, secret).expect("connect child ipc")
}

#[test]
fn relay_rejects_clients_without_renderer_and_gates_android_harmonyos_before_ipc_forwarding() {
    let mut relay = PreviewRelayHandle::start_with_policy(
        PreviewRelayConfig {
            host: Some("127.0.0.1".into()),
            port: 0,
            usb: true,
            allow_wildcard_bind: false,
            token: Some("relay-fail-loud-token-1234567890ab".into()),
            discovery_dir: None,
            app_name: None,
        },
        false,
    )
    .expect("start default-gated relay");
    let uri = PreviewUri::parse(&relay.uri_string()).expect("parse uri");
    let addr = format!("{}:{}", uri.host, uri.port);
    let mut child = connect_child_ipc(&relay);

    // 1. iOS client built without real preview-client seam -> RendererCapabilityMissing.
    let err_no_renderer = PreviewClient::connect_with_capabilities(
        PreviewClientConfig {
            addr: addr.clone(),
            token: uri.token.clone(),
            viewport: ViewportMetrics::default(),
            asset_cache_capacity: 16,
        },
        PreviewClientCapabilities::unsupported(),
    )
    .err()
    .expect("client without remote renderer must be rejected");
    assert_eq!(
        err_no_renderer.code(),
        Some(PreviewErrorCode::RendererCapabilityMissing)
    );

    // 2. Android & HarmonyOS clients gated on default relay -> ExperimentalPlatformDisabled.
    for platform in ["android", "harmonyos"] {
        let err = PreviewClient::connect_with_capabilities(
            PreviewClientConfig {
                addr: addr.clone(),
                token: uri.token.clone(),
                viewport: ViewportMetrics {
                    platform: platform.into(),
                    ..ViewportMetrics::default()
                },
                asset_cache_capacity: 16,
            },
            PreviewClientCapabilities::remote_scene_enabled().with_experimental_opt_in(true),
        )
        .err()
        .expect("experimental platform must be rejected by default");
        assert_eq!(
            err.code(),
            Some(PreviewErrorCode::ExperimentalPlatformDisabled)
        );
    }

    // Pump relay and verify ZERO SessionConnected messages ever reached the child IPC app
    // and ZERO RenderScene frames were delivered.
    assert!(!relay.allow_experimental_platforms());
    assert_eq!(relay.pump_once(), 0);
    assert_eq!(relay.connected_client_count(), 0);
    assert_eq!(relay.rejected_handshake_count(), 3);
    assert_eq!(
        relay.last_rejection().map(|(c, _)| c),
        Some(PreviewErrorCode::ExperimentalPlatformDisabled)
    );
    assert!(
        child
            .recv_timeout(Duration::from_millis(60))
            .expect("poll child ipc")
            .is_none(),
        "rejected clients must never generate RelayToAppMsg::SessionConnected"
    );
    assert_eq!(relay.publish_frame(1, &RenderScene::new(), &[]).1, 0);

    relay.stop();
}

#[test]
fn relay_experimental_policy_permits_capable_android_client_while_rejecting_stub_android() {
    let mut relay = PreviewRelayHandle::start_with_policy(
        PreviewRelayConfig {
            host: Some("127.0.0.1".into()),
            port: 0,
            usb: true,
            allow_wildcard_bind: false,
            token: Some("relay-exp-policy-token-1234567890ab".into()),
            discovery_dir: None,
            app_name: None,
        },
        true,
    )
    .expect("start experimental relay");
    let uri = PreviewUri::parse(&relay.uri_string()).expect("parse uri");
    let addr = format!("{}:{}", uri.host, uri.port);
    let mut child = connect_child_ipc(&relay);

    // Stub Android client without real renderer STILL rejected even with experimental policy on.
    let err_stub = PreviewClient::connect_with_capabilities(
        PreviewClientConfig {
            addr: addr.clone(),
            token: uri.token.clone(),
            viewport: ViewportMetrics {
                platform: "android".into(),
                ..ViewportMetrics::default()
            },
            asset_cache_capacity: 16,
        },
        PreviewClientCapabilities::unsupported(),
    )
    .err()
    .expect("stub android client must fail loudly");
    assert_eq!(
        err_stub.code(),
        Some(PreviewErrorCode::RendererCapabilityMissing)
    );

    // Capable Android client connects and receives frame via child IPC.
    let mut android = PreviewClient::connect_with_capabilities(
        PreviewClientConfig {
            addr,
            token: uri.token,
            viewport: ViewportMetrics {
                platform: "android".into(),
                logical_width: 412.0,
                logical_height: 915.0,
                ..ViewportMetrics::default()
            },
            asset_cache_capacity: 16,
        },
        PreviewClientCapabilities::remote_scene_enabled().with_experimental_opt_in(true),
    )
    .expect("capable android client connects under experimental policy");

    let mut session_id = None;
    for _ in 0..40 {
        relay.pump_once();
        if let Ok(Some(RelayToAppMsg::SessionConnected {
            session_id: sid, ..
        })) = child.recv_timeout(Duration::from_millis(20))
        {
            session_id = Some(sid);
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let sid = session_id.expect("child received SessionConnected for capable android client");

    let mut scene = RenderScene::new();
    scene.draw_calls.push(DrawCall::Text {
        position: Point::new(8.0, 8.0),
        text: "android-exp-ok".into(),
        color: Color::white(),
        font_size: 16.0,
    });
    child
        .send(&AppToRelayMsg::SessionFrame {
            session_id: sid,
            kernel_revision: 5,
            scene: Box::new(scene),
            native_controls: Vec::new(),
        })
        .expect("send frame to relay");
    for _ in 0..20 {
        if relay.pump_once() > 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    match android.recv_next().expect("android recv frame") {
        PreviewHostMsg::Frame {
            kernel_revision: 5,
            scene,
            ..
        } => {
            assert!(
                scene.draw_calls.iter().any(
                    |dc| matches!(dc, DrawCall::Text { text, .. } if text == "android-exp-ok")
                )
            );
        }
        other => panic!("expected Frame rev 5, got {other:?}"),
    }

    relay.stop();
}
