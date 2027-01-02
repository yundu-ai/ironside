//! Active conformance tests against shipped Ironside serial hardware APIs
//! (`ironside_core::hardware` and `ironside_devtools::preview::hardware::serial`).

use ironside_core::hardware::{
    DisplayRotation, DisplayTarget, HardwareBridgeMode, HardwareBridgeStatus,
    HardwareDeviceDescriptor, HardwareTransportKind, PixelFormat,
};
use ironside_devtools::preview::hardware::serial::{
    DEFAULT_HARDWARE_BAUD, DEFAULT_SERIAL_BUFFER_SIZE, KNOWN_USB_VENDORS, SerialDataBits,
    SerialFlowControl, SerialOptions, SerialParity, SerialStopBits, lookup_usb_vendor,
};
use serde_json::Value;

#[test]
fn serial_transport_kind_and_descriptor_serde_contract() {
    let transports = [
        (HardwareTransportKind::Serial, "serial", "\"serial\""),
        (HardwareTransportKind::Tcp, "tcp", "\"tcp\""),
        (HardwareTransportKind::Simulated, "sim", "\"simulated\""),
    ];
    for (kind, expected_str, expected_json) in transports {
        assert_eq!(kind.as_str(), expected_str);
        let json = serde_json::to_string(&kind).unwrap();
        assert_eq!(json, expected_json);
        let rt: HardwareTransportKind = serde_json::from_str(&json).unwrap();
        assert_eq!(rt, kind);
    }

    let full_desc = HardwareDeviceDescriptor {
        id: "esp32s3-tty0".into(),
        name: "ESP32-S3 USB-JTAG".into(),
        transport: HardwareTransportKind::Serial,
        endpoint: "/dev/cu.usbmodem1101".into(),
        chip_family: Some("esp32s3".into()),
        usb_vid: Some(0x303A),
        usb_pid: Some(0x1001),
        usb_vendor: Some("Espressif Systems".into()),
        display: DisplayTarget::st7789_240x320(),
        protocol_version: 1,
        supported_modes: vec![
            HardwareBridgeMode::DirtyTileStream,
            HardwareBridgeMode::SceneBinary,
        ],
        config_source: "probe".into(),
    };
    let full_rt: HardwareDeviceDescriptor =
        serde_json::from_str(&serde_json::to_string(&full_desc).unwrap()).unwrap();
    assert_eq!(full_rt, full_desc);

    // Optional USB/chip fields must be omitted when None.
    let minimal_desc = HardwareDeviceDescriptor {
        chip_family: None,
        usb_vid: None,
        usb_pid: None,
        usb_vendor: None,
        ..full_desc
    };
    let value: Value = serde_json::to_value(&minimal_desc).unwrap();
    assert!(value.get("chip_family").is_none());
    assert!(value.get("usb_vid").is_none());
    assert!(value.get("usb_pid").is_none());
    assert!(value.get("usb_vendor").is_none());

    // `HardwareDeviceDescriptor` enforces `#[serde(deny_unknown_fields)]`.
    let mut bad = value;
    bad.as_object_mut()
        .unwrap()
        .insert("baud_rate".into(), Value::from(115_200));
    assert!(serde_json::from_value::<HardwareDeviceDescriptor>(bad).is_err());
}

