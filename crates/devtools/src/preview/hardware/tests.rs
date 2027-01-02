use std::net::TcpListener;
use std::thread;
use std::time::Duration;

use ironside_core::hardware::{
    DisplayTarget, HardwareButtonState, HardwareInputEvent, HardwareTouchPhase,
};
use ironside_render_embedded::pixel::TileRect;
use ironside_render_embedded::wire::{WireMessage, decode_cobs_packet, encode_cobs_packet};

use super::serial::{TcpHardwareTransport, lookup_usb_vendor, normalize_windows_com_path};
use super::{HardwarePreviewRelay, HardwarePreviewTransport, SimulatedHardwareBridge};

#[test]
fn simulated_esp32_st7789_full_and_dirty_tile_rle_live_preview_roundtrip() {
    let target = DisplayTarget::st7789_240x320();
    let bridge = SimulatedHardwareBridge::new("esp32s3", &target);
    let mut relay = HardwarePreviewRelay::new(bridge, "sim-esp32s3", target.clone());

    let negotiated = relay.handshake(Duration::from_secs(1)).expect("handshake");
    assert_eq!(negotiated, target);
    assert!(relay.status().connected);

    // Frame 1: solid navy background with a red card at (20, 30, 80, 40).
    let mut rgba = vec![0u8; 240 * 320 * 4];
    for px in rgba.chunks_exact_mut(4) {
        px.copy_from_slice(&[16, 24, 48, 255]);
    }
    for y in 30..70 {
        for x in 20..100 {
            let off = (y * 240 + x) * 4;
            rgba[off..off + 4].copy_from_slice(&[255, 0, 0, 255]);
        }
    }

    let seq1 = relay
        .push_rgba8_frame(&rgba, &[], 1, Duration::from_secs(1))
        .expect("frame 1");
    assert_eq!(seq1, 1);
    let st1 = relay.status();
    assert_eq!(st1.frames_sent, 1);
    assert_eq!(st1.frames_acked, 1);
    assert!(
        st1.bytes_saved_rle > 100_000,
        "solid UI background should achieve high RLE savings (saved={})",
        st1.bytes_saved_rle
    );
    assert_eq!(
        relay.transport().sink().pixel_at(40, 50),
        Some([255, 0, 0, 255])
    );

    // Rebuilding banner toggles cleanly without dropping the link.
    relay.set_rebuilding(true).expect("rebuilding on");
    assert!(relay.transport().sink().is_rebuilding());
    relay.set_rebuilding(false).expect("rebuilding off");
    assert!(!relay.transport().sink().is_rebuilding());

    // Frame 2: dirty-rect update only paints green inside (20, 30, 20, 20).
    let tiles_before = relay.status().tiles_sent;
    for y in 30..50 {
        for x in 20..40 {
            let off = (y * 240 + x) * 4;
            rgba[off..off + 4].copy_from_slice(&[0, 255, 0, 255]);
        }
    }
    let seq2 = relay
        .push_rgba8_frame(
            &rgba,
            &[TileRect::new(20, 30, 20, 20)],
            2,
            Duration::from_secs(1),
        )
        .expect("dirty frame 2");
    assert_eq!(seq2, 2);
    assert_eq!(relay.status().tiles_sent, tiles_before + 1);
    assert_eq!(
        relay.transport().sink().pixel_at(25, 35),
        Some([0, 255, 0, 255])
    );
    assert_eq!(
        relay.transport().sink().pixel_at(80, 50),
        Some([255, 0, 0, 255])
    );

    // Bidirectional hardware input roundtrip (button + rotary encoder + touch).
    relay
        .transport_mut()
        .inject_input(&HardwareInputEvent::Button {
            code: 1,
            label: None,
            state: HardwareButtonState::Pressed,
            timestamp_ms: 100,
        })
        .unwrap();
    relay
        .transport_mut()
        .inject_input(&HardwareInputEvent::RotaryEncoder {
            id: 0,
            delta: 2,
            pressed: false,
            timestamp_ms: 120,
        })
        .unwrap();
    relay
        .transport_mut()
        .inject_input(&HardwareInputEvent::Touch {
            contact_id: 0,
            x: 120,
            y: 160,
            phase: HardwareTouchPhase::Down,
            timestamp_ms: 140,
        })
        .unwrap();

    let events = relay.poll_inputs(Duration::from_millis(50)).unwrap();
    assert_eq!(events.len(), 3);
    assert!(matches!(
        events[1],
        HardwareInputEvent::RotaryEncoder { delta: 2, .. }
    ));
}

