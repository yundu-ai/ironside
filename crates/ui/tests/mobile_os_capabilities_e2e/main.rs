//! End-to-end acceptance tests for unified 8-domain mobile OS capabilities (ADR-0035 / ADR-0054).
//!
//! - **Section A (Native Host C-FFI Acceptance)**: drives `AppController::new()` strictly via
//!   `ironside_app_set_os_capability_handler` (zero `MemoryOsCapabilities` double) across iOS,
//!   Android, and HarmonyOS for: (1) all 8 domains succeeding, (2) OS/user denial & cancellation,
//!   and (3) unregistered / cleared explicit `Unsupported` diagnostics.
//! - **Section B (Kernel Protocol Memory Double)**: isolated opt-in headless double verification.

mod cffi_acceptance;
mod embedder_and_double;
mod host_harness;
