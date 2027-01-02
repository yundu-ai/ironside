//! WHATWG WebUSB Living Standard §5, §6, and §7 WPT-grade conformance vectors
//! (Option A `#[ignore]` spec-gap matrices).

/// WHATWG WebUSB §5: `USBDeviceFilter` hierarchical validation (`productId` requires `vendorId`,
/// `subclassCode` requires `classCode`, `protocolCode` requires `subclassCode`), optional
/// `serialNumber` exact matching, and `exclusionFilters` precedence over inclusion `filters`.
#[test]
#[ignore = "spec gap: WHATWG WebUSB §5 — USBDeviceFilter hierarchy, serialNumber matching & exclusionFilters precedence not yet implemented"]
fn whatwg_5_usb_device_filter_hierarchy_serial_and_exclusions() {
    // (vendorId, productId, classCode, subclassCode, protocolCode, serialNumber, valid)
    #[derive(Debug)]
    struct FilterCase(
        Option<u16>,
        Option<u16>,
        Option<u8>,
        Option<u8>,
        Option<u8>,
        Option<&'static str>,
        Result<(), &'static str>,
    );

    // (label, dev_serial, matches_inclusion, matches_exclusion, expected_visible_or_err)
    #[derive(Debug)]
    struct ExclusionCase(
        &'static str,
        Option<&'static str>,
        bool,
        bool,
        Result<bool, &'static str>,
    );

    let filter_cases: &[FilterCase] = &[
        // Empty filter and vendor/product hierarchy
        FilterCase(None, None, None, None, None, None, Ok(())),
        FilterCase(Some(0x303A), None, None, None, None, None, Ok(())),
        FilterCase(Some(0x303A), Some(0x1001), None, None, None, None, Ok(())),
        // productId without vendorId -> TypeError
        FilterCase(None, Some(0x1001), None, None, None, None, Err("TypeError")),
        // classCode / subclassCode / protocolCode hierarchy
        FilterCase(None, None, Some(0xFF), None, None, None, Ok(())),
        FilterCase(None, None, None, Some(0x01), None, None, Err("TypeError")),
        FilterCase(None, None, Some(0xFF), Some(0x01), None, None, Ok(())),
        FilterCase(None, None, None, None, Some(0x02), None, Err("TypeError")),
        FilterCase(
            None,
            None,
            Some(0xFF),
            None,
            Some(0x02),
            None,
            Err("TypeError"),
        ),
        FilterCase(None, None, Some(0xFF), Some(0x01), Some(0x02), None, Ok(())),
        // serialNumber optional exact string matching (empty string matches empty serial only)
        FilterCase(None, None, None, None, None, Some("SN-2027-0001"), Ok(())),
        FilterCase(Some(0x303A), None, None, None, None, Some(""), Ok(())),
        FilterCase(
            Some(0x303A),
            Some(0x1001),
            Some(0xFF),
            Some(0x01),
            Some(0x02),
            Some("ESP32S3-01"),
            Ok(()),
        ),
    ];

    let exclusion_cases: &[ExclusionCase] = &[
        ExclusionCase("included & not excluded", Some("A1"), true, false, Ok(true)),
        ExclusionCase(
            "exclusion overrides inclusion",
            Some("A1"),
            true,
            true,
            Ok(false),
        ),
        ExclusionCase(
            "neither included nor excluded",
            None,
            false,
            false,
            Ok(false),
        ),
        ExclusionCase("excluded only", None, false, true, Ok(false)),
        ExclusionCase(
            "serialNumber case mismatch",
            Some("a1"),
            false,
            false,
            Ok(false),
        ),
        ExclusionCase("missing device serialNumber", None, false, false, Ok(false)),
        ExclusionCase(
            "invalid exclusionFilter -> TypeError",
            Some("A1"),
            true,
            false,
            Err("TypeError"),
        ),
    ];

    if let (Some(f), Some(e)) = (filter_cases.first(), exclusion_cases.first()) {
        let _ = (f.0, f.1, f.2, f.3, f.4, f.5, f.6);
        let _ = (e.0, e.1, e.2, e.3, e.4);
        unimplemented!(
            "WHATWG WebUSB §5 USBDeviceFilter: {} validity + {} exclusion vectors",
            filter_cases.len(),
            exclusion_cases.len()
        );
    }
}

