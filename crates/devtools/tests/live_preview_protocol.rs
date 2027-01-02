//! Integration tests for Ticket 01: Live Preview protocol hardening, strict bind policy,
//! 128-bit token entropy, heartbeat/idle eviction, and live DebugModeGuard integration.

use std::time::Duration;

use ironside_core::geometry::Rect;
use ironside_core::native_control::{
    KeyboardKind, NativeControlDescriptor, NativeControlKind, NativeControlSnapshot, ReturnKeyKind,
};
use ironside_core::style::Color;
use ironside_devtools::attach::{DebugModeConfig, DebugModeGuard, LocalAttachSession};
use ironside_devtools::preview::{
    PreviewClient, PreviewClientConfig, PreviewClientDebugEvent, PreviewServer,
    PreviewServerConfig, ViewportMetrics, validate_session_token,
};

#[test]
fn strict_bind_policy_and_token_entropy_validation() {
    // Wildcard bind rejected by default.
    let err = PreviewServer::start(PreviewServerConfig {
        bind_addr: "0.0.0.0:0".to_string(),
        advertise_host: "127.0.0.1".to_string(),
        ..PreviewServerConfig::default()
    });
    assert!(err.is_err(), "wildcard bind must fail unless opted in");

    // USB-only mode rejects non-loopback addresses.
    let err = PreviewServer::start(PreviewServerConfig {
        bind_addr: "0.0.0.0:0".to_string(),
        advertise_host: "127.0.0.1".to_string(),
        usb_only: true,
        allow_wildcard_bind: true,
        ..PreviewServerConfig::default()
    });
    assert!(err.is_err(), "usb_only must reject non-loopback bind addr");

    // Weak tokens rejected.
    assert!(validate_session_token("").is_err());
    assert!(validate_session_token("short-token").is_err());
    assert!(validate_session_token("00000000000000000000000000000000").is_err());

    let err = PreviewServer::start(PreviewServerConfig {
        token: Some("too-short".to_string()),
        ..PreviewServerConfig::default()
    });
    assert!(err.is_err(), "short token must be rejected at server start");
}

#[test]
fn unified_native_control_snapshot_roundtrips_losslessly() {
    let snap = NativeControlSnapshot {
        id: 77,
        x: 12.0,
        y: 34.0,
        width: 220.0,
        height: 44.0,
        clip_x: 0.0,
        clip_y: 20.0,
        clip_width: 393.0,
        clip_height: 700.0,
        visible: true,
        occluded: false,
        descriptor: NativeControlDescriptor::new(NativeControlKind::TextInput {
            value: "hello".to_string(),
            placeholder: "enter".to_string(),
            keyboard: KeyboardKind::Email,
            return_key: ReturnKeyKind::Send,
            disabled: false,
        })
        .with_corner_radius(12.0)
        .with_accent_color(Color::rgb(37, 99, 235))
        .with_dark_mode(true)
        .with_sync_revision(9),
    };
    let json = serde_json::to_string(&snap).expect("serialize snapshot");
    let decoded: NativeControlSnapshot = serde_json::from_str(&json).expect("deserialize snapshot");
    assert_eq!(decoded, snap);
    assert_eq!(decoded.rect(), Rect::new(12.0, 34.0, 220.0, 44.0));
    assert_eq!(decoded.clip_rect(), Rect::new(0.0, 20.0, 393.0, 700.0));
    assert_eq!(decoded.sync_revision(), 9);
}

#[test]
fn heartbeat_evicts_half_open_idle_client() {
    let mut server = PreviewServer::start(PreviewServerConfig {
        heartbeat_interval: Duration::from_millis(80),
        idle_timeout: Duration::from_millis(260),
        ..PreviewServerConfig::default()
    })
    .expect("start server");

    let _idle_client = PreviewClient::connect(PreviewClientConfig {
        addr: server.local_addr().to_string(),
        token: server.token().to_string(),
        viewport: ViewportMetrics::default(),
        asset_cache_capacity: 16,
    })
    .expect("connect idle client");

    // Wait for client registration.
    for _ in 0..40 {
        if server.connected_client_count() == 1 {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(server.connected_client_count(), 1);

    // Without reading/answering heartbeats, idle_timeout evicts the connection.
    for _ in 0..80 {
        if server.connected_client_count() == 0 {
            break;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    assert_eq!(
        server.connected_client_count(),
        0,
        "idle half-open client should be evicted"
    );
    server.stop();
}

#[test]
fn client_debug_events_stream_directly_into_live_debug_mode_guard() {
    let dir = std::env::temp_dir().join(format!("ironside-t01-debug-{}", std::process::id()));
    let mut cfg = DebugModeConfig::new("preview-t01");
    cfg.discovery_dir = Some(dir.clone());
    cfg.pretty_stderr = false;

    let guard = DebugModeGuard::start(cfg).expect("start debug mode guard");
    let mut server =
        PreviewServer::start_with_trace_sink(PreviewServerConfig::default(), guard.live_buffer())
            .expect("start preview server with live debug buffer");

    let mut client = PreviewClient::connect(PreviewClientConfig {
        addr: server.local_addr().to_string(),
        token: server.token().to_string(),
        viewport: ViewportMetrics::default(),
        asset_cache_capacity: 16,
    })
    .expect("connect preview client");

    client
        .send_debug_events(vec![PreviewClientDebugEvent {
            timestamp_micros: 999_001,
            frame_seq: 42,
            gpu_frame_us: 78,
            dropped_frames: 0,
            rtt_us: 1_200,
            message: "live-guard-metal-frame".to_string(),
        }])
        .expect("send debug event");

    for _ in 0..40 {
        if guard
            .snapshot_records()
            .iter()
            .any(|r| r.detail.contains("live-guard-metal-frame"))
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }

    let mut session = LocalAttachSession::connect(guard.endpoint()).expect("attach live guard");
    let resp = session
        .query(
            "resources/read",
            serde_json::json!({"uri": "ironside://debug/events"}),
        )
        .expect("query live debug events");
    assert!(
        resp.to_string().contains("live-guard-metal-frame"),
        "expected remote client debug event in live Inspector endpoint, got: {resp}"
    );

    server.stop();
    drop(guard);
    let _ = std::fs::remove_dir_all(&dir);
}