#[test]
fn simulated_esp32c3_ssd1306_monochrome_oled_roundtrip() {
    let target = DisplayTarget::ssd1306_128x64();
    let bridge = SimulatedHardwareBridge::new("esp32c3", &target);
    let mut relay = HardwarePreviewRelay::new(bridge, "sim-ssd1306", target);
    relay.handshake(Duration::from_secs(1)).unwrap();

    let mut rgba = vec![0u8; 128 * 64 * 4];
    for px in rgba.chunks_exact_mut(4) {
        px[3] = 255;
    }
    // Paint white horizontal bar on row 10.
    for x in 0..128 {
        let off = (10 * 128 + x) * 4;
        rgba[off..off + 4].copy_from_slice(&[255, 255, 255, 255]);
    }
    relay
        .push_rgba8_frame(
            &rgba,
            &[TileRect::new(0, 10, 128, 1)],
            1,
            Duration::from_secs(1),
        )
        .unwrap();
    assert_eq!(
        relay.transport().sink().pixel_at(64, 10),
        Some([255, 255, 255, 255])
    );
    assert_eq!(
        relay.transport().sink().pixel_at(64, 24),
        Some([0, 0, 0, 255])
    );
}

#[test]
fn tcp_hardware_transport_roundtrips_cobs_ping_pong_over_loopback() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();

    let server = thread::spawn(move || {
        let (stream, _) = listener.accept().unwrap();
        let mut peer = TcpHardwareTransport::from_stream(stream);
        let pkt = peer
            .recv_cobs_packet(Duration::from_secs(2))
            .unwrap()
            .expect("ping packet");
        let mut raw = [0u8; 128];
        let WireMessage::Ping { nonce } = decode_cobs_packet(&pkt, &mut raw).unwrap() else {
            panic!("expected Ping");
        };
        let mut out_raw = [0u8; 128];
        let mut out_cobs = [0u8; 160];
        let n =
            encode_cobs_packet(&WireMessage::Pong { nonce }, &mut out_raw, &mut out_cobs).unwrap();
        peer.send_cobs_packet(&out_cobs[..n]).unwrap();
    });

    let tcp = TcpHardwareTransport::connect(&addr.to_string(), Duration::from_secs(2)).unwrap();
    let mut relay = HardwarePreviewRelay::new(tcp, "tcp-esp32", DisplayTarget::st7789_240x320());
    let rtt = relay.ping(0xDEAD_BEEF, Duration::from_secs(2)).unwrap();
    assert!(rtt < 2_000_000);
    server.join().unwrap();
}

#[test]
fn usb_vendor_registry_and_windows_com_normalization_match_specs() {
    assert_eq!(lookup_usb_vendor(0x303A), Some("Espressif"));
    assert_eq!(lookup_usb_vendor(0x10C4), Some("Silicon Labs"));
    assert_eq!(lookup_usb_vendor(0x1A86), Some("WCH"));
    assert_eq!(lookup_usb_vendor(0x0403), Some("FTDI"));
    assert_eq!(lookup_usb_vendor(0xFFFF), None);

    assert_eq!(normalize_windows_com_path("COM12"), r"\\.\COM12");
    assert_eq!(normalize_windows_com_path(r"\\.\COM3"), r"\\.\COM3");
}
