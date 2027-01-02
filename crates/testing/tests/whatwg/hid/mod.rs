//! WHATWG WebHID Living Standard conformance tests.
//!
//! Specification: <https://hid.spec.whatwg.org/>
//!
//! Active tests (`active`) exercise shipped Ironside production APIs (`ironside_core::hardware`)
//! for HID-aligned physical button, rotary encoder, touch panel, GPIO, and sensor input events,
//! USB VID/PID hardware device descriptors, and live hardware bridge status contracts.
//!
//! Ignored tests (`reports_filters`, marked `#[ignore = "spec gap: ..."]`) capture WPT-grade
//! normative requirements from WHATWG WebHID not yet implemented in Ironside:
//! - §4 `HIDDeviceFilter` validation & `requestDevice({filters, exclusionFilters})` matching
//! - §5 `HIDDevice` lifecycle (`opened`, `open`/`close`/`forget`), 8-bit `reportId` framing,
//!   and `inputreport` event delivery
//! - §6 `HIDCollectionInfo` & `HIDReportItem` descriptor parsing and protected top-level
//!   usage blocklist enforcement (FIDO, keyboard, mouse)

mod active;
mod reports_filters;
