use super::*;

#[test]
fn display_target_presets_and_byte_sizes_are_exact() {
    let st = DisplayTarget::st7789_240x320();
    assert!(st.validate().is_ok());
    assert_eq!(st.pixel_format, PixelFormat::Rgb565Be);
    assert_eq!(st.full_frame_bytes(), 240 * 320 * 2);

    let oled = DisplayTarget::ssd1306_128x64();
    assert!(oled.validate().is_ok());
    assert_eq!(oled.pixel_format, PixelFormat::Mono1VerticalPage);
    assert_eq!(oled.full_frame_bytes(), 128 * 8);

    assert_eq!(PixelFormat::Gray8.tile_byte_len(10, 5), 50);
    assert_eq!(PixelFormat::Mono1Msb.tile_byte_len(9, 4), 2 * 4);
}

#[test]
fn display_target_cli_parsing_accepts_presets_and_custom_dimensions() {
    assert_eq!(
        DisplayTarget::parse_cli("st7789").unwrap(),
        DisplayTarget::st7789_240x320()
    );
    assert_eq!(
        DisplayTarget::parse_cli("ssd1306").unwrap(),
        DisplayTarget::ssd1306_128x64()
    );
    let custom = DisplayTarget::parse_cli("160x80:rgb565le").unwrap();
    assert_eq!(custom.width, 160);
    assert_eq!(custom.height, 80);
    assert_eq!(custom.pixel_format, PixelFormat::Rgb565Le);
    assert!(DisplayTarget::parse_cli("0x64:rgb565").is_err());
    assert!(DisplayTarget::parse_cli("128x64:unknown").is_err());
}

#[test]
fn hardware_input_and_device_dtos_roundtrip_json() {
    let events = vec![
        HardwareInputEvent::Button {
            code: 1,
            label: Some("ok".into()),
            state: HardwareButtonState::Pressed,
            timestamp_ms: 42,
        },
        HardwareInputEvent::RotaryEncoder {
            id: 0,
            delta: -3,
            pressed: true,
            timestamp_ms: 55,
        },
        HardwareInputEvent::Touch {
            contact_id: 0,
            x: 120,
            y: 160,
            phase: HardwareTouchPhase::Down,
            timestamp_ms: 60,
        },
        HardwareInputEvent::Gpio {
            pin: 9,
            high: false,
            timestamp_ms: 70,
        },
        HardwareInputEvent::Sensor {
            channel: "battery_mv".into(),
            value: HardwareSensorValue::Int(4120),
            timestamp_ms: 80,
        },
    ];

    let json = serde_json::to_string(&events).unwrap();
    let decoded: Vec<HardwareInputEvent> = serde_json::from_str(&json).unwrap();
    assert_eq!(decoded, events);

    let desc = HardwareDeviceDescriptor {
        id: "esp32s3-usb0".into(),
        name: "ESP32-S3 USB-JTAG".into(),
        transport: HardwareTransportKind::Serial,
        endpoint: "/dev/cu.usbmodem1101".into(),
        chip_family: Some("esp32s3".into()),
        usb_vid: Some(0x303A),
        usb_pid: Some(0x1001),
        usb_vendor: Some("Espressif".into()),
        display: DisplayTarget::st7789_240x320(),
        protocol_version: 1,
        supported_modes: vec![
            HardwareBridgeMode::DirtyTileStream,
            HardwareBridgeMode::SceneBinary,
        ],
        config_source: "probe".into(),
    };
    let desc_rt: HardwareDeviceDescriptor =
        serde_json::from_str(&serde_json::to_string(&desc).unwrap()).unwrap();
    assert_eq!(desc_rt, desc);
}
