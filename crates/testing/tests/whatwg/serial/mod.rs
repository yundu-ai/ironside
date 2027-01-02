//! WHATWG Web Serial Living Standard conformance tests.
//!
//! Specification: <https://serial.spec.whatwg.org/>
//!
//! Active tests exercise shipped Ironside production APIs (`ironside_core::hardware` and
//! `ironside_devtools::preview::hardware::serial`) for serial hardware transport descriptors,
//! `SerialOptions` validation & builder invariants, USB-UART / USB-JTAG VID/PID metadata and
//! vendor lookup, display target wire-format invariants, and live serial bridge status.
//!
//! Ignored tests (`#[ignore = "spec gap: ..."]`) capture WPT-grade normative requirements from
//! WHATWG Web Serial not yet implemented in Ironside (§4 `SerialPortFilter` & `requestPort()`
//! USB/Bluetooth RFCOMM validation, §5 `SerialPort.open(options)` parameter & state rules,
//! RS-232 `setSignals()`/`getSignals()`, `readable`/`writable` stream lock lifecycle, and
//! `forget()` permission revocation).

mod active;
mod signals_options;
