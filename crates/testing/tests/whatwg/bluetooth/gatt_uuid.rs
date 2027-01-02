//! WPT-grade spec-gap acceptance vectors for the WHATWG Web Bluetooth Living Standard:
//! - §7.1–§7.2 `BluetoothUUID.canonicalUUID` and GATT assigned numbers
//! - §4 `requestDevice(options)` filter validation, `dataPrefix`+`mask` matching, and exclusions
//! - §6.2 `BluetoothRemoteGATTServer` lifecycle, characteristic properties, and §9 GATT Blocklist

/// WHATWG Web Bluetooth §7.1 `BluetoothUUID.canonicalUUID(alias)` and canonical 128-bit UUID
/// syntax validation vectors.
#[test]
#[ignore = "spec gap: WHATWG Web Bluetooth §7.1 BluetoothUUID.canonicalUUID and canonical UUID validation not implemented"]
fn spec_gap_bluetooth_canonical_uuid_and_validity() {
    // §7.1: 16-bit and 32-bit unsigned integer aliases expand against Bluetooth Base UUID
    // `00000000-0000-1000-8000-00805f9b34fb` as lowercase 8-4-4-4-12 hex.
    let canonical_alias_vectors: &[(u32, &str)] = &[
        (0x0000, "00000000-0000-1000-8000-00805f9b34fb"),
        (0x0001, "00000001-0000-1000-8000-00805f9b34fb"),
        (0x1800, "00001800-0000-1000-8000-00805f9b34fb"),
        (0x1801, "00001801-0000-1000-8000-00805f9b34fb"),
        (0x180A, "0000180a-0000-1000-8000-00805f9b34fb"),
        (0x180D, "0000180d-0000-1000-8000-00805f9b34fb"),
        (0x180F, "0000180f-0000-1000-8000-00805f9b34fb"),
        (0xFFFF, "0000ffff-0000-1000-8000-00805f9b34fb"),
        (0x0001_0000, "00010000-0000-1000-8000-00805f9b34fb"),
        (0x1234_5678, "12345678-0000-1000-8000-00805f9b34fb"),
        (0xDEAD_BEEF, "deadbeef-0000-1000-8000-00805f9b34fb"),
        (0xFFFF_FFFF, "ffffffff-0000-1000-8000-00805f9b34fb"),
    ];

    // §7.1: Only lowercase canonical 128-bit UUIDs matching
    // `^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$` are valid; all others
    // reject with `TypeError`.
    let uuid_validity_vectors: &[(&str, Option<&str>)] = &[
        ("0000180f-0000-1000-8000-00805f9b34fb", None),
        ("12345678-9abc-def0-1234-56789abcdef0", None),
        ("0000180F-0000-1000-8000-00805f9b34fb", Some("TypeError")), // uppercase hex
        ("0000180f-0000-1000-8000-00805F9B34FB", Some("TypeError")), // uppercase tail
        ("180f", Some("TypeError")),                                 // raw 16-bit string
        ("0x180f", Some("TypeError")),                               // hex-prefixed string
        ("0000180f00001000800000805f9b34fb", Some("TypeError")),     // missing hyphens
        ("0000180f-0000-1000-8000-00805f9b34f", Some("TypeError")),  // truncated (35 chars)
        ("0000180f-0000-1000-8000-00805f9b34fb0", Some("TypeError")), // extra char (37 chars)
        ("0000180g-0000-1000-8000-00805f9b34fb", Some("TypeError")), // non-hex character
        (" 0000180f-0000-1000-8000-00805f9b34fb", Some("TypeError")), // leading whitespace
        ("0000180f-0000-1000-8000-00805f9b34fb ", Some("TypeError")), // trailing whitespace
        ("", Some("TypeError")),
    ];

    if let (Some(alias), Some(validity)) = (
        canonical_alias_vectors.first(),
        uuid_validity_vectors.first(),
    ) {
        unimplemented!(
            "WHATWG Web Bluetooth §7.1 canonicalUUID(0x{:x})={} validity={:?} [{} alias / {} validity vectors]",
            alias.0,
            alias.1,
            validity,
            canonical_alias_vectors.len(),
            uuid_validity_vectors.len(),
        );
    }
}

