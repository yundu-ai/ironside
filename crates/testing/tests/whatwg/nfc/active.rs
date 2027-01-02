//! Active Web NFC conformance tests against shipped Ironside production APIs
//! (`ironside_core::os_capabilities`, `ironside_core::hardware`, and
//! `ironside_kernel::os_capabilities::OsCapabilityGateway`).

use ironside_core::agent::{ActionError, Actor, ApprovalDecision, DispatchOutcome};
use ironside_core::hardware::{HardwareInputEvent, HardwareSensorValue};
use ironside_core::os_capabilities::{
    DeviceStateSnapshot, MemoryOsCapabilities, NetworkConnectivity, OsCapabilityError,
    OsCapabilityHost, OsPermission, PermissionRequest, PermissionStatus, PowerSource, ThermalState,
};
use ironside_kernel::os_capabilities::{
    OsCapabilityAuditVerdict, OsCapabilityGateway, os_capability_agent_governed_policy,
};

#[test]
fn nfc_os_capability_error_code_and_serde_contract() {
    let errors = [
        (OsCapabilityError::Denied, "denied"),
        (OsCapabilityError::Restricted, "restricted"),
        (OsCapabilityError::PermanentlyDenied, "permanently_denied"),
        (OsCapabilityError::Cancelled, "cancelled"),
        (OsCapabilityError::Unavailable, "unavailable"),
        (OsCapabilityError::Unsupported, "unsupported"),
        (OsCapabilityError::InvalidInput, "invalid_input"),
        (
            OsCapabilityError::Internal("nfc controller reset".into()),
            "internal",
        ),
    ];

    for (err, expected_code) in errors {
        assert_eq!(err.code(), expected_code);
        assert!(!err.to_string().is_empty());

        let json = serde_json::to_string(&err).unwrap();
        let rt: OsCapabilityError = serde_json::from_str(&json).unwrap();
        assert_eq!(rt, err);
    }

    // Platforms without NFC/radio hardware report Unsupported deterministically.
    let host = MemoryOsCapabilities::new();
    host.set_permission_status(OsPermission::Bluetooth, PermissionStatus::Unsupported);
    let err = host
        .permission_request(&PermissionRequest::new(OsPermission::Bluetooth))
        .unwrap_err();
    assert_eq!(err, OsCapabilityError::Unsupported);
    assert_eq!(err.code(), "unsupported");
}

#[test]
fn nfc_radio_permission_approval_cancellation_and_offline_device_state() {
    let host = MemoryOsCapabilities::new();
    host.set_device_state(DeviceStateSnapshot {
        network: NetworkConnectivity::Offline,
        network_metered: false,
        battery_level_percent: Some(50),
        charging: false,
        power_source: PowerSource::Battery,
        low_power_mode: false,
        thermal_state: ThermalState::Nominal,
    });

    let mut gw = OsCapabilityGateway::new(host, os_capability_agent_governed_policy()).unwrap();
    let human = Actor::human("operator-1");
    let agent = Actor::agent("nfc-agent");
    let plugin = Actor::plugin("tag-reader");

    // Offline NFC/tag workflows can still observe host device state via read-only capability.
    let dev_outcome = gw.device_state(agent.clone()).unwrap();
    match dev_outcome {
        DispatchOutcome::Applied(res) => {
            let snap: DeviceStateSnapshot = serde_json::from_value(res.output).unwrap();
            assert_eq!(snap.network, NetworkConnectivity::Offline);
            assert!(!snap.should_throttle());
        }
        other => panic!("expected Applied for device_state, got {other:?}"),
    }

    // Plugin is blocked by Default-Deny from requesting radio permissions.
    let req =
        PermissionRequest::new(OsPermission::Bluetooth).with_rationale("Pair proximity tag reader");
    let plugin_err = gw.permission_request(plugin, &req).unwrap_err();
    assert!(matches!(plugin_err, ActionError::PermissionDenied { .. }));

    // Agent request parks for approval; cancelling leaves permission unchanged and logs audit.
    let pending = gw.permission_request(agent, &req).unwrap();
    let approval_id = match pending {
        DispatchOutcome::PendingApproval(record) => record.id,
        other => panic!("expected PendingApproval, got {other:?}"),
    };
    gw.decide_approval(
        approval_id,
        human,
        ApprovalDecision::Cancel {
            reason: "aborted before tag tap".into(),
        },
    )
    .unwrap();

    assert_eq!(
        gw.host().permission_query(OsPermission::Bluetooth).unwrap(),
        PermissionStatus::NotDetermined
    );
    let verdicts: Vec<OsCapabilityAuditVerdict> = gw
        .audit_records()
        .unwrap()
        .into_iter()
        .map(|entry| entry.verdict)
        .collect();
    assert!(verdicts.contains(&OsCapabilityAuditVerdict::ApprovalCancelled));
}

#[test]
fn nfc_tag_telemetry_payloads_via_hardware_sensor_event() {
    let events = [
        HardwareInputEvent::Sensor {
            channel: "nfc.tag.uid".into(),
            value: HardwareSensorValue::Text("04:A1:B2:C3:D4:E5:F6".into()),
            timestamp_ms: 1_024,
        },
        HardwareInputEvent::Sensor {
            channel: "nfc.tag.read_only".into(),
            value: HardwareSensorValue::Bool(false),
            timestamp_ms: 1_025,
        },
        HardwareInputEvent::Sensor {
            channel: "nfc.ndef.record_count".into(),
            value: HardwareSensorValue::Int(3),
            timestamp_ms: 1_026,
        },
    ];

    let encoded = serde_json::to_string(&events).unwrap();
    let decoded: Vec<HardwareInputEvent> = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, events);
}
