//! WPT-grade WHATWG WebHID Living Standard acceptance vectors (§4 filters & requestDevice,
//! §5 `HIDDevice` lifecycle & reports, §6 `HIDCollectionInfo` & `HIDReportItem` descriptor
//! parsing and protected usage blocklist).

/// WHATWG WebHID §4 `HIDDeviceFilter` field coupling and 16-bit unsigned short range vectors.
///
/// Normative rules:
/// - `productId` MUST NOT be specified without `vendorId` (`TypeError`).
/// - `usage` MUST NOT be specified without `usagePage` (`TypeError`).
/// - All four filter fields are WebIDL `unsigned short` (`0x0000..=0xFFFF`).
#[test]
#[ignore = "spec gap: WHATWG WebHID §4 HIDDeviceFilter field coupling and 16-bit range validation not implemented"]
fn hid_gap_device_filter_coupling_and_u16_range_validation() {
    // (vendor_id, product_id, usage_page, usage, expected_error, note)
    type Case = (
        Option<u32>,
        Option<u32>,
        Option<u32>,
        Option<u32>,
        Option<&'static str>,
        &'static str,
    );

    let cases: &[Case] = &[
        (None, None, None, None, None, "empty filter matches any"),
        (
            Some(0x0000),
            Some(0x0000),
            Some(0x0000),
            Some(0x0000),
            None,
            "lower 16-bit boundary 0x0000 valid",
        ),
        (
            Some(0xFFFF),
            Some(0xFFFF),
            Some(0xFFFF),
            Some(0xFFFF),
            None,
            "upper 16-bit boundary 0xFFFF valid",
        ),
        (Some(0x303A), None, None, None, None, "vendorId alone"),
        (
            Some(0x303A),
            Some(0x4001),
            None,
            None,
            None,
            "vendorId + productId pair",
        ),
        (
            None,
            Some(0x4001),
            None,
            None,
            Some("TypeError"),
            "productId without vendorId -> TypeError",
        ),
        (None, None, Some(0xFF00), None, None, "usagePage alone"),
        (
            None,
            None,
            Some(0xFF00),
            Some(0x0001),
            None,
            "usagePage + usage pair",
        ),
        (
            None,
            None,
            None,
            Some(0x0001),
            Some("TypeError"),
            "usage without usagePage -> TypeError",
        ),
        (
            None,
            Some(0x1234),
            None,
            Some(0x0005),
            Some("TypeError"),
            "both coupled fields missing parents -> TypeError",
        ),
        (
            Some(0x1_0000),
            None,
            None,
            None,
            Some("TypeError"),
            "vendorId > 0xFFFF exceeds unsigned short",
        ),
        (
            Some(0x303A),
            Some(0x1_0000),
            None,
            None,
            Some("TypeError"),
            "productId > 0xFFFF exceeds unsigned short",
        ),
        (
            None,
            None,
            Some(0x1_0000),
            None,
            Some("TypeError"),
            "usagePage > 0xFFFF exceeds unsigned short",
        ),
        (
            None,
            None,
            Some(0xFF00),
            Some(0x1_0000),
            Some("TypeError"),
            "usage > 0xFFFF exceeds unsigned short",
        ),
    ];

    if let Some((vid, pid, up, u, err, note)) = cases.first() {
        unimplemented!(
            "WHATWG WebHID §4 HIDDeviceFilter vid={vid:?} pid={pid:?} up={up:?} u={u:?} err={err:?} ({note}) [{} vectors]",
            cases.len(),
        );
    }
}