/// WHATWG Web Bluetooth §7.2 `getService()`, `getCharacteristic()`, and `getDescriptor()`
/// standardized GATT assigned name resolution and cross-registry isolation vectors.
#[test]
#[ignore = "spec gap: WHATWG Web Bluetooth §7.2 BluetoothUUID GATT assigned numbers registry not implemented"]
fn spec_gap_bluetooth_gatt_assigned_numbers_resolution() {
    // §7.2 BluetoothUUID.getService(name)
    let service_vectors: &[(&str, &str)] = &[
        ("generic_access", "00001800-0000-1000-8000-00805f9b34fb"),
        ("generic_attribute", "00001801-0000-1000-8000-00805f9b34fb"),
        ("device_information", "0000180a-0000-1000-8000-00805f9b34fb"),
        ("heart_rate", "0000180d-0000-1000-8000-00805f9b34fb"),
        ("battery_service", "0000180f-0000-1000-8000-00805f9b34fb"),
        (
            "human_interface_device",
            "00001812-0000-1000-8000-00805f9b34fb",
        ),
        (
            "environmental_sensing",
            "0000181a-0000-1000-8000-00805f9b34fb",
        ),
    ];

    // §7.2 BluetoothUUID.getCharacteristic(name)
    let characteristic_vectors: &[(&str, &str)] = &[
        ("gap.device_name", "00002a00-0000-1000-8000-00805f9b34fb"),
        ("gap.appearance", "00002a01-0000-1000-8000-00805f9b34fb"),
        (
            "gatt.service_changed",
            "00002a05-0000-1000-8000-00805f9b34fb",
        ),
        ("battery_level", "00002a19-0000-1000-8000-00805f9b34fb"),
        (
            "serial_number_string",
            "00002a25-0000-1000-8000-00805f9b34fb",
        ),
        (
            "manufacturer_name_string",
            "00002a29-0000-1000-8000-00805f9b34fb",
        ),
        (
            "heart_rate_measurement",
            "00002a37-0000-1000-8000-00805f9b34fb",
        ),
        (
            "body_sensor_location",
            "00002a38-0000-1000-8000-00805f9b34fb",
        ),
    ];

    // §7.2 BluetoothUUID.getDescriptor(name)
    let descriptor_vectors: &[(&str, &str)] = &[
        (
            "gatt.characteristic_extended_properties",
            "00002900-0000-1000-8000-00805f9b34fb",
        ),
        (
            "gatt.characteristic_user_description",
            "00002901-0000-1000-8000-00805f9b34fb",
        ),
        (
            "gatt.client_characteristic_configuration",
            "00002902-0000-1000-8000-00805f9b34fb",
        ),
        (
            "gatt.server_characteristic_configuration",
            "00002903-0000-1000-8000-00805f9b34fb",
        ),
        (
            "gatt.characteristic_presentation_format",
            "00002904-0000-1000-8000-00805f9b34fb",
        ),
    ];

    // Cross-registry isolation, uppercase rejection, and unknown aliases -> TypeError.
    let invalid_lookup_vectors: &[(&str, &str, &str)] = &[
        ("service", "battery_level", "TypeError"),
        ("characteristic", "battery_service", "TypeError"),
        ("descriptor", "heart_rate_measurement", "TypeError"),
        ("service", "BATTERY_SERVICE", "TypeError"),
        ("service", "unknown_service_alias", "TypeError"),
        ("characteristic", "unknown_char_alias", "TypeError"),
        ("descriptor", "unknown_desc_alias", "TypeError"),
    ];

    if let (Some(svc), Some(chr), Some(desc), Some(inv)) = (
        service_vectors.first(),
        characteristic_vectors.first(),
        descriptor_vectors.first(),
        invalid_lookup_vectors.first(),
    ) {
        unimplemented!(
            "WHATWG Web Bluetooth §7.2 svc={:?} chr={:?} desc={:?} inv={:?} [{} vectors]",
            svc,
            chr,
            desc,
            inv,
            service_vectors.len()
                + characteristic_vectors.len()
                + descriptor_vectors.len()
                + invalid_lookup_vectors.len(),
        );
    }
}

