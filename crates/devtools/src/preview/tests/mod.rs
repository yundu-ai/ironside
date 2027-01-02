//! End-to-end loopback TCP tests for ADR-0042 Remote `RenderScene` preview.

mod handshake;

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ironside_core::component::{BuildContext, Component, WidgetNode};
use ironside_core::geometry::{Insets, Point, Rect};
use ironside_core::native_control::{
    KeyboardKind, NativeControlDescriptor, NativeControlEvent, NativeControlKind,
    NativeControlSnapshot, ReturnKeyKind,
};
use ironside_core::scene::{Color, DrawCall, ImageId, RenderScene};
use ironside_core::semantic::{VectorColor, VectorGraphicData, VectorPrimitive};
use ironside_core::style::{Style, TextModifiers};
use ironside_core::types::WidgetId;

use super::client::coalesce_input_events;
use super::*;
use crate::harness::TestHarness;
use crate::inspector::{InspectorRpcState, handle_inspector_jsonrpc};

fn wait_for_clients(server: &PreviewServer, expected: usize) {
    for _ in 0..80 {
        if server.connected_client_count() >= expected {
            return;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    panic!(
        "timed out waiting for {expected} preview client(s), got {}",
        server.connected_client_count()
    );
}

#[test]
fn handshake_rejects_bad_token_and_delivers_real_harness_render_scene() {
    let mut server = PreviewServer::start(PreviewServerConfig::default()).expect("start server");
    let uri = server.connection_uri();
    assert_eq!(uri.token.len(), 32);
    assert_eq!(PreviewUri::parse(&uri.to_uri_string()).unwrap(), uri);

    let addr = server.local_addr().to_string();

    // Unauthorized token must be rejected cleanly.
    let bad = PreviewClient::connect(PreviewClientConfig {
        addr: addr.clone(),
        token: "00000000000000000000000000000000".to_string(),
        viewport: ViewportMetrics::default(),
        asset_cache_capacity: 16,
    });
    assert!(bad.is_err(), "expected invalid token to be rejected");

    // Valid token connects and receives a real RenderScene produced by TestHarness + Runtime.
    let mut client = PreviewClient::connect(PreviewClientConfig {
        addr,
        token: server.token().to_string(),
        viewport: ViewportMetrics::default(),
        asset_cache_capacity: 16,
    })
    .expect("connect with valid token");
    wait_for_clients(&server, 1);

    struct MobilePreviewRoot;
    impl Component for MobilePreviewRoot {
        fn build(&self, _ctx: &mut BuildContext) -> WidgetNode {
            WidgetNode::container(vec![WidgetNode::text("Hello Mobile Preview 中文")]).with_style(
                Style::new()
                    .width(393.0)
                    .height(120.0)
                    .padding(Insets::all(16.0)),
            )
        }
    }

    let harness = TestHarness::mount(MobilePreviewRoot);
    let expected_scene = harness.scene();
    assert!(!expected_scene.draw_calls.is_empty());

    let (seq, delivered) = server.broadcast_frame(7, &expected_scene, &[]);
    assert_eq!(seq, 1);
    assert_eq!(delivered, 1);

    let _ = client.recv_next().expect("receive frame");
    let frame = client.take_latest_frame().expect("coalesced frame");
    assert_eq!(frame.frame_seq, 1);
    assert_eq!(frame.kernel_revision, 7);
    assert_eq!(frame.scene, expected_scene);

    server.stop();
}

#[test]
fn multi_client_broadcast_coalesces_1_slot_and_deduplicates_assets() {
    let mut server = PreviewServer::start(PreviewServerConfig::default()).expect("start server");
    let addr = server.local_addr().to_string();
    let token = server.token().to_string();

    // Register a static bitmap asset.
    server.register_image(ImageId::new(99), 2, 2, &[255u8; 16]);

    let mut c1 = PreviewClient::connect(PreviewClientConfig {
        addr: addr.clone(),
        token: token.clone(),
        viewport: ViewportMetrics::default(),
        asset_cache_capacity: 32,
    })
    .expect("connect client 1");
    let mut c2 = PreviewClient::connect(PreviewClientConfig {
        addr,
        token,
        viewport: ViewportMetrics {
            platform: "ipados".to_string(),
            logical_width: 820.0,
            logical_height: 1180.0,
            ..ViewportMetrics::default()
        },
        asset_cache_capacity: 32,
    })
    .expect("connect client 2");
    wait_for_clients(&server, 2);

    let mut scene = RenderScene::new();
    scene.add_draw_call(DrawCall::Image {
        rect: Rect::new(0.0, 0.0, 48.0, 48.0),
        image_id: ImageId::new(99),
        alt_text: Some("logo".to_string()),
    });
    scene.add_draw_call(DrawCall::VectorGraphic {
        rect: Rect::new(56.0, 0.0, 24.0, 24.0),
        data: Arc::new(VectorGraphicData {
            title: "spark".to_string(),
            description: None,
            view_box: [0.0, 0.0, 24.0, 24.0],
            primitives: vec![VectorPrimitive::Circle {
                cx: 12.0,
                cy: 12.0,
                r: 6.0,
                fill: Some(VectorColor::Fixed(Color::rgb(255, 200, 0))),
                stroke: None,
                stroke_width: None,
                stroke_linecap: None,
                stroke_linejoin: None,
                label: None,
            }],
        }),
        current_color: Color::rgb(255, 255, 255),
    });

    // Push 1st frame: client 1 fetches missing image + vector graphic once, and wire frame
    // strips inline vector primitives before hydration.
    let (_, delivered) = server.broadcast_frame(1, &scene, &[]);
    assert_eq!(delivered, 2);

    let wire_msg = c1.recv_next().expect("c1 frame 1");
    if let PreviewHostMsg::Frame {
        scene: wire_scene,
        vector_refs,
        ..
    } = &wire_msg
    {
        assert_eq!(vector_refs.len(), 1);
        if let DrawCall::VectorGraphic { data, .. } = &wire_scene.draw_calls[1] {
            assert!(
                data.primitives.is_empty(),
                "wire frame must strip inline VectorGraphic primitives"
            );
        } else {
            panic!("expected stripped VectorGraphic draw call");
        }
    }
    // Receive both AssetData replies from host so cached vector hydrates the pending frame.
    let _ = c1.recv_next().expect("c1 asset 1");
    let _ = c1.recv_next().expect("c1 asset 2");
    let f1 = c1.take_latest_frame().expect("c1 has frame 1");
    assert_eq!(f1.required_assets.len(), 2);
    assert_eq!(f1.scene, scene, "hydrated scene must equal original scene");
    assert_eq!(c1.asset_fetch_count(), 2);
    assert_eq!(c1.asset_cache().len(), 2);

    // Push 10 more frames reusing the same assets: client 1 drains to 1-slot latest frame
    // and performs zero additional asset fetches.
    for rev in 2..=11 {
        let (_, d) = server.broadcast_frame(rev, &scene, &[]);
        assert_eq!(d, 2);
    }
    let latest = c1
        .drain_latest_frame()
        .expect("drain c1")
        .expect("latest coalesced frame");
    assert_eq!(latest.frame_seq, 11);
    assert_eq!(latest.kernel_revision, 11);
    assert_eq!(latest.scene, scene);
    assert_eq!(c1.asset_fetch_count(), 2);

    // Out-of-order older frame must be dropped.
    c1.apply_host_msg(&PreviewHostMsg::Frame {
        frame_seq: 5,
        kernel_revision: 5,
        scene: Box::new(scene.clone()),
        native_controls: vec![],
        required_assets: vec![],
        vector_refs: vec![],
    })
    .expect("apply stale frame");
    assert!(c1.take_latest_frame().is_none());

    // Client 2 also independently coalesces to frame 11.
    let latest_c2 = c2
        .drain_latest_frame()
        .expect("drain c2")
        .expect("c2 latest frame");
    assert_eq!(latest_c2.frame_seq, 11);

    server.stop();
}

#[test]
fn viewport_input_coalescing_native_control_guard_and_rebuilding_continuity() {
    let mut server = PreviewServer::start(PreviewServerConfig::default()).expect("start server");
    let mut client = PreviewClient::connect(PreviewClientConfig {
        addr: server.local_addr().to_string(),
        token: server.token().to_string(),
        viewport: ViewportMetrics::default(),
        asset_cache_capacity: 16,
    })
    .expect("connect client");
    wait_for_clients(&server, 1);

    // 1. Viewport update propagates to host.
    let dark_vp = ViewportMetrics {
        logical_width: 430.0,
        logical_height: 932.0,
        dark_mode: true,
        font_scale: 1.25,
        reduce_motion: true,
        ..ViewportMetrics::default()
    };
    client
        .send_viewport(dark_vp.clone())
        .expect("send viewport");

    // 2. High-frequency input coalescing collapses consecutive Move, Scroll, KeyboardHeight.
    let raw_inputs = vec![
        PreviewInputEvent::Pointer {
            pointer_id: 1,
            kind: PreviewPointerKind::Move,
            position: Point::new(10.0, 20.0),
        },
        PreviewInputEvent::Pointer {
            pointer_id: 1,
            kind: PreviewPointerKind::Move,
            position: Point::new(30.0, 40.0),
        },
        PreviewInputEvent::Scroll {
            position: Point::new(30.0, 40.0),
            delta_x: 0.0,
            delta_y: -12.0,
        },
        PreviewInputEvent::Scroll {
            position: Point::new(30.0, 40.0),
            delta_x: 0.0,
            delta_y: -18.0,
        },
        PreviewInputEvent::KeyboardHeight { height: 100.0 },
        PreviewInputEvent::KeyboardHeight { height: 336.0 },
        PreviewInputEvent::ImeCommit {
            text: "你好".to_string(),
        },
        PreviewInputEvent::NativeControl {
            event: ironside_core::native_control::NativeControlEventEnvelope::new(
                NativeControlEvent::TextChanged {
                    widget_id: WidgetId(42),
                    value: "draft".to_string(),
                    revision: 5,
                },
                7,
                3,
            ),
        },
    ];
    let coalesced = coalesce_input_events(&raw_inputs);
    assert_eq!(coalesced.len(), 5);
    assert_eq!(
        coalesced[1],
        PreviewInputEvent::Scroll {
            position: Point::new(30.0, 40.0),
            delta_x: 0.0,
            delta_y: -30.0,
        }
    );
    assert_eq!(
        coalesced[2],
        PreviewInputEvent::KeyboardHeight { height: 336.0 }
    );
    let sent_count = client.send_inputs(&raw_inputs).expect("send inputs");
    assert_eq!(sent_count, 5);

    // Wait briefly and verify host received ViewportChanged + coalesced InputBatch.
    let mut saw_viewport = false;
    let mut saw_inputs = false;
    for _ in 0..40 {
        for ev in server.drain_events() {
            match ev {
                PreviewClientEvent::ViewportChanged { viewport, .. } if viewport == dark_vp => {
                    saw_viewport = true;
                }
                PreviewClientEvent::InputBatch { events, .. } if events.len() == 5 => {
                    saw_inputs = true;
                }
                _ => {}
            }
        }
        if saw_viewport && saw_inputs {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(saw_viewport && saw_inputs);

    // 3. NativeControl sync_revision echo suppression prevents cursor jumps during local edit,
    // while allowing higher-revision remote Action overwrites.
    client.sync_guard_mut().record_local_edit(42, 5);
    let mut scene = RenderScene::new();
    scene.add_styled_text(
        Point::new(0.0, 0.0),
        "form",
        Color::rgb(0, 0, 0),
        14.0,
        TextModifiers::NONE,
    );
    let stale_control = NativeControlSnapshot::from_rect(
        42,
        Rect::new(16.0, 64.0, 280.0, 44.0),
        NativeControlDescriptor::new(NativeControlKind::TextInput {
            value: "stale".to_string(),
            placeholder: "title".to_string(),
            keyboard: KeyboardKind::Default,
            return_key: ReturnKeyKind::Done,
            disabled: false,
        })
        .with_corner_radius(10.0)
        .with_sync_revision(5),
    );
    server.broadcast_frame(5, &scene, &[stale_control]);
    let _ = client.recv_next().expect("recv frame with stale control");
    let f_stale = client.take_latest_frame().expect("stale frame");
    assert!(
        f_stale.native_controls.is_empty(),
        "stale echo should be suppressed during active local edit"
    );

    let remote_control = NativeControlSnapshot::from_rect(
        42,
        Rect::new(16.0, 64.0, 280.0, 44.0),
        NativeControlDescriptor::new(NativeControlKind::TextInput {
            value: "agent-updated".to_string(),
            placeholder: "title".to_string(),
            keyboard: KeyboardKind::Default,
            return_key: ReturnKeyKind::Done,
            disabled: false,
        })
        .with_corner_radius(10.0)
        .with_sync_revision(6),
    );
    server.broadcast_frame(6, &scene, std::slice::from_ref(&remote_control));
    let _ = client.recv_next().expect("recv frame with remote control");
    let f_remote = client.take_latest_frame().expect("remote frame");
    assert_eq!(f_remote.native_controls, vec![remote_control]);

    // 4. Rebuilding notification keeps TCP alive and clears cleanly on next frame.
    assert_eq!(server.broadcast_rebuilding("recompiling daypulse"), 1);
    let _ = client.recv_next().expect("recv rebuilding");
    assert_eq!(client.rebuilding_reason(), Some("recompiling daypulse"));

    server.broadcast_frame(7, &scene, &[]);
    let _ = client.recv_next().expect("recv post-rebuild frame");
    assert_eq!(client.rebuilding_reason(), None);

    server.stop();
}

#[test]
fn client_debug_events_flow_into_inspector_and_mcp() {
    let shared_trace = Arc::new(Mutex::new(VecDeque::new()));
    let mut server = PreviewServer::start_with_trace_sink(
        PreviewServerConfig::default(),
        Arc::clone(&shared_trace),
    )
    .expect("start server");
    let mut client = PreviewClient::connect(PreviewClientConfig {
        addr: server.local_addr().to_string(),
        token: server.token().to_string(),
        viewport: ViewportMetrics::default(),
        asset_cache_capacity: 16,
    })
    .expect("connect client");
    wait_for_clients(&server, 1);

    client
        .send_debug_events(vec![PreviewClientDebugEvent {
            timestamp_micros: 123_456,
            frame_seq: 9,
            gpu_frame_us: 64,
            dropped_frames: 0,
            rtt_us: 1_800,
            message: "iphone-17-pro-metal-pass".to_string(),
        }])
        .expect("send debug events");

    for _ in 0..40 {
        if !server.inspector_records().is_empty() {
            break;
        }
        std::thread::sleep(Duration::from_millis(10));
    }
    let records = server.inspector_records();
    assert_eq!(records.len(), 1);
    assert_eq!(records[0].target, "preview.client.frame");

    // Verify records are directly queryable via Inspector JSON-RPC / MCP surface.
    let rpc_state = InspectorRpcState::new(records, None);
    let resp_str = handle_inspector_jsonrpc(
        &rpc_state,
        r#"{"jsonrpc":"2.0","id":1,"method":"resources/read","params":{"uri":"ironside://debug/events"}}"#,
    )
    .to_string();
    assert!(
        resp_str.contains("preview.client.frame") && resp_str.contains("iphone-17-pro-metal-pass"),
        "expected client debug event in Inspector MCP response, got: {resp_str}"
    );

    server.stop();
}
