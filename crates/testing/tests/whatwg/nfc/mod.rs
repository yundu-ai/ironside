//! WHATWG / W3C Web NFC Living Standard conformance tests.
//!
//! Specification: <https://nfc.spec.whatwg.org/> (tracks upstream Web NFC specification at
//! <https://w3c-cg.github.io/web-nfc/>).
//!
//! Active tests (`active.rs`) exercise shipped Ironside production APIs
//! (`ironside_core::os_capabilities`, `ironside_core::hardware`, and
//! `ironside_kernel::os_capabilities::OsCapabilityGateway`).
//! Unimplemented Web NFC §5 `NDEFRecord`/`NDEFMessage` validation and §6
//! `NDEFReader` lifecycle requirements are tracked in `ndef_records.rs` as
//! table-driven Option A `#[ignore]` spec-gap conformance tests.

mod active;
mod ndef_records;
