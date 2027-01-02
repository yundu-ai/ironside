//! WHATWG URL Living Standard conformance tests.
//!
//! Normative reference: <https://url.spec.whatwg.org/>
//!
//! Active tests exercise real shipped Ironside production URI/drop/deep-link APIs
//! (`ironside_platform::{DeepLinkUri, decode_uri_list, encode_uri_list, classify_dropped_text,
//! parse_launch_deep_links, encode_drag_source_payload}` and
//! `ironside_platform::os_capabilities::deeplink::validate_outbound_url`).
//! Unimplemented WHATWG URL Standard requirements are tracked as Option A
//! `#[ignore = "spec gap: ..."]` table-driven WPT acceptance tests across
//! `parser`, `host_idna`, and `search_params`.

mod active;
mod host_idna;
mod parser;
mod search_params;
