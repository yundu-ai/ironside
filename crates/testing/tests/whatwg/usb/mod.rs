//! WHATWG WebUSB Living Standard conformance tests.
//!
//! Specification: <https://usb.spec.whatwg.org/>
//!
//! Active tests exercise shipped Ironside production APIs (`ironside_core::hardware`,
//! `ironside_core::os_capabilities`, and `ironside_kernel::os_capabilities::OsCapabilityGateway`)
//! for USB VID/PID device descriptor invariants, USB power-source device state & throttling,
//! pixel-tile transfer sizing across bridge modes, and governed device-state observation.
//!
//! Unimplemented WHATWG WebUSB contracts (§5 `USBDeviceFilter` hierarchy & `exclusionFilters`,
//! §6 `USBDevice` configuration/interface/alternate state machine, §6.6 control/bulk/interrupt/
//! isochronous transfers & `clearHalt`, and §7 protected interface class blocklist) are tracked
//! as table-driven Option A `#[ignore]` spec-gap conformance tests.

mod active;
mod transfers_filters;
