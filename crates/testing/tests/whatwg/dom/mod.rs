//! WHATWG DOM Living Standard conformance tests (`https://dom.spec.whatwg.org/`).
//!
//! 100% exercised against real shipped Ironside production APIs (`ironside_core::widget`,
//! `ironside_core::component`, `ironside_engine::runtime`, `ironside_reactivity`), with
//! Option A `#[ignore = "spec gap: ..."]` tests tracking normative requirements not yet
//! implemented in Ironside.

mod events;
mod gaps;
mod tree;
