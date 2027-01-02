//! WHATWG Compression Streams Living Standard conformance tests.
//!
//! Normative reference: <https://compression.spec.whatwg.org/>
//!
//! Active tests validate real shipped `.gz` fixtures in the repository without
//! implementing any toy codec. Normative `CompressionStream` /
//! `DecompressionStream` (`gzip`, `deflate`, `deflate-raw`, `brotli`)
//! requirements not yet implemented in Ironside production crates are tracked
//! as table-driven Option A `#[ignore]` spec-gap acceptance tests.

mod active;
mod deflate;
mod gzip;
mod streaming;
