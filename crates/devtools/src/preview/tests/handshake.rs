//! Fail-Loud capability negotiation and experimental platform gate tests for Live Preview
//! handshakes (ADR-0042 / ADR-0053).

use std::net::TcpStream;
use std::time::Duration;

use ironside_core::geometry::Point;
use ironside_core::scene::{Color, RenderScene};
use ironside_core::style::TextModifiers;
use serde_json::json;

use super::super::*;

fn raw_hello_and_read_reply(
    addr: &str,
    payload: &serde_json::Value,
) -> (TcpStream, PreviewHostMsg) {
    let mut stream = TcpStream::connect(addr).expect("connect raw tcp stream");
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let raw_bytes = serde_json::to_vec(payload).expect("serialize raw hello");
    let mut frame = Vec::with_capacity(8 + raw_bytes.len());
    frame.extend_from_slice(&PREVIEW_FRAME_MAGIC);
    frame.push(PREVIEW_PROTOCOL_VERSION);
    frame.push(PreviewEncoding::Json.to_byte());
    frame.extend_from_slice(&(raw_bytes.len() as u32).to_be_bytes());
    frame.extend_from_slice(&raw_bytes);
    use std::io::Write;
    stream.write_all(&frame).expect("write raw hello frame");
    stream.flush().expect("flush raw hello frame");

    let (reply, _) = read_frame::<_, PreviewHostMsg>(&mut stream).expect("read handshake reply");
    (stream, reply)
}

#[test]
fn legacy_hello_missing_capability_field_is_rejected_loudly_and_receives_zero_frames() {
    let mut server = PreviewServer::start(PreviewServerConfig::default()).expect("start server");
    let addr = server.local_addr().to_string();

    // Simulate a legacy or unpatched client omitting `supports_remote_scene` and `capabilities`.
    let legacy_hello = json!({
        "kind": "hello",
        "protocol_version": PREVIEW_PROTOCOL_VERSION,
        "supported_encodings": ["json"],
        "token": server.token(),
        "viewport": ViewportMetrics::default(),
    });
    let (mut stream, reply) = raw_hello_and_read_reply(&addr, &legacy_hello);
    match reply {
        PreviewHostMsg::Error { code, message } => {
            assert_eq!(code, PreviewErrorCode::RendererCapabilityMissing);
            assert!(
                message.contains("supports_remote_scene") && message.contains("preview-client"),
                "expected actionable Fail-Loud diagnostic, got: {message}"
            );
        }
        other => panic!("expected RendererCapabilityMissing error, got {other:?}"),
    }

    // Broadcast a scene immediately: rejected socket must stay disconnected and receive ZERO frames.
    let mut scene = RenderScene::new();
    scene.add_styled_text(
        Point::new(8.0, 8.0),
        "must-not-stream",
        Color::white(),
        14.0,
        TextModifiers::NONE,
    );
    let (_, delivered) = server.broadcast_frame(1, &scene, &[]);
    assert_eq!(delivered, 0);
    assert_eq!(server.connected_client_count(), 0);
    assert_eq!(server.rejected_handshake_count(), 1);
    assert!(
        server.drain_events().is_empty(),
        "rejected client must never emit Connected event"
    );

    let follow_up = read_frame::<_, PreviewHostMsg>(&mut stream);
    assert!(
        follow_up.is_err(),
        "server must close connection immediately after Error reply, got: {follow_up:?}"
    );

    server.stop();
}

#[test]
fn unsupported_client_capabilities_rejected_with_user_facing_diagnostic() {
    let mut server = PreviewServer::start(PreviewServerConfig::default()).expect("start server");

    let err = PreviewClient::connect_with_capabilities(
        PreviewClientConfig {
            addr: server.local_addr().to_string(),
            token: server.token().to_string(),
            viewport: ViewportMetrics::default(),
            asset_cache_capacity: 16,
        },
        PreviewClientCapabilities::unsupported(),
    )
    .err()
    .expect("client without remote_scene_renderer must be rejected");

    assert_eq!(
        err.code(),
        Some(PreviewErrorCode::RendererCapabilityMissing)
    );
    let banner = err.user_facing_message();
    assert!(
        banner.contains("renderer_capability_missing") && banner.contains("preview-client"),
        "banner must be clear for UI display, got: {banner}"
    );
    assert_eq!(server.connected_client_count(), 0);
    assert_eq!(server.rejected_handshake_count(), 1);
    assert_eq!(
        server.last_rejection().map(|(c, _)| c),
        Some(PreviewErrorCode::RendererCapabilityMissing)
    );

    server.stop();
}

