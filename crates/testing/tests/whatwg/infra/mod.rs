//! WHATWG Infra Living Standard conformance tests.
//!
//! Normative reference: <https://infra.spec.whatwg.org/>
//!
//! Active tests validate real shipped Ironside production APIs in
//! `ironside_core::text` (UTF-16/UTF-8 boundary conversion, UAX #29 grapheme
//! boundaries, UAX #9 BiDi resolution, and scalar-safe text editing).
//! Normative WHATWG Infra algorithms not yet implemented in Ironside production
//! crates are tracked as table-driven Option A `#[ignore]` spec-gap acceptance
//! tests across `strings_bytes` (§4.4–§4.6, §7) and `collections` (§5–§6).

mod active;
mod collections;
mod strings_bytes;