/// WHATWG WebHID §4 `requestDevice({filters, exclusionFilters})` matching & exclusion precedence.
#[test]
#[ignore = "spec gap: WHATWG WebHID §4 requestDevice filters and exclusionFilters precedence not implemented"]
fn hid_gap_request_device_filters_and_exclusion_filters() {
    // (vendor_id, product_id, usage_page, usage)
    type Filter = (Option<u16>, Option<u16>, Option<u16>, Option<u16>);

    #[derive(Debug)]
    struct RequestMatchCase {
        device_vid: u16,
        device_pid: u16,
        collections: &'static [(u16, u16)],
        filters: &'static [Filter],
        exclusion_filters: &'static [Filter],
        expected_included: bool,
        note: &'static str,
    }

    let cases: &[RequestMatchCase] = &[
        RequestMatchCase {
            device_vid: 0x303A,
            device_pid: 0x4001,
            collections: &[(0xFF00, 0x0001)],
            filters: &[],
            exclusion_filters: &[],
            expected_included: true,
            note: "empty filters allows all non-blocked devices",
        },
        RequestMatchCase {
            device_vid: 0x303A,
            device_pid: 0x4001,
            collections: &[(0xFF00, 0x0001)],
            filters: &[(Some(0x303A), None, None, None)],
            exclusion_filters: &[],
            expected_included: true,
            note: "vendorId filter includes matching device",
        },
        RequestMatchCase {
            device_vid: 0x303A,
            device_pid: 0x4001,
            collections: &[(0xFF00, 0x0001)],
            filters: &[(Some(0x303A), None, None, None)],
            exclusion_filters: &[(Some(0x303A), Some(0x4001), None, None)],
            expected_included: false,
            note: "specific exclusionFilter overrides broader vendorId filter",
        },
        RequestMatchCase {
            device_vid: 0x303A,
            device_pid: 0x4002,
            collections: &[(0xFF00, 0x0001)],
            filters: &[(Some(0x303A), None, None, None)],
            exclusion_filters: &[(Some(0x303A), Some(0x4001), None, None)],
            expected_included: true,
            note: "non-matching productId in exclusionFilters keeps sibling PID eligible",
        },
        RequestMatchCase {
            device_vid: 0x1209,
            device_pid: 0x0001,
            collections: &[(0x0001, 0x0005), (0xFF00, 0x0002)],
            filters: &[(None, None, Some(0x0001), Some(0x0005))],
            exclusion_filters: &[(None, None, Some(0xFF00), None)],
            expected_included: false,
            note: "exclusionFilter matching any top-level collection excludes the device",
        },
        RequestMatchCase {
            device_vid: 0x1209,
            device_pid: 0x0001,
            collections: &[(0x0001, 0x0005)],
            filters: &[(Some(0x1209), Some(0x0001), Some(0x0001), Some(0x0005))],
            exclusion_filters: &[(None, None, None, None)],
            expected_included: false,
            note: "empty exclusionFilter matches and excludes every device",
        },
    ];

    if let Some(c) = cases.first() {
        unimplemented!(
            "WHATWG WebHID §4 requestDevice vid={:#06x} pid={:#06x} colls={:?} f={:?} x={:?} inc={} ({}) [{} vectors]",
            c.device_vid,
            c.device_pid,
            c.collections,
            c.filters,
            c.exclusion_filters,
            c.expected_included,
            c.note,
            cases.len(),
        );
    }
}