#[test]
fn experimental_android_and_harmonyos_clients_gated_until_explicit_server_opt_in() {
    let mut gated_server =
        PreviewServer::start(PreviewServerConfig::default()).expect("start default server");
    assert!(!gated_server.allow_experimental_platforms());

    for platform in ["android", "harmonyos", "ohos"] {
        let err = PreviewClient::connect_with_capabilities(
            PreviewClientConfig {
                addr: gated_server.local_addr().to_string(),
                token: gated_server.token().to_string(),
                viewport: ViewportMetrics {
                    platform: platform.to_string(),
                    ..ViewportMetrics::default()
                },
                asset_cache_capacity: 16,
            },
            PreviewClientCapabilities::remote_scene_enabled().with_experimental_opt_in(true),
        )
        .err()
        .unwrap_or_else(|| panic!("expected `{platform}` to be rejected on default server"));

        assert_eq!(
            err.code(),
            Some(PreviewErrorCode::ExperimentalPlatformDisabled)
        );
        let banner = err.user_facing_message();
        assert!(
            banner.contains("experimental_platform_disabled") && banner.contains(platform),
            "expected platform-specific gate message, got: {banner}"
        );
    }
    assert_eq!(gated_server.connected_client_count(), 0);
    assert_eq!(gated_server.rejected_handshake_count(), 3);
    assert_eq!(
        gated_server.broadcast_frame(1, &RenderScene::new(), &[]).1,
        0
    );
    gated_server.stop();

    // Even when experimental platforms are opted in on the server, missing renderer capability
    // MUST still be rejected loudly.
    let mut exp_server = PreviewServer::start(PreviewServerConfig {
        allow_experimental_platforms: true,
        ..PreviewServerConfig::default()
    })
    .expect("start experimental server");

    let no_renderer = PreviewClient::connect_with_capabilities(
        PreviewClientConfig {
            addr: exp_server.local_addr().to_string(),
            token: exp_server.token().to_string(),
            viewport: ViewportMetrics {
                platform: "android".to_string(),
                ..ViewportMetrics::default()
            },
            asset_cache_capacity: 16,
        },
        PreviewClientCapabilities::unsupported(),
    )
    .err()
    .expect("android without renderer must still fail");
    assert_eq!(
        no_renderer.code(),
        Some(PreviewErrorCode::RendererCapabilityMissing)
    );

    // Opted-in server + real remote_scene_renderer capability succeeds and receives frames.
    let mut ok_android = PreviewClient::connect_with_capabilities(
        PreviewClientConfig {
            addr: exp_server.local_addr().to_string(),
            token: exp_server.token().to_string(),
            viewport: ViewportMetrics {
                platform: "android".to_string(),
                ..ViewportMetrics::default()
            },
            asset_cache_capacity: 16,
        },
        PreviewClientCapabilities::remote_scene_enabled().with_experimental_opt_in(true),
    )
    .expect("experimental android with renderer connects when server opts in");
    super::wait_for_clients(&exp_server, 1);

    let (_, delivered) = exp_server.broadcast_frame(3, &RenderScene::new(), &[]);
    assert_eq!(delivered, 1);
    assert!(matches!(
        ok_android.recv_next().expect("recv android frame"),
        PreviewHostMsg::Frame {
            kernel_revision: 3,
            ..
        }
    ));

    exp_server.stop();
}

#[test]
fn flat_supports_remote_scene_json_hello_from_native_shells_is_accepted() {
    let mut server = PreviewServer::start(PreviewServerConfig::default()).expect("start server");
    let addr = server.local_addr().to_string();

    // Native Swift/Kotlin/ArkTS shells may send only the flat boolean without nested `capabilities`.
    let flat_hello = json!({
        "kind": "hello",
        "protocol_version": PREVIEW_PROTOCOL_VERSION,
        "supported_encodings": ["json"],
        "token": server.token(),
        "viewport": ViewportMetrics::default(),
        "supports_remote_scene": true,
    });
    let (_stream, reply) = raw_hello_and_read_reply(&addr, &flat_hello);
    assert!(
        matches!(reply, PreviewHostMsg::HelloAck { session_id: 1, .. }),
        "expected HelloAck for flat supports_remote_scene=true, got {reply:?}"
    );
    super::wait_for_clients(&server, 1);
    server.stop();
}