/// WHATWG WebUSB §6: `USBDevice` state machine covering `open()`, `close()`, `forget()`,
/// `reset()`, `selectConfiguration(value)`, `claimInterface(n)`, `releaseInterface(n)`,
/// and `selectAlternateInterface(iface, alt)` (`InvalidStateError`, `NotFoundError`).
#[test]
#[ignore = "spec gap: WHATWG WebUSB §6 — USBDevice lifecycle, configuration, interface & alternate state machine not yet implemented"]
fn whatwg_6_usb_device_lifecycle_config_interface_state_machine() {
    // (opened, active_config, claimed_iface, op, (arg0, arg1), expected_dom_exception)
    #[derive(Debug)]
    struct StateCase(
        bool,
        Option<u8>,
        Option<u8>,
        &'static str,
        (u8, u8),
        Option<&'static str>,
    );

    let cases: &[StateCase] = &[
        // open / close / forget / reset lifecycle
        StateCase(false, None, None, "open", (0, 0), None),
        StateCase(true, None, None, "open", (0, 0), None),
        StateCase(false, None, None, "close", (0, 0), None),
        StateCase(true, Some(1), Some(0), "close", (0, 0), None),
        StateCase(true, Some(1), Some(0), "forget", (0, 0), None),
        StateCase(false, None, None, "forget", (0, 0), None),
        StateCase(
            false,
            None,
            None,
            "reset",
            (0, 0),
            Some("InvalidStateError"),
        ),
        StateCase(true, Some(1), None, "reset", (0, 0), None),
        // selectConfiguration(value)
        StateCase(
            false,
            None,
            None,
            "selectConfiguration",
            (1, 0),
            Some("InvalidStateError"),
        ),
        StateCase(
            true,
            None,
            None,
            "selectConfiguration",
            (99, 0),
            Some("NotFoundError"),
        ),
        StateCase(true, None, None, "selectConfiguration", (1, 0), None),
        // claimInterface(n)
        StateCase(
            false,
            None,
            None,
            "claimInterface",
            (0, 0),
            Some("InvalidStateError"),
        ),
        StateCase(
            true,
            None,
            None,
            "claimInterface",
            (0, 0),
            Some("InvalidStateError"),
        ),
        StateCase(
            true,
            Some(1),
            None,
            "claimInterface",
            (7, 0),
            Some("NotFoundError"),
        ),
        StateCase(true, Some(1), None, "claimInterface", (0, 0), None),
        StateCase(true, Some(1), Some(0), "claimInterface", (0, 0), None),
        // releaseInterface(n)
        StateCase(
            false,
            None,
            None,
            "releaseInterface",
            (0, 0),
            Some("InvalidStateError"),
        ),
        StateCase(
            true,
            None,
            None,
            "releaseInterface",
            (0, 0),
            Some("InvalidStateError"),
        ),
        StateCase(
            true,
            Some(1),
            Some(0),
            "releaseInterface",
            (7, 0),
            Some("NotFoundError"),
        ),
        StateCase(true, Some(1), Some(0), "releaseInterface", (0, 0), None),
        // selectAlternateInterface(iface, alt)
        StateCase(
            false,
            None,
            None,
            "selectAlternateInterface",
            (0, 1),
            Some("InvalidStateError"),
        ),
        StateCase(
            true,
            None,
            None,
            "selectAlternateInterface",
            (0, 1),
            Some("InvalidStateError"),
        ),
        StateCase(
            true,
            Some(1),
            None,
            "selectAlternateInterface",
            (0, 1),
            Some("InvalidStateError"),
        ),
        StateCase(
            true,
            Some(1),
            Some(0),
            "selectAlternateInterface",
            (0, 9),
            Some("NotFoundError"),
        ),
        StateCase(
            true,
            Some(1),
            Some(0),
            "selectAlternateInterface",
            (0, 1),
            None,
        ),
    ];

    if let Some(c) = cases.first() {
        let _ = (c.0, c.1, c.2, c.3, c.4, c.5);
        unimplemented!(
            "WHATWG WebUSB §6 USBDevice state machine: {} lifecycle vectors",
            cases.len()
        );
    }
}

