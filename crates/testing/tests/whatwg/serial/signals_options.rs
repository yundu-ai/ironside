//! WHATWG Web Serial §4–§5 WPT-grade conformance vectors (Option A `#[ignore]`
//! spec-gap matrices): `SerialPortFilter` & `requestPort()`, `SerialPort.open(options)`,
//! RS-232 `setSignals()`/`getSignals()`, `readable`/`writable` stream lock lifecycle,
//! and `forget()` permission revocation.

/// WHATWG Web Serial §4: `SerialPortFilter` USB VID/PID coupling and
/// `requestPort({ filters, allowedBluetoothServiceClassIds })` Bluetooth RFCOMM
/// service class UUID validation.
#[test]
#[ignore = "spec gap: WHATWG Web Serial §4 — SerialPortFilter usbVendorId/usbProductId coupling and Bluetooth RFCOMM service class UUID validation not yet implemented"]
fn whatwg_4_request_port_filters_and_bluetooth_rfcomm_uuids() {
    // (usbVendorId, usbProductId, bluetoothServiceClassId, expected_error)
    #[derive(Debug)]
    struct FilterCase(
        Option<u16>,
        Option<u16>,
        Option<&'static str>,
        Option<&'static str>,
    );

    // (desc, raw_uuid_or_alias, expected_canonical_uuid_or_error)
    #[derive(Debug)]
    struct BtUuidCase(
        &'static str,
        &'static str,
        Result<&'static str, &'static str>,
    );

    const SPP_UUID: &str = "00001101-0000-1000-8000-00805f9b34fb";

    // §4: `usbProductId` requires `usbVendorId` (`TypeError`); Bluetooth RFCOMM
    // service class IDs cannot be combined with USB IDs and must be valid UUIDs.
    let filter_cases: &[FilterCase] = &[
        // Empty filter matches any serial port.
        FilterCase(None, None, None, None),
        // usbVendorId alone (Espressif 0x303A) is valid.
        FilterCase(Some(0x303A), None, None, None),
        // usbVendorId + usbProductId pair is valid.
        FilterCase(Some(0x303A), Some(0x1001), None, None),
        // Zeroed usbVendorId + usbProductId pair is syntactically valid.
        FilterCase(Some(0x0000), Some(0x0000), None, None),
        // usbProductId without usbVendorId -> TypeError.
        FilterCase(None, Some(0x1001), None, Some("TypeError")),
        // usbProductId 0x0000 without usbVendorId -> TypeError.
        FilterCase(None, Some(0x0000), None, Some("TypeError")),
        // bluetoothServiceClassId SPP canonical UUID alone is valid.
        FilterCase(None, None, Some(SPP_UUID), None),
        // bluetoothServiceClassId combined with usbVendorId -> TypeError.
        FilterCase(Some(0x303A), None, Some(SPP_UUID), Some("TypeError")),
        // bluetoothServiceClassId combined with usbProductId -> TypeError.
        FilterCase(None, Some(0x1001), Some(SPP_UUID), Some("TypeError")),
        // Malformed bluetoothServiceClassId -> TypeError.
        FilterCase(None, None, Some("not-a-bluetooth-uuid"), Some("TypeError")),
    ];

    // §4 `allowedBluetoothServiceClassIds` & `bluetoothServiceClassId` canonicalization.
    let bt_uuid_cases: &[BtUuidCase] = &[
        BtUuidCase(
            "standard Bluetooth SPP 128-bit UUID",
            SPP_UUID,
            Ok(SPP_UUID),
        ),
        BtUuidCase(
            "custom 128-bit RFCOMM service class UUID",
            "12345678-9abc-def0-1234-56789abcdef0",
            Ok("12345678-9abc-def0-1234-56789abcdef0"),
        ),
        BtUuidCase(
            "16-bit integer alias 0x1101 expands to Bluetooth Base UUID",
            "0x1101",
            Ok(SPP_UUID),
        ),
        BtUuidCase(
            "32-bit integer alias 0x00001101 expands to Bluetooth Base UUID",
            "0x00001101",
            Ok(SPP_UUID),
        ),
        BtUuidCase(
            "uppercase 128-bit UUID rejected by BluetoothUUID.canonicalUUID",
            "00001101-0000-1000-8000-00805F9B34FB",
            Err("TypeError"),
        ),
        BtUuidCase("empty string rejected with TypeError", "", Err("TypeError")),
        BtUuidCase(
            "missing hyphens rejected with TypeError",
            "0000110100001000800000805f9b34fb",
            Err("TypeError"),
        ),
        BtUuidCase(
            "non-hex character rejected with TypeError",
            "0000110g-0000-1000-8000-00805f9b34fb",
            Err("TypeError"),
        ),
    ];

    if let (Some(f), Some(b)) = (filter_cases.first(), bt_uuid_cases.first()) {
        let _ = (f.0, f.1, f.2, f.3, b.0, b.1, b.2);
        unimplemented!(
            "WHATWG Web Serial §4 requestPort filter & Bluetooth RFCOMM UUID matrix: {} + {} vectors",
            filter_cases.len(),
            bt_uuid_cases.len()
        );
    }
}

