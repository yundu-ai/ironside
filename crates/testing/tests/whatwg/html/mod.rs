//! WHATWG HTML Living Standard conformance tests (`https://html.spec.whatwg.org/multipage/`).
//!
//! 100% exercised against real shipped Ironside production APIs (`ironside_reactivity`,
//! `ironside_engine::runtime`, `ironside_widget`, `ironside_testing`), with Option A
//! `#[ignore = "spec gap: ..."]` tests tracking normative requirements not yet implemented.

mod event_loop;
mod focus_forms;
mod gaps;