#[test]
fn serial_display_target_validation_and_wire_codec_boundaries() {
    // Built-in presets and Default all satisfy validation and exact frame sizing.
    assert_eq!(DisplayTarget::default(), DisplayTarget::st7789_240x320());
    let presets = [
        (DisplayTarget::st7789_240x320(), 240 * 320 * 2),
        (DisplayTarget::st7789_240x240(), 240 * 240 * 2),
        (DisplayTarget::ili9341_320x240(), 320 * 240 * 2),
        (DisplayTarget::ssd1306_128x64(), 128 * 8),
    ];
    for (target, expected_bytes) in presets {
        target.validate().unwrap();
        assert_eq!(target.full_frame_bytes(), expected_bytes);
    }

    // Validation boundary rejections: zero dims, > 4096 dims, max_tile_bytes < 64, refresh_hz == 0.
    let invalid_targets = [
        DisplayTarget {
            width: 0,
            ..DisplayTarget::st7789_240x320()
        },
        DisplayTarget {
            height: 0,
            ..DisplayTarget::st7789_240x320()
        },
        DisplayTarget {
            width: 4097,
            ..DisplayTarget::st7789_240x320()
        },
        DisplayTarget {
            height: 4097,
            ..DisplayTarget::st7789_240x320()
        },
        DisplayTarget {
            max_tile_bytes: 63,
            ..DisplayTarget::st7789_240x320()
        },
        DisplayTarget {
            refresh_hz: 0,
            ..DisplayTarget::st7789_240x320()
        },
    ];
    for target in invalid_targets {
        assert!(target.validate().is_err(), "expected invalid: {target:?}");
    }

    // Minimum legal boundary passes validation.
    let min_valid = DisplayTarget {
        width: 1,
        height: 1,
        pixel_format: PixelFormat::Gray8,
        rotation: DisplayRotation::Deg270,
        max_tile_bytes: 64,
        supports_partial_flush: false,
        supports_rle: false,
        refresh_hz: 1,
    };
    min_valid.validate().unwrap();
    assert_eq!(min_valid.full_frame_bytes(), 1);

    // Exhaustive wire-byte roundtrip for PixelFormat (1..=5) and DisplayRotation (0..=3).
    for byte in 0..=u8::MAX {
        match PixelFormat::from_wire_byte(byte) {
            Some(fmt) => assert_eq!(fmt.to_wire_byte(), byte),
            None => assert!(!(1..=5).contains(&byte)),
        }
        match DisplayRotation::from_wire_byte(byte) {
            Some(rot) => assert_eq!(rot.to_wire_byte(), byte),
            None => assert!(byte > 3),
        }
    }

    // CLI parser accepts presets and `<W>x<H>:<fmt>` (case-insensitive) and rejects malformed specs.
    assert_eq!(
        DisplayTarget::parse_cli("ILI9341").unwrap(),
        DisplayTarget::ili9341_320x240()
    );
    let custom = DisplayTarget::parse_cli("320X170:gray8").unwrap();
    assert_eq!(custom.width, 320);
    assert_eq!(custom.height, 170);
    assert_eq!(custom.pixel_format, PixelFormat::Gray8);
    assert_eq!(custom.max_tile_bytes, 4 * 1024);

    for bad_spec in [
        "",
        "240x320",
        "240:rgb565",
        "0x320:rgb565",
        "4097x64:rgb565",
        "128x64:rgba8",
    ] {
        assert!(
            DisplayTarget::parse_cli(bad_spec).is_err(),
            "spec should fail: {bad_spec}"
        );
    }
}

#[test]
fn serial_bridge_status_disconnect_and_rebuilding_transitions() {
    let connected = HardwareBridgeStatus {
        connected: true,
        device_id: "esp32s3-tty0".into(),
        display: DisplayTarget::st7789_240x320(),
        active_mode: HardwareBridgeMode::DirtyTileStream,
        frames_sent: 42,
        frames_acked: 42,
        tiles_sent: 84,
        bytes_sent: 24_576,
        bytes_saved_rle: 9_216,
        last_rtt_us: 1_850,
        rebuilding: false,
    };
    let rebuilding = HardwareBridgeStatus {
        rebuilding: true,
        active_mode: HardwareBridgeMode::SceneBinary,
        ..connected.clone()
    };
    let disconnected = HardwareBridgeStatus {
        connected: false,
        rebuilding: false,
        last_rtt_us: 0,
        ..rebuilding.clone()
    };

    for status in [connected, rebuilding, disconnected] {
        let json = serde_json::to_string(&status).unwrap();
        let rt: HardwareBridgeStatus = serde_json::from_str(&json).unwrap();
        assert_eq!(rt, status);
    }
}

