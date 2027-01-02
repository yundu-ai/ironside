//! Offline Unicode 16.0.0 UAX #9 BiDi conformance tests (ADR-0050).
//!
//! `unicode-bidi 0.3.18` ships Unicode 16.0.0 character data, so the BiDi corpora version is
//! pinned to 16.0.0 even though the grapheme baseline uses Unicode 18.0.0.

mod corpus;
mod direction_and_layout;
mod fixtures;
