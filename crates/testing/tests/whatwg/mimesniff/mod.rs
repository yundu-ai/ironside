//! WHATWG MIME Sniffing Living Standard conformance tests.
//!
//! Normative reference: <https://mimesniff.spec.whatwg.org/>
//!
//! Active tests exercise real shipped Ironside content-validation, magic-byte
//! sniffing, and MIME-carrier APIs (`ironside_platform::os_capabilities::share_picker::
//! {sniff_mime_type, infer_mime_type}`, `ironside_engine::vector::svg_to_vector_graphic`,
//! `ironside_engine::bitmap`, `ironside_core::component::DragPayload`, and
//! `ironside_core::os_capabilities`). Unimplemented WHATWG §3 binary-byte
//! classification, §4.4/§4.5 MIME parsing and serialization, §6 pattern-matching
//! deltas, and §7/§8 computed MIME type / `nosniff` / context-specific sniffing
//! algorithms are tracked as table-driven Option A `#[ignore]` spec-gap tests.

mod active;
mod compute;
mod parse;
mod patterns;
