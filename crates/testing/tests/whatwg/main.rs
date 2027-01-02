//! WHATWG Living Standards conformance test suite.
//!
//! Covers all 23 requested WHATWG Living Standards against real shipped Ironside
//! production APIs, with Option A `#[ignore = "spec gap: ..."]` acceptance tests
//! tracking normative requirements not yet implemented in Ironside.

mod bluetooth;
mod compression;
mod console;
mod dom;
mod encoding;
mod fetch;
mod fs;
mod fullscreen;
mod hid;
mod html;
mod infra;
mod mimesniff;
mod nfc;
mod notifications;
mod serial;
mod storage;
mod streams;
mod testutils;
mod url;
mod urlpattern;
mod usb;
mod webidl;
mod websockets;
