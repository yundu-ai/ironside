//! WHATWG Web Bluetooth Living Standard conformance tests.
//!
//! Specification: <https://bluetooth.spec.whatwg.org/>
//!
//! Active tests (`active.rs`) exercise shipped Ironside production APIs
//! (`ironside_core::os_capabilities`, `ironside_core::agent`, and
//! `ironside_kernel::os_capabilities::OsCapabilityGateway`) for Bluetooth permission state
//! machines, Default-Deny capability governance, approval workflows, and host device-state
//! observation.
//!
//! Ignored WPT-grade acceptance tests (`gatt_uuid.rs`, `#[ignore = "spec gap: ..."]`) capture
//! normative requirements from WHATWG Web Bluetooth not yet implemented in Ironside:
//! - §7.1–§7.2 `BluetoothUUID.canonicalUUID` and standardized GATT assigned numbers
//! - §4 `requestDevice(options)` filter validation, `dataPrefix`+`mask` matching, and
//!   `exclusionFilters` precedence
//! - §6.2 `BluetoothRemoteGATTServer` lifecycle, characteristic properties, and §9 GATT Blocklist

mod active;
mod gatt_uuid;
