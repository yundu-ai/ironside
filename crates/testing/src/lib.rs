//! Production-isolated headless UI end-to-end test harness (`TestHarness`), deterministic
//! interaction trace record/replay, visual golden comparison helpers, and property fuzz helpers
//! for Ironside (ADR-0037).
//!
//! Kept strictly in an unpublished Layer 5 dev-only crate (`publish = false`) so zero test
//! infrastructure ever enters production binary dependency trees.

pub mod asserts;
pub mod config;
pub mod golden;
pub mod harness;
pub mod input;
pub mod locator;
mod locator_helpers;
pub mod trace;

pub use asserts::{MemoryFrame, TerminalFrame, project_semantic_tree_to_a11y};
pub use config::{HarnessConfig, HarnessError, IdleReport};
pub use golden::{
    DiffTriadArtifacts, EMBEDDED_TEST_FONT_TTF, GoldenDiffReport, GoldenPolicy, GoldenStore,
    TextGoldenReport, build_diff_heatmap, compare_rgba, compute_ssim, fnv1a_hash,
    rgb_delta_e_cie76, update_goldens_enabled, verify_or_update_golden,
    verify_or_update_text_golden, write_diff_triad,
};
pub use harness::TestHarness;
pub use ironside_render_software::{SoftwareFrame, SoftwareRenderer};
pub use locator::{Locator, NodeHandle};
pub use trace::{
    TraceAction, TraceKey, TraceModifiers, TracePointerButton, TraceScrollDelta,
    UI_TRACE_FORMAT_VERSION, UiInteractionTrace,
};