/// WHATWG Web Serial §5: `SerialPort.open(options)` parameter validation (`baudRate`,
/// `dataBits`, `stopBits`, `parity`, `bufferSize`, `flowControl`), defaults, and
/// double-open `InvalidStateError` state transitions.
#[test]
#[ignore = "spec gap: WHATWG Web Serial §5 — SerialPort.open(options) full option validation, 16 MiB bufferSize cap, and double-open InvalidStateError not yet implemented"]
fn whatwg_5_serial_port_open_options_and_double_open_state() {
    // (baudRate, expected_error)
    type BaudCase = (u32, Option<&'static str>);
    // (dataBits, stopBits, parity, expected_error); None => spec default (8, 1, "none")
    type FramingCase = (
        Option<u8>,
        Option<u8>,
        Option<&'static str>,
        Option<&'static str>,
    );
    // (bufferSize, flowControl, expected_error); None => spec default (255, "none")
    type BufFlowCase = (Option<usize>, Option<&'static str>, Option<&'static str>);
    // (desc, initial_port_state, expected_next_state_or_error)
    #[derive(Debug)]
    struct OpenStateCase(
        &'static str,
        &'static str,
        Result<&'static str, &'static str>,
    );

    const MAX_BUF: usize = 16 * 1024 * 1024;

    // §5 `baudRate` > 0 (`TypeError` on 0).
    let baud_cases: &[BaudCase] = &[
        (0, Some("TypeError")),
        (1, None),
        (9_600, None),
        (115_200, None),
        (921_600, None),
    ];

    // §5 defaults: dataBits=8, stopBits=1, parity="none".
    // `dataBits` in {7, 8}; `stopBits` in {1, 2}; `parity` in {"none", "even", "odd"}.
    let framing_cases: &[FramingCase] = &[
        (None, None, None, None),
        (Some(7), Some(1), Some("none"), None),
        (Some(8), Some(1), Some("none"), None),
        (Some(8), Some(2), Some("none"), None),
        (Some(8), Some(1), Some("even"), None),
        (Some(8), Some(1), Some("odd"), None),
        (Some(0), Some(1), Some("none"), Some("TypeError")),
        (Some(5), Some(1), Some("none"), Some("TypeError")),
        (Some(6), Some(1), Some("none"), Some("TypeError")),
        (Some(9), Some(1), Some("none"), Some("TypeError")),
        (Some(8), Some(0), Some("none"), Some("TypeError")),
        (Some(8), Some(3), Some("none"), Some("TypeError")),
        (Some(8), Some(1), Some("mark"), Some("TypeError")),
        (Some(8), Some(1), Some("space"), Some("TypeError")),
    ];

    // §5 defaults: bufferSize=255, flowControl="none".
    // `bufferSize` in 1..=16 MiB; `flowControl` in {"none", "hardware"}.
    let buf_flow_cases: &[BufFlowCase] = &[
        (None, None, None),
        (Some(0), Some("none"), Some("TypeError")),
        (Some(1), Some("none"), None),
        (Some(255), Some("none"), None),
        (Some(MAX_BUF), Some("none"), None),
        (Some(MAX_BUF + 1), Some("none"), Some("TypeError")),
        (Some(255), Some("hardware"), None),
        (Some(255), Some("software"), Some("TypeError")),
    ];

    let state_cases: &[OpenStateCase] = &[
        OpenStateCase("open() on closed port succeeds", "closed", Ok("open")),
        OpenStateCase(
            "double open() on already open port -> InvalidStateError",
            "open",
            Err("InvalidStateError"),
        ),
        OpenStateCase(
            "concurrent open() while opening -> InvalidStateError",
            "opening",
            Err("InvalidStateError"),
        ),
        OpenStateCase(
            "open() while closing -> InvalidStateError",
            "closing",
            Err("InvalidStateError"),
        ),
        OpenStateCase(
            "re-open() after clean close() succeeds",
            "closed_after_close",
            Ok("open"),
        ),
    ];

    if let (Some(bd), Some(fr), Some(bf), Some(st)) = (
        baud_cases.first(),
        framing_cases.first(),
        buf_flow_cases.first(),
        state_cases.first(),
    ) {
        let _ = (
            bd.0, bd.1, fr.0, fr.1, fr.2, fr.3, bf.0, bf.1, bf.2, st.0, st.1, st.2,
        );
        unimplemented!(
            "WHATWG Web Serial §5 SerialPort.open(options) matrix: {} + {} + {} option & {} state vectors",
            baud_cases.len(),
            framing_cases.len(),
            buf_flow_cases.len(),
            state_cases.len()
        );
    }
}

/// WHATWG Web Serial §5: RS-232 `setSignals()` / `getSignals()`, `readable` & `writable`
/// stream locking preventing `close()`, and `forget()` permission revocation.
#[test]
#[ignore = "spec gap: WHATWG Web Serial §5 — RS-232 signals, readable/writable stream lock close guard, and forget() permission revocation not yet implemented"]
fn whatwg_5_signals_stream_locks_and_forget_lifecycle() {
    // (port_open, dataTerminalReady, requestToSend, break, expected_error)
    #[derive(Debug)]
    struct SetSigCase(
        bool,
        Option<bool>,
        Option<bool>,
        Option<bool>,
        Option<&'static str>,
    );

    // (desc, port_open, expected (dataCarrierDetect, clearToSend, ringIndicator, dataSetReady))
    #[derive(Debug)]
    struct GetSigCase(
        &'static str,
        bool,
        Result<(bool, bool, bool, bool), &'static str>,
    );

    // (port_open, readable_locked, writable_locked, expected_error)
    #[derive(Debug)]
    struct CloseLockCase(bool, bool, bool, Option<&'static str>);

    // (desc, initially_open, already_forgotten, in_get_ports_after, closed_after)
    #[derive(Debug)]
    struct ForgetCase(&'static str, bool, bool, bool, bool);

    let set_signal_cases: &[SetSigCase] = &[
        // Closed port rejects with InvalidStateError.
        SetSigCase(false, Some(true), None, None, Some("InvalidStateError")),
        // Closed port with empty dictionary still rejects with InvalidStateError before validation.
        SetSigCase(false, None, None, None, Some("InvalidStateError")),
        // Empty dictionary `{}` on open port rejects with TypeError.
        SetSigCase(true, None, None, None, Some("TypeError")),
        // Individual and combined RS-232 output signals succeed on open port.
        SetSigCase(true, Some(true), None, None, None),
        SetSigCase(true, None, Some(false), None, None),
        SetSigCase(true, None, None, Some(true), None),
        SetSigCase(true, Some(false), Some(true), Some(false), None),
    ];

    let get_signal_cases: &[GetSigCase] = &[
        GetSigCase(
            "getSignals() on closed port -> InvalidStateError",
            false,
            Err("InvalidStateError"),
        ),
        GetSigCase(
            "getSignals() on open port resolves {DCD, CTS, RI, DSR} booleans",
            true,
            Ok((true, true, false, true)),
        ),
    ];

    let stream_close_cases: &[CloseLockCase] = &[
        // close() on already closed port -> InvalidStateError.
        CloseLockCase(false, false, false, Some("InvalidStateError")),
        // Locked readable stream prevents close() -> InvalidStateError.
        CloseLockCase(true, true, false, Some("InvalidStateError")),
        // Locked writable stream prevents close() -> InvalidStateError.
        CloseLockCase(true, false, true, Some("InvalidStateError")),
        // Both readable and writable locked prevents close() -> InvalidStateError.
        CloseLockCase(true, true, true, Some("InvalidStateError")),
        // Releasing both stream locks allows close() to succeed and null streams.
        CloseLockCase(true, false, false, None),
    ];

    let forget_cases: &[ForgetCase] = &[
        ForgetCase(
            "forget() on closed port revokes permission and removes from getPorts()",
            false,
            false,
            false,
            true,
        ),
        ForgetCase(
            "forget() on open port closes port and revokes permission",
            true,
            false,
            false,
            true,
        ),
        ForgetCase(
            "forget() called twice is idempotent",
            false,
            true,
            false,
            true,
        ),
    ];

    if let (Some(ss), Some(gs), Some(sc), Some(fg)) = (
        set_signal_cases.first(),
        get_signal_cases.first(),
        stream_close_cases.first(),
        forget_cases.first(),
    ) {
        let _ = (
            ss.0, ss.1, ss.2, ss.3, ss.4, gs.0, gs.1, gs.2, sc.0, sc.1, sc.2, sc.3, fg.0, fg.1,
            fg.2, fg.3, fg.4,
        );
        unimplemented!(
            "WHATWG Web Serial §5 signals/streams/forget matrix: {} + {} + {} + {} vectors",
            set_signal_cases.len(),
            get_signal_cases.len(),
            stream_close_cases.len(),
            forget_cases.len()
        );
    }
}