#[test]
fn serial_descriptor_rejects_malformed_json_payloads() {
    let invalid_payloads = [
        // Unknown transport kind
        r#"{"id":"x","name":"x","transport":"uart","endpoint":"/dev/tty0","display":{"width":128,"height":64,"pixel_format":"gray8","max_tile_bytes":1024},"protocol_version":1,"supported_modes":[],"config_source":"probe"}"#,
        // USB VID out of u16 range
        r#"{"id":"x","name":"x","transport":"serial","endpoint":"/dev/tty0","usb_vid":70000,"display":{"width":128,"height":64,"pixel_format":"gray8","max_tile_bytes":1024},"protocol_version":1,"supported_modes":[],"config_source":"probe"}"#,
        // Missing required endpoint field
        r#"{"id":"x","name":"x","transport":"serial","display":{"width":128,"height":64,"pixel_format":"gray8","max_tile_bytes":1024},"protocol_version":1,"supported_modes":[],"config_source":"probe"}"#,
    ];
    for payload in invalid_payloads {
        assert!(serde_json::from_str::<HardwareDeviceDescriptor>(payload).is_err());
    }
}

#[test]
fn serial_options_real_api_defaults_builders_validation_and_vendor_lookup() {
    let default_opts = SerialOptions::default();
    assert_eq!(default_opts.baud_rate, DEFAULT_HARDWARE_BAUD);
    assert_eq!(default_opts.data_bits, SerialDataBits::Eight);
    assert_eq!(default_opts.data_bits as u8, 8);
    assert_eq!(default_opts.stop_bits, SerialStopBits::One);
    assert_eq!(default_opts.stop_bits as u8, 1);
    assert_eq!(default_opts.parity, SerialParity::None);
    assert_eq!(default_opts.flow_control, SerialFlowControl::None);
    assert_eq!(default_opts.buffer_size, DEFAULT_SERIAL_BUFFER_SIZE);
    assert!(default_opts.validate().is_ok());

    let custom = SerialOptions::new(115_200)
        .with_data_bits(SerialDataBits::Seven)
        .with_stop_bits(SerialStopBits::Two)
        .with_parity(SerialParity::Even)
        .with_flow_control(SerialFlowControl::Hardware)
        .with_buffer_size(255);
    assert_eq!(custom.baud_rate, 115_200);
    assert_eq!(custom.data_bits as u8, 7);
    assert_eq!(custom.stop_bits as u8, 2);
    assert_eq!(custom.parity, SerialParity::Even);
    assert_eq!(custom.flow_control, SerialFlowControl::Hardware);
    assert_eq!(custom.buffer_size, 255);
    assert!(custom.validate().is_ok());

    // Valid odd parity and boundary buffer sizes.
    assert!(
        SerialOptions::new(9_600)
            .with_parity(SerialParity::Odd)
            .with_buffer_size(1)
            .validate()
            .is_ok()
    );
    assert!(
        SerialOptions::new(115_200)
            .with_buffer_size(u32::MAX as usize)
            .validate()
            .is_ok()
    );

    // Normative invalid baudRate == 0 and bufferSize == 0 MUST fail validation.
    let zero_baud_err = SerialOptions::new(0).validate().unwrap_err();
    assert!(zero_baud_err.contains("baud_rate"));
    let zero_buf_err = SerialOptions::new(115_200)
        .with_buffer_size(0)
        .validate()
        .unwrap_err();
    assert!(zero_buf_err.contains("buffer_size"));

    #[cfg(target_pointer_width = "64")]
    {
        let overflow_err = SerialOptions::new(115_200)
            .with_buffer_size(u32::MAX as usize + 1)
            .validate()
            .unwrap_err();
        assert!(overflow_err.contains("u32::MAX"));
    }

    // Shipped USB-UART / USB-JTAG vendor lookup table.
    assert!(!KNOWN_USB_VENDORS.is_empty());
    for &(vid, expected_vendor) in KNOWN_USB_VENDORS {
        assert_eq!(lookup_usb_vendor(vid), Some(expected_vendor));
    }
    assert_eq!(lookup_usb_vendor(0x0000), None);
    assert_eq!(lookup_usb_vendor(0xFFFF), None);
}