/// WHATWG WebUSB §6.6: Control transfers (`controlTransferIn`/`controlTransferOut`),
/// bulk/interrupt transfers (`transferIn`/`transferOut`), isochronous transfers
/// (`isochronousTransferIn`/`isochronousTransferOut`), `clearHalt(direction, endpointNumber)`,
/// and `USBTransferStatus` (`"ok"`, `"stall"`, `"babble"`).
#[test]
#[ignore = "spec gap: WHATWG WebUSB §6.6 — control/bulk/interrupt/isochronous transfers, clearHalt & USBTransferStatus not yet implemented"]
fn whatwg_6_6_transfers_clear_halt_and_transfer_status() {
    // (method, requestType, recipient, (request, value, index), opened, claimed, expected_err)
    #[derive(Debug)]
    struct ControlCase(
        &'static str,
        &'static str,
        &'static str,
        (u8, u16, u16),
        bool,
        bool,
        Option<&'static str>,
    );

    // (method, direction, endpointNumber, packetSize, expected_err)
    #[derive(Debug)]
    struct EndpointCase(&'static str, &'static str, u8, u16, Option<&'static str>);

    // (status_token, is_valid_enum_member)
    #[derive(Debug)]
    struct StatusCase(&'static str, bool);

    let control_cases: &[ControlCase] = &[
        ControlCase(
            "controlTransferIn",
            "vendor",
            "device",
            (0x01, 0, 0),
            true,
            false,
            None,
        ),
        ControlCase(
            "controlTransferOut",
            "vendor",
            "device",
            (0x02, 1, 0),
            true,
            false,
            None,
        ),
        ControlCase(
            "controlTransferIn",
            "class",
            "interface",
            (0x21, 0, 0),
            true,
            true,
            None,
        ),
        ControlCase(
            "controlTransferOut",
            "class",
            "interface",
            (0x22, 3, 0),
            true,
            false,
            Some("InvalidStateError"),
        ),
        ControlCase(
            "controlTransferIn",
            "standard",
            "endpoint",
            (0x00, 0, 0x81),
            true,
            true,
            None,
        ),
        ControlCase(
            "controlTransferOut",
            "standard",
            "endpoint",
            (0x01, 0, 0x02),
            true,
            false,
            Some("InvalidStateError"),
        ),
        ControlCase(
            "controlTransferIn",
            "vendor",
            "other",
            (0xA0, 0, 0),
            true,
            false,
            None,
        ),
        ControlCase(
            "controlTransferIn",
            "standard",
            "device",
            (0x06, 0x0100, 0),
            false,
            false,
            Some("InvalidStateError"),
        ),
    ];

    let endpoint_cases: &[EndpointCase] = &[
        // endpointNumber MUST be in 1..=15 (0 is default control pipe, >15 invalid), packetSize > 0
        EndpointCase("transferIn", "in", 0, 64, Some("NotFoundError")),
        EndpointCase("transferIn", "in", 1, 64, None),
        EndpointCase("transferOut", "out", 15, 512, None),
        EndpointCase("transferIn", "in", 16, 64, Some("NotFoundError")),
        EndpointCase("transferOut", "out", 2, 0, Some("InvalidAccessError")),
        EndpointCase("isochronousTransferIn", "in", 3, 1024, None),
        EndpointCase("isochronousTransferOut", "out", 4, 1024, None),
        EndpointCase("clearHalt", "in", 1, 64, None),
        EndpointCase("clearHalt", "out", 2, 64, None),
        EndpointCase("clearHalt", "in", 0, 64, Some("NotFoundError")),
        EndpointCase("clearHalt", "out", 16, 64, Some("NotFoundError")),
    ];

    let status_cases: &[StatusCase] = &[
        StatusCase("ok", true),
        StatusCase("stall", true),
        StatusCase("babble", true),
        StatusCase("timeout", false),
    ];

    if let (Some(c), Some(e), Some(s)) = (
        control_cases.first(),
        endpoint_cases.first(),
        status_cases.first(),
    ) {
        let _ = (c.0, c.1, c.2, c.3, c.4, c.5, c.6);
        let _ = (e.0, e.1, e.2, e.3, e.4);
        let _ = (s.0, s.1);
        unimplemented!(
            "WHATWG WebUSB §6.6 transfers: {} control + {} endpoint + {} status vectors",
            control_cases.len(),
            endpoint_cases.len(),
            status_cases.len()
        );
    }
}

/// WHATWG WebUSB §7: Protected USB interface class blocklist (`SecurityError` on
/// `claimInterface()` / interface-targeted control transfers) and non-protected classes.
#[test]
#[ignore = "spec gap: WHATWG WebUSB §7 — protected USB interface class blocklist (SecurityError) not yet implemented"]
fn whatwg_7_protected_interface_classes_blocklist() {
    // (interfaceClass, class_name, is_protected, expected_error)
    #[derive(Debug)]
    struct ProtectedClassCase(u8, &'static str, bool, Option<&'static str>);

    let cases: &[ProtectedClassCase] = &[
        ProtectedClassCase(0x01, "Audio", true, Some("SecurityError")),
        ProtectedClassCase(0x03, "HID", true, Some("SecurityError")),
        ProtectedClassCase(0x08, "Mass Storage", true, Some("SecurityError")),
        ProtectedClassCase(0x0B, "Smart Card", true, Some("SecurityError")),
        ProtectedClassCase(0x0E, "Video", true, Some("SecurityError")),
        ProtectedClassCase(0x10, "Audio/Video", true, Some("SecurityError")),
        ProtectedClassCase(0xE0, "Wireless Controller", true, Some("SecurityError")),
        ProtectedClassCase(0x02, "Communications and CDC Control", false, None),
        ProtectedClassCase(0x07, "Printer", false, None),
        ProtectedClassCase(0x0A, "CDC-Data", false, None),
        ProtectedClassCase(0xDC, "Diagnostic Device", false, None),
        ProtectedClassCase(0xFE, "Application Specific", false, None),
        ProtectedClassCase(0xFF, "Vendor Specific", false, None),
    ];

    if let Some(c) = cases.first() {
        let _ = (c.0, c.1, c.2, c.3);
        unimplemented!(
            "WHATWG WebUSB §7 protected interface classes: {} class vectors",
            cases.len()
        );
    }
}
