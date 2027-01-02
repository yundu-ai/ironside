//! WHATWG URLPattern Living Standard conformance tests.
//!
//! Normative reference: <https://urlpattern.spec.whatwg.org/>
//!
//! Active tests exercise real shipped Ironside production route pattern APIs
//! (`ironside_widget::controls::navigation::router::{RoutePattern, PatternSegment, RouteEntry,
//! LazyRoute, LazyRouteRegistry, normalize_path}`).
//! Unimplemented WHATWG URLPattern Standard requirements (full 8-component matching, default port
//! elision, IPv6/opaque paths, `baseURL`/`URLPatternInit`/`URLPatternOptions`, and §2 pattern
//! string grammar & tokenizer errors) are tracked as Option A `#[ignore = "spec gap: ..."]`
//! table-driven WPT acceptance tests.

mod active;
mod components;
mod syntax;
