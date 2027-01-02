//! WHATWG Test Utils Living Standard conformance tests.
//!
//! Normative reference: <https://testutils.spec.whatwg.org/>
//!
//! Active tests exercise real shipped Ironside production APIs in `ironside_testing`
//! (`TestHarness`, `HarnessConfig`, `Locator`, `HarnessDigest`, `HarnessError`, `IdleReport`)
//! and `ironside_reactivity` (`Scope`, `on_cleanup`, `unscoped`, `signal`, `Effect`, `Memo`),
//! verifying isolated headless test execution contexts, deterministic snapshots, virtual clock
//! convergence, and deterministic resource reclamation.
//!
//! Unimplemented WebIDL / JS runtime requirements (§3 `TestUtils` `[Exposed=*]` automation-gated
//! namespace object and §4 `TestUtils.gc()` async `Promise<undefined>` GC primitive with
//! `WeakRef` / `FinalizationRegistry` reclamation semantics) are tracked as Option A
//! `#[ignore = "spec gap: ..."]` table-driven WPT acceptance tests.

mod active;
mod gc_automation;