/// WHATWG WebHID §5 `HIDDevice` lifecycle (`opened`, `open`/`close`/`forget`), 8-bit `reportId`
/// framing (`0x00..=0xFF`, with `0` for unnumbered reports), and `inputreport` event delivery.
#[test]
#[ignore = "spec gap: WHATWG WebHID §5 HIDDevice lifecycle, reportId framing, and inputreport event not implemented"]
fn hid_gap_device_lifecycle_report_framing_and_inputreport_event() {
    // (opened_before, forgotten_before, operation, opened_after, expected_error)
    type LifecycleCase = (bool, bool, &'static str, bool, Option<&'static str>);

    let lifecycle_cases: &[LifecycleCase] = &[
        (false, false, "sendReport", false, Some("InvalidStateError")),
        (
            false,
            false,
            "sendFeatureReport",
            false,
            Some("InvalidStateError"),
        ),
        (
            false,
            false,
            "receiveFeatureReport",
            false,
            Some("InvalidStateError"),
        ),
        // §5: close() on an already-closed device resolves without throwing.
        (false, false, "close", false, None),
        (false, false, "open", true, None),
        (true, false, "open", true, Some("InvalidStateError")),
        (true, false, "sendReport", true, None),
        (true, false, "sendFeatureReport", true, None),
        (true, false, "receiveFeatureReport", true, None),
        (true, false, "close", false, None),
        (true, false, "forget", false, None),
        (false, true, "open", false, Some("NotAllowedError")),
    ];

    // §5 `sendReport` / `sendFeatureReport` / `receiveFeatureReport` 8-bit `reportId` framing
    // (`0` omits prefix byte for unnumbered reports; `1..=255` prepends 1-byte reportId) and
    // `inputreport` (`HIDInputReportEvent { device, reportId, data }`).
    // (report_id, uses_numbered_reports, payload, expected_wire_len, expects_prefix, event_report_id)
    type FramingCase = (u8, bool, &'static [u8], usize, bool, u8);

    let framing_cases: &[FramingCase] = &[
        (0x00, false, &[0x01, 0x02, 0x03, 0x04], 4, false, 0x00),
        (0x00, false, &[], 0, false, 0x00),
        (0x01, true, &[0xAA, 0xBB, 0xCC, 0xDD], 5, true, 0x01),
        (0x7F, true, &[0x10, 0x20], 3, true, 0x7F),
        (0xFF, true, &[0xFE; 8], 9, true, 0xFF),
    ];

    if let (Some((ob, fb, op, oa, err)), Some((rid, num, pay, wlen, pfx, ev_id))) =
        (lifecycle_cases.first(), framing_cases.first())
    {
        unimplemented!(
            "WHATWG WebHID §5 op={op} ({ob}->{oa} forgot={fb} err={err:?}) framing id={rid} num={num} len={}/{wlen} pfx={pfx} ev_id={ev_id} [{}+{} vectors]",
            pay.len(),
            lifecycle_cases.len(),
            framing_cases.len(),
        );
    }
}

/// WHATWG WebHID §6 `HIDCollectionInfo` & `HIDReportItem` descriptor parsing (top-level
/// collections, usage page/usage pairs, bit-packed `reportSize * reportCount`, signed/unsigned
/// `logicalMinimum`/`logicalMaximum`, and FIDO/keyboard/mouse protected top-level usage blocklist).
#[test]
#[ignore = "spec gap: WHATWG WebHID §6 HIDCollectionInfo, HIDReportItem parsing, and protected usage blocklist not implemented"]
fn hid_gap_collection_descriptor_parsing_and_protected_blocklist() {
    #[derive(Debug)]
    struct ReportItemCase {
        usage_page: u16,
        usage_min: u16,
        usage_max: u16,
        report_size_bits: u32,
        report_count: u32,
        logical_min: i32,
        logical_max: i32,
        is_signed: bool,
        expected_total_bits: u32,
        expected_padded_bytes: u32,
    }

    let item_cases: &[ReportItemCase] = &[
        // 8-bit unsigned button bitmask (8 x 1-bit = 1 byte).
        ReportItemCase {
            usage_page: 0x0009,
            usage_min: 0x0001,
            usage_max: 0x0008,
            report_size_bits: 1,
            report_count: 8,
            logical_min: 0,
            logical_max: 1,
            is_signed: false,
            expected_total_bits: 8,
            expected_padded_bytes: 1,
        },
        // 12-bit signed X+Y axes (2 x 12-bit = 24 bits = 3 bytes).
        ReportItemCase {
            usage_page: 0x0001,
            usage_min: 0x0030,
            usage_max: 0x0031,
            report_size_bits: 12,
            report_count: 2,
            logical_min: -2048,
            logical_max: 2047,
            is_signed: true,
            expected_total_bits: 24,
            expected_padded_bytes: 3,
        },
        // Non-byte-aligned 5-bit hat switch -> rounds up with 3-bit padding to 1 byte.
        ReportItemCase {
            usage_page: 0x0001,
            usage_min: 0x0039,
            usage_max: 0x0039,
            report_size_bits: 5,
            report_count: 1,
            logical_min: 0,
            logical_max: 7,
            is_signed: false,
            expected_total_bits: 5,
            expected_padded_bytes: 1,
        },
        // 16-bit signed high-resolution dial delta (1 x 16-bit = 2 bytes).
        ReportItemCase {
            usage_page: 0x0001,
            usage_min: 0x0037,
            usage_max: 0x0037,
            report_size_bits: 16,
            report_count: 1,
            logical_min: -32_768,
            logical_max: 32_767,
            is_signed: true,
            expected_total_bits: 16,
            expected_padded_bytes: 2,
        },
    ];

    // §6 top-level `HIDCollectionInfo` protected usage blocklist:
    // (usage_page, usage, collection_type /* 0x01 = Application */, expected_blocked, note)
    type BlocklistCase = (u16, u16, u8, bool, &'static str);

    let blocklist_cases: &[BlocklistCase] = &[
        (0xF1D0, 0x0001, 0x01, true, "FIDO Alliance U2F / WebAuthn"),
        (0xF1D0, 0x0020, 0x01, true, "FIDO Alliance alternate usage"),
        (0x0001, 0x0002, 0x01, true, "Generic Desktop: Mouse"),
        (0x0001, 0x0006, 0x01, true, "Generic Desktop: Keyboard"),
        (0x0001, 0x0007, 0x01, true, "Generic Desktop: Keypad"),
        (
            0x0001,
            0x0080,
            0x01,
            true,
            "Generic Desktop: System Control",
        ),
        (0x0007, 0x0004, 0x01, true, "Keyboard/Keypad Usage Page"),
        (
            0x0001,
            0x0005,
            0x01,
            false,
            "Generic Desktop: Game Pad (allowed)",
        ),
        (
            0xFF00,
            0x0001,
            0x01,
            false,
            "Vendor-defined usage page (allowed)",
        ),
    ];

    if let (Some(item), Some((up, u, ctype, blocked, note))) =
        (item_cases.first(), blocklist_cases.first())
    {
        unimplemented!(
            "WHATWG WebHID §6 item up={:#06x} u={:#06x}..={:#06x} {}x{}={}b ({}B) logical={}..={} signed={} & blocklist up={up:#06x} u={u:#06x} type={ctype} blocked={blocked} ({note}) [{}+{} vectors]",
            item.usage_page,
            item.usage_min,
            item.usage_max,
            item.report_size_bits,
            item.report_count,
            item.expected_total_bits,
            item.expected_padded_bytes,
            item.logical_min,
            item.logical_max,
            item.is_signed,
            item_cases.len(),
            blocklist_cases.len(),
        );
    }
}
