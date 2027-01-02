use ironside_core::hardware::{
    DisplayTarget, HardwareBridgeMode, HardwareBridgeStatus, HardwareButtonState,
    HardwareDeviceDescriptor, HardwareInputEvent, HardwareTransportKind,
};
use ironside_protocol::schema::{
    CoreSchemaName, export_core_schema, validate_instance, validate_meta_schema,
};
use serde_json::json;

#[test]
fn hardware_core_schemas_validate_draft_2020_12() {
    let target = serde_json::to_value(DisplayTarget::st7789_240x320()).unwrap();
    let target_schema = export_core_schema(CoreSchemaName::DisplayTarget);
    validate_meta_schema(&target_schema).expect("DisplayTarget meta-schema valid");
    validate_instance(&target_schema, &target).expect("DisplayTarget instance valid");
    let mut bad_target = target;
    bad_target
        .as_object_mut()
        .unwrap()
        .insert("extra".into(), json!(1));
    assert!(validate_instance(&target_schema, &bad_target).is_err());

    let input = serde_json::to_value(HardwareInputEvent::Button {
        code: 1,
        label: Some("ok".into()),
        state: HardwareButtonState::Pressed,
        timestamp_ms: 100,
    })
    .unwrap();
    let input_schema = export_core_schema(CoreSchemaName::HardwareInputEvent);
    validate_meta_schema(&input_schema).expect("HardwareInputEvent meta-schema valid");
    validate_instance(&input_schema, &input).expect("HardwareInputEvent instance valid");

    let dev = serde_json::to_value(HardwareDeviceDescriptor {
        id: "sim-st7789".into(),
        name: "Simulated ST7789".into(),
        transport: HardwareTransportKind::Simulated,
        endpoint: "sim://st7789-240x320".into(),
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
        config_source: "builtin_sim".into(),
    })
    .unwrap();
    let dev_schema = export_core_schema(CoreSchemaName::HardwareDeviceDescriptor);
    validate_meta_schema(&dev_schema).expect("HardwareDeviceDescriptor meta-schema valid");
    validate_instance(&dev_schema, &dev).expect("HardwareDeviceDescriptor instance valid");

    let status = serde_json::to_value(HardwareBridgeStatus {
        connected: true,
        device_id: "sim-st7789".into(),
        display: DisplayTarget::ssd1306_128x64(),
        active_mode: HardwareBridgeMode::DirtyTileStream,
        frames_sent: 10,
        frames_acked: 10,
        tiles_sent: 14,
        bytes_sent: 4096,
        bytes_saved_rle: 8192,
        last_rtt_us: 850,
        rebuilding: false,
    })
    .unwrap();
    let status_schema = export_core_schema(CoreSchemaName::HardwareBridgeStatus);
    validate_meta_schema(&status_schema).expect("HardwareBridgeStatus meta-schema valid");
    validate_instance(&status_schema, &status).expect("HardwareBridgeStatus instance valid");
}