/// WHATWG Web Bluetooth §4 `requestDevice(options)` filter validation vectors:
/// `acceptAllDevices` exclusivity, empty `filters`/filter objects, `name`/`namePrefix` UTF-8
/// length limits, `optionalServices`, and `optionalManufacturerData`.
#[test]
#[ignore = "spec gap: WHATWG Web Bluetooth §4 requestDevice(options) filter validation not implemented"]
fn spec_gap_bluetooth_request_device_filter_validation() {
    // (accept_all, filters_len, empty_filter_obj, excl_len, name_utf8_bytes, name_prefix, err)
    type FilterValidationCase<'a> = (
        bool,
        Option<usize>,
        bool,
        Option<usize>,
        Option<usize>,
        Option<&'a str>,
        Option<&'a str>,
    );

    let filter_cases: &[FilterValidationCase<'_>] = &[
        // acceptAllDevices mutually exclusive with filters and exclusionFilters
        (true, Some(1), false, None, None, None, Some("TypeError")),
        (true, None, false, Some(1), None, None, Some("TypeError")),
        // Missing filters or empty filters array or empty filter object {} -> TypeError
        (false, None, false, None, None, None, Some("TypeError")),
        (false, Some(0), false, None, None, None, Some("TypeError")),
        (false, Some(1), true, None, None, None, Some("TypeError")),
        // Empty exclusionFilters array -> TypeError
        (
            false,
            Some(1),
            false,
            Some(0),
            None,
            Some("Polar"),
            Some("TypeError"),
        ),
        // namePrefix="" rejected; UTF-8 name > 248 bytes rejected; 248 bytes accepted
        (
            false,
            Some(1),
            false,
            None,
            None,
            Some(""),
            Some("TypeError"),
        ),
        (false, Some(1), false, None, Some(248), None, None),
        (
            false,
            Some(1),
            false,
            None,
            Some(249),
            None,
            Some("TypeError"),
        ),
        // Valid acceptAllDevices and valid filter + exclusionFilters
        (true, None, false, None, None, None, None),
        (false, Some(1), false, Some(1), None, Some("Polar"), None),
    ];

    // §4 optionalServices and optionalManufacturerData validation:
    // (accept_all, optional_services, optional_manufacturer_data, expected_error)
    type OptionalAccessCase<'a> = (bool, &'a [&'a str], &'a [u16], Option<&'a str>);
    let optional_cases: &[OptionalAccessCase<'_>] = &[
        (true, &["NOT-A-UUID"], &[], Some("TypeError")),
        (
            true,
            &["battery_service", "heart_rate"],
            &[0x004C, 0x0006],
            None,
        ),
        (false, &["device_information"], &[0x004C], None),
    ];

    if let (Some(f), Some(o)) = (filter_cases.first(), optional_cases.first()) {
        unimplemented!(
            "WHATWG Web Bluetooth §4 requestDevice filter={:?} optional={:?} [{} filter / {} optional vectors]",
            f,
            o,
            filter_cases.len(),
            optional_cases.len(),
        );
    }
}

/// WHATWG Web Bluetooth §4.1–§4.2 `manufacturerData`/`serviceData` `dataPrefix`+`mask` bitwise
/// matching and `exclusionFilters` precedence vectors.
#[test]
#[ignore = "spec gap: WHATWG Web Bluetooth §4.1-§4.2 dataPrefix+mask bitwise matching and exclusionFilters precedence not implemented"]
fn spec_gap_bluetooth_data_filter_and_exclusion_matching() {
    // (data_prefix, mask, advertisement, matched_exclusion_filter, expected)
    type MatchCase<'a> = (
        &'a [u8],
        Option<&'a [u8]>,
        &'a [u8],
        bool,
        Result<bool, &'a str>,
    );

    let cases: &[MatchCase<'_>] = &[
        // Default all-0xFF mask: exact prefix match and mismatch
        (
            &[0x01, 0xA2],
            None,
            &[0x01, 0xA2, 0xFF, 0x00],
            false,
            Ok(true),
        ),
        (&[0x01, 0xA2], None, &[0x01, 0xA3, 0xFF], false, Ok(false)),
        // Bitwise mask: `(ad[i] & mask[i]) == (prefix[i] & mask[i])`
        (
            &[0xF0, 0x0A],
            Some(&[0xF0, 0x0F]),
            &[0xF9, 0x5A, 0x11],
            false,
            Ok(true),
        ),
        // Zero mask byte acts as wildcard
        (
            &[0xDE, 0x02],
            Some(&[0x00, 0xFF]),
            &[0x42, 0x02],
            false,
            Ok(true),
        ),
        // Advertisement shorter than dataPrefix fails match
        (
            &[0x01, 0x02, 0x03],
            Some(&[0xFF, 0xFF, 0xFF]),
            &[0x01, 0x02],
            false,
            Ok(false),
        ),
        // mask length != dataPrefix length throws TypeError
        (
            &[0x01, 0x02],
            Some(&[0xFF]),
            &[0x01, 0x02],
            false,
            Err("TypeError"),
        ),
        // exclusionFilters takes precedence over positive filter match
        (&[0x01, 0xA2], None, &[0x01, 0xA2, 0x00], true, Ok(false)),
    ];

    if let Some(c) = cases.first() {
        unimplemented!(
            "WHATWG Web Bluetooth §4.1-§4.2 dataPrefix+mask {:?} [{} vectors]",
            c,
            cases.len(),
        );
    }
}

