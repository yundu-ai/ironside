//! WHATWG WebSockets Living Standard + RFC 6455 conformance tests.
//!
//! Specification: <https://websockets.spec.whatwg.org/>
//! RFC 6455: <https://datatracker.ietf.org/doc/html/rfc6455>
//!
//! Active tests drive Ironside's real shipped RFC 6455 WebSocket server
//! (`ironside_devtools::{DevToolsWebServer, DevToolsWebConfig}`) over real
//! loopback TCP sockets. Unimplemented RFC 6455 wire contracts (extended
//! handshake negotiation, full opcode/length/masking/fragmentation/close
//! matrices) and WHATWG §3 browser client `WebSocket` APIs are tracked as
//! table-driven Option A `#[ignore]` spec-gap conformance tests.

mod active;
mod client_api;
mod handshake_frames;
