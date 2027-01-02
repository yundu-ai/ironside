//! WHATWG Web IDL Living Standard conformance tests.
//!
//! Normative reference: <https://webidl.spec.whatwg.org/>
//!
//! - `active`: Active tests exercising real shipped Ironside contract/schema APIs
//!   (`ironside_protocol::schema::*` and `ironside_core::semantic::SemanticRole`).
//! - `primitives`: Option A WPT spec-gap vectors for §3.2 primitive types (`boolean`,
//!   all 8 integer types under default/`[EnforceRange]`/`[Clamp]`, and `float`/`double`).
//! - `strings_and_errors`: Option A WPT spec-gap vectors for §3.2.10–§3.2.12 string types
//!   (`DOMString`, `[LegacyNullToEmptyString]`, `ByteString`, `USVString`) and §2.8.1 & §4.4
//!   `DOMException`.
//! - `composite`: Option A WPT spec-gap vectors for §3.2.17–§3.2.25 composite types
//!   (`dictionary`, nullable `T?`, `sequence<T>`, `FrozenArray<T>`, `record<K, V>`, unions)
//!   and §3.7.3 overload resolution.

mod active;
mod composite;
mod primitives;
mod strings_and_errors;