/// WHATWG Web Bluetooth §6.2 `BluetoothRemoteGATTServer` lifecycle (`connect`/`disconnect`,
/// `gattserverdisconnected`, characteristic property checks) and §9 GATT Blocklist (`SecurityError`).
#[test]
#[ignore = "spec gap: WHATWG Web Bluetooth §6.2 BluetoothRemoteGATTServer lifecycle and §9 GATT Blocklist not implemented"]
fn spec_gap_bluetooth_gatt_server_lifecycle_and_blocklist() {
    // (connected, uuid_alias, prop_supported, operation, emits_disconnected_evt, expected_err)
    type GattOpCase<'a> = (bool, u32, bool, &'a str, bool, Option<&'a str>);

    let cases: &[GattOpCase<'_>] = &[
        // §6.2: Disconnected GATT server rejects operations with NetworkError.
        (false, 0x2A19, true, "read", false, Some("NetworkError")),
        (false, 0x2A19, true, "write", false, Some("NetworkError")),
        (false, 0x2A37, true, "notify", false, Some("NetworkError")),
        // §6.2: Explicit disconnect sets connected=false and fires gattserverdisconnected.
        (true, 0x180F, true, "disconnect", true, None),
        // §6.4: Characteristic property bitmask enforcement -> NotSupportedError.
        (
            true,
            0x2A19,
            false,
            "write",
            false,
            Some("NotSupportedError"),
        ),
        (
            true,
            0x2A19,
            false,
            "notify",
            false,
            Some("NotSupportedError"),
        ),
        (true, 0x2A37, true, "startNotifications", false, None),
        (true, 0x2A37, true, "stopNotifications", false, None),
        // §9 GATT Blocklist: HID (0x1812) and FIDO (0xFFFD) services -> exclude (SecurityError).
        (true, 0x1812, true, "service", false, Some("SecurityError")),
        (true, 0xFFFD, true, "service", false, Some("SecurityError")),
        // §9: GAP Peripheral Privacy Flag (0x2A02) -> exclude-writes.
        (true, 0x2A02, true, "read", false, None),
        (true, 0x2A02, true, "write", false, Some("SecurityError")),
        // §9: GAP Reconnection Address (0x2A03) -> exclude (read & write SecurityError).
        (true, 0x2A03, true, "read", false, Some("SecurityError")),
        (true, 0x2A03, true, "write", false, Some("SecurityError")),
        // §9: Serial Number String (0x2A25) -> exclude-reads.
        (true, 0x2A25, true, "read", false, Some("SecurityError")),
        (true, 0x2A25, true, "write", false, None),
        // §9: Client Characteristic Configuration Descriptor (0x2902) -> exclude-writes.
        (true, 0x2902, true, "read", false, None),
        (true, 0x2902, true, "write", false, Some("SecurityError")),
        // §9: Server Characteristic Configuration Descriptor (0x2903) -> exclude-writes.
        (true, 0x2903, true, "read", false, None),
        (true, 0x2903, true, "write", false, Some("SecurityError")),
    ];

    if let Some(c) = cases.first() {
        unimplemented!(
            "WHATWG Web Bluetooth §6.2 & §9 gatt_op={:?} [{} vectors]",
            c,
            cases.len(),
        );
    }
}
