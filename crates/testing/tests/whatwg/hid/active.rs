//! Active conformance tests exercising shipped Ironside production hardware APIs
//! (`ironside_core::hardware`) for HID-aligned input events and device descriptors.

use ironside_core::hardware::{
    DisplayTarget, HardwareBridgeMode, HardwareBridgeStatus, HardwareButtonState,
    HardwareDeviceDescriptor, HardwareInputEvent, HardwareSensorValue, HardwareTouchPhase,
    HardwareTransportKind,
};
use serde_json::Value;

#[test]
fn hid_button_event_states_and_json_contract() {
    let states = [
        (HardwareButtonState::Pressed, "pressed"),
        (HardwareButtonState::Released, "released"),
        (HardwareButtonState::Repeat, "repeat"),
        (HardwareButtonState::LongPress, "long_press"),
    ];

    for (idx, (state, expected_str)) in states.into_iter().enumerate() {
        let event = HardwareInputEvent::Button {
            code: if idx == 3 { u16::MAX } else { idx as u16 },
            label: if idx % 2 == 0 {
                Some(format!("btn-{idx}"))
            } else {
                None
            },
            state,
            timestamp_ms: if idx == 3 { u32::MAX } else { idx as u32 * 10 },
        };

        let value: Value = serde_json::to_value(&event).unwrap();
        assert_eq!(value["kind"], "button");
        assert_eq!(value["state"], expected_str);
        if idx % 2 == 1 {
            assert!(
                value.get("label").is_none(),
                "None label must be omitted via skip_serializing_if"
            );
        }

        let decoded: HardwareInputEvent = serde_json::from_value(value).unwrap();
        assert_eq!(decoded, event);
    }

    // `timestamp_ms` defaults to 0 when omitted on the wire.
    let minimal = r#"{"kind":"button","code":0,"state":"pressed"}"#;
    let decoded: HardwareInputEvent = serde_json::from_str(minimal).unwrap();
    assert_eq!(
        decoded,
        HardwareInputEvent::Button {
            code: 0,
            label: None,
            state: HardwareButtonState::Pressed,
            timestamp_ms: 0,
        }
    );
}

#[test]
fn hid_rotary_encoder_and_touch_phase_boundary_vectors() {
    // Rotary encoder covers full signed i16 detent range and 0..=255 channel IDs.
    let encoder_cases = [
        (0_u8, i16::MIN, false, 0_u32),
        (1, -1, true, 15),
        (2, 0, false, 30),
        (3, 1, true, 45),
        (u8::MAX, i16::MAX, true, u32::MAX),
    ];
    for (id, delta, pressed, timestamp_ms) in encoder_cases {
        let ev = HardwareInputEvent::RotaryEncoder {
            id,
            delta,
            pressed,
            timestamp_ms,
        };
        let value = serde_json::to_value(&ev).unwrap();
        assert_eq!(value["kind"], "rotary_encoder");
        let rt: HardwareInputEvent = serde_json::from_value(value).unwrap();
        assert_eq!(rt, ev);
    }

    // Omitted `pressed` and `timestamp_ms` default to `false` and `0`.
    let minimal_encoder = r#"{"kind":"rotary_encoder","id":0,"delta":-4}"#;
    let decoded: HardwareInputEvent = serde_json::from_str(minimal_encoder).unwrap();
    assert_eq!(
        decoded,
        HardwareInputEvent::RotaryEncoder {
            id: 0,
            delta: -4,
            pressed: false,
            timestamp_ms: 0,
        }
    );

    // Touch phases cover all 4 lifecycle transitions and coordinate extremes.
    let touch_cases = [
        (0_u8, 0_u16, 0_u16, HardwareTouchPhase::Down, "down"),
        (1, 120, 160, HardwareTouchPhase::Move, "move"),
        (2, 239, 319, HardwareTouchPhase::Up, "up"),
        (
            u8::MAX,
            u16::MAX,
            u16::MAX,
            HardwareTouchPhase::Cancel,
            "cancel",
        ),
    ];
    for (contact_id, x, y, phase, expected_phase) in touch_cases {
        let ev = HardwareInputEvent::Touch {
            contact_id,
            x,
            y,
            phase,
            timestamp_ms: 100,
        };
        let value = serde_json::to_value(&ev).unwrap();
        assert_eq!(value["kind"], "touch");
        assert_eq!(value["phase"], expected_phase);
        let rt: HardwareInputEvent = serde_json::from_value(value).unwrap();
        assert_eq!(rt, ev);
    }
}

