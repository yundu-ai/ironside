//! WHATWG Encoding Living Standard conformance tests.
//!
//! Normative reference: <https://encoding.spec.whatwg.org/>
//!
//! Active tests validate real shipped Ironside production APIs in `ironside_core::text`
//! (UTF-8 ↔ UTF-16 code unit boundary mapping, BOM/astral/replacement-char safety,
//! `TextEditor`/`TextEditorModel` UTF-16 range replacement, and UTF-8 paragraph layout engines).
//! Normative WHATWG Encoding requirements not yet implemented in Ironside production crates
//! (39-encoding label registry, BOM sniffing, `TextEncoder.encodeInto()`, streaming UTF-8
//! state machine, legacy single-byte/CJK/UTF-16/replacement codecs) are tracked as
//! table-driven Option A `#[ignore]` spec-gap acceptance tests.

mod active;
mod labels_bom;
mod utf8_legacy;