#[test]
fn hid_gpio_and_sensor_telemetry_event_roundtrip() {
    let gpio_events = [
        HardwareInputEvent::Gpio {
            pin: 0,
            high: false,
            timestamp_ms: 0,
        },
        HardwareInputEvent::Gpio {
            pin: u16::MAX,
            high: true,
            timestamp_ms: 999,
        },
    ];
    for ev in gpio_events {
        let json = serde_json::to_string(&ev).unwrap();
        let rt: HardwareInputEvent = serde_json::from_str(&json).unwrap();
        assert_eq!(rt, ev);
    }

    let sensor_cases = [
        ("lid_closed", HardwareSensorValue::Bool(true), "bool"),
        ("accel_x_mg", HardwareSensorValue::Int(i64::MIN), "int"),
        ("encoder_abs", HardwareSensorValue::Int(i64::MAX), "int"),
        ("temp_c", HardwareSensorValue::Float(24.75), "float"),
        (
            "hid_usage_label",
            HardwareSensorValue::Text("dial-knob".into()),
            "text",
        ),
    ];
    for (channel, value, expected_tag) in sensor_cases {
        let ev = HardwareInputEvent::Sensor {
            channel: channel.into(),
            value,
            timestamp_ms: 512,
        };
        let json = serde_json::to_value(&ev).unwrap();
        assert_eq!(json["kind"], "sensor");
        assert_eq!(json["value"]["type"], expected_tag);
        let rt: HardwareInputEvent = serde_json::from_value(json).unwrap();
        assert_eq!(rt, ev);
    }

    // Unknown event kind tag must be rejected during deserialization.
    let invalid = r#"{"kind":"raw_hid_report","data":[1,2,3]}"#;
    assert!(serde_json::from_str::<HardwareInputEvent>(invalid).is_err());
}

#[test]
fn hid_device_descriptor_usb_vid_pid_and_bridge_status_contract() {
    let desc = HardwareDeviceDescriptor {
        id: "hid-dial-01".into(),
        name: "ESP32-S3 Rotary HID Panel".into(),
        transport: HardwareTransportKind::Serial,
        endpoint: "/dev/cu.usbmodem4001".into(),
        chip_family: Some("esp32s3".into()),
        usb_vid: Some(0x303A),
        usb_pid: Some(0x4001),
        usb_vendor: Some("Espressif Systems".into()),
        display: DisplayTarget::st7789_240x240(),
        protocol_version: 1,
        supported_modes: vec![HardwareBridgeMode::DirtyTileStream],
        config_source: "probe".into(),
    };
    desc.display.validate().unwrap();
    let json = serde_json::to_string(&desc).unwrap();
    let rt: HardwareDeviceDescriptor = serde_json::from_str(&json).unwrap();
    assert_eq!(rt, desc);

    // Status tracks live telemetry and rejects unknown fields.
    let status = HardwareBridgeStatus {
        connected: true,
        device_id: desc.id,
        display: desc.display,
        active_mode: HardwareBridgeMode::DirtyTileStream,
        frames_sent: 120,
        frames_acked: 119,
        tiles_sent: 240,
        bytes_sent: 48_000,
        bytes_saved_rle: 18_500,
        last_rtt_us: 3_200,
        rebuilding: false,
    };
    let status_json = serde_json::to_string(&status).unwrap();
    let status_rt: HardwareBridgeStatus = serde_json::from_str(&status_json).unwrap();
    assert_eq!(status_rt, status);

    let bad_status = status_json.replacen('}', r#","extra_field":1}"#, 1);
    assert!(serde_json::from_str::<HardwareBridgeStatus>(&bad_status).is_err());
}
